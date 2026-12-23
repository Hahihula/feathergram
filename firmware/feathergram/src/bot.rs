//! The Telegram bot: long-polls for commands and sends the photos. In
//! low-power mode it switches the radio off in between.
//!
//! The token is part of every request path; it is never logged.

use alloc::{format, string::String};
use core::{fmt::Write as _, sync::atomic::Ordering};

use embassy_futures::select::{Either, select};
use embassy_net::Stack;
use embassy_time::{Duration, Instant, Timer, with_timeout};
use esp_alloc::MemoryCapability;
use fg_core::{
    command::{LangCommand, is_set_current, parse_lang},
    lang::Lang,
    text::{self, Reason, Status},
};
use log::{info, warn};
use xiao_esp32s3_sense_app::{
    https::{self, HttpsClient},
    net::{self, Clock, NTP_SERVER, RadioSwitch},
    photos::Kind,
    telegram::{
        self, Command, Message, PHOTO_CONTENT_TYPE, PHOTO_FORM_TAIL, parse_command, parse_updates,
        photo_form_head, send_message_body,
    },
    time::DateTime,
};

use crate::{
    camera::MOTION_GAP,
    setup::{Settings, SettingsStore},
    state::{
        BURST_PICTURES, CARD_OK, FAILED, FPS_X10, LOW_POWER, MOTION_NOW, MOTION_ON, PERMILLE,
        PHOTO_REQUEST, Picture, READY, SAVED, SENT, SKIPPED, TIMELAPSE_S, clock, psram_buffer,
        set_clock,
    },
};

const HOST: &str = "api.telegram.org";
/// Low-power mode: how long the bot stays online after a command.
const AWAKE: Duration = Duration::from_secs(60);
/// Low-power mode: how long to wait for the network after switching the radio
/// on, and how long the radio then stays off before the next attempt.
const WAKE_TIMEOUT: Duration = Duration::from_secs(60);
const WAKE_RETRY: Duration = Duration::from_secs(300);
/// Upload attempts per photo.
const UPLOAD_ATTEMPTS: u8 = 3;
/// `/timelapse` without a number.
const DEFAULT_TIMELAPSE_S: u32 = 60;
/// Telegram allows about one message per second and chat; keep well below.
const MIN_TIMELAPSE_S: u32 = 10;
const MAX_TIMELAPSE_S: u32 = 86_400;
/// How long Telegram may hold a `getUpdates` request open.
const POLL_S: u64 = 25;
/// Messages sent this long before the bot started are skipped (they were
/// queued while the feeder was off).
const STALE_S: u64 = 120;
/// The clock is re-synced with NTP this often.
const CLOCK_RESYNC: Duration = Duration::from_secs(6 * 3600);
/// Room for API answers (a few updates, or a sent photo's description).
const RESPONSE_BYTES: usize = 32 * 1024;

/// The bot's connection to the API.
pub struct Bot {
    client: HttpsClient,
    /// API answers land here.
    buf: &'static mut [u8],
    token: String,
    /// The chat that controls the feeder.
    owner: Option<i64>,
    /// Keeps the owner set with `/setcurrent`.
    store: SettingsStore,
    lang: Lang,
    /// In low-power mode the radio stays on until then.
    awake_until: Instant,
}

impl Bot {
    pub fn new(client: HttpsClient, settings: Settings, store: SettingsStore) -> Self {
        Self {
            client,
            buf: psram_buffer(RESPONSE_BYTES),
            token: settings.token,
            owner: settings.owner,
            store,
            lang: settings.lang,
            awake_until: Instant::now(),
        }
    }

    /// Calls API `method` (it may carry a query) and checks the answer's
    /// `ok`; the answer is in `self.buf`, its length is returned. Without a
    /// body it is a GET, else a POST.
    async fn call(
        &mut self,
        method: &str,
        content_type: &str,
        body: &[&[u8]],
        timeout: Duration,
    ) -> Result<usize, String> {
        let path = format!("/bot{}/{method}", self.token);
        let verb = if body.is_empty() { "GET" } else { "POST" };
        match self
            .client
            .request(verb, HOST, &path, content_type, body, timeout, self.buf)
            .await
        {
            Ok((_, len)) => {
                let text = core::str::from_utf8(&self.buf[..len]).unwrap_or("");
                telegram::check(text).map(|()| len)
            }
            Err(e) => Err(format!("{e:?}")),
        }
    }

    async fn post_json(&mut self, method: &str, body: &str) -> bool {
        let result = self
            .call(
                method,
                "application/json",
                &[body.as_bytes()],
                Duration::from_secs(0),
            )
            .await;
        match result {
            Ok(_) => true,
            Err(e) => {
                warn!("{method} failed: {e}");
                if e == "Unauthorized" || e == "Not Found" {
                    warn!("is the bot token right? Change bot_token with SETUP.TXT");
                }
                false
            }
        }
    }

    async fn send_text(&mut self, chat_id: i64, text: &str) {
        let body = send_message_body(chat_id, text);
        self.post_json("sendMessage", &body).await;
    }

    /// Sends `picture` to the owner's chat and frees its buffer.
    #[allow(
        clippy::large_stack_frames,
        reason = "part of the bot task's future, which embassy keeps in a static pool"
    )]
    async fn send_photo(&mut self, picture: Picture) {
        let kind = picture.kind;
        // Without an owner nobody can switch a mode on.
        let Some(owner) = self.owner else {
            picture.free();
            return;
        };
        let reason = match kind {
            Kind::Photo => Reason::Asked,
            Kind::Timelapse => Reason::Timelapse,
            Kind::Motion => Reason::Motion(picture.permille),
        };
        let mut caption = text::caption(self.lang, reason);
        if let Some(clock) = clock() {
            // When it was taken: in low-power mode that is a while ago.
            let taken = clock.unix() - picture.taken.elapsed().as_secs();
            let _ = write!(caption, "\n{}", DateTime::from_unix(taken));
        }
        let head = photo_form_head(owner, &caption);
        let parts = [head.as_bytes(), picture.jpeg(), PHOTO_FORM_TAIL.as_bytes()];
        for attempt in 1..=UPLOAD_ATTEMPTS {
            let t0 = Instant::now();
            let result = self
                .call(
                    "sendPhoto",
                    PHOTO_CONTENT_TYPE,
                    &parts,
                    Duration::from_secs(30),
                )
                .await;
            match result {
                Ok(_) => {
                    SENT[kind.index()].fetch_add(1, Ordering::Relaxed);
                    info!(
                        "{} photo sent: {} KiB in {} ms",
                        kind.name(),
                        picture.jpeg().len() / 1024,
                        t0.elapsed().as_millis()
                    );
                    break;
                }
                Err(e) => {
                    warn!("sendPhoto failed: {e} (attempt {attempt}/{UPLOAD_ATTEMPTS})");
                    if attempt == UPLOAD_ATTEMPTS {
                        FAILED.fetch_add(1, Ordering::Relaxed);
                    } else {
                        Timer::after(Duration::from_secs(2)).await;
                    }
                }
            }
        }
        picture.free();
    }

    /// Sets the command menu in the current language.
    async fn set_menu(&mut self) -> bool {
        self.post_json("setMyCommands", text::commands_json(self.lang))
            .await
    }

    /// Answers a message while the feeder has no owner: the first private
    /// chat that sends `/setcurrent` becomes it.
    async fn handle_unpaired(&mut self, chat: i64, text: &str) {
        // Groups have negative ids; the settings don't accept them.
        if chat <= 0 {
            self.send_text(chat, text::unpaired_group(self.lang)).await;
        } else if is_set_current(text) {
            let saved = self.store.save_owner(chat).await;
            match &saved {
                Ok(()) => info!("paired with chat {chat}"),
                Err(e) => warn!("paired with chat {chat}, but not saved: {e}"),
            }
            self.owner = Some(chat);
            self.send_text(chat, text::paired(self.lang, saved.is_ok()))
                .await;
        } else {
            info!("message from chat {chat}: telling it how to pair");
            let reply = text::unpaired(self.lang, chat);
            self.send_text(chat, &reply).await;
        }
    }

    /// Answers one message.
    #[allow(
        clippy::large_stack_frames,
        reason = "part of the bot task's future, which embassy keeps in a static pool"
    )]
    async fn handle(&mut self, message: Message) {
        let Some(text) = message.text else {
            return;
        };
        let chat = message.chat_id;
        let Some(owner) = self.owner else {
            self.handle_unpaired(chat, &text).await;
            return;
        };
        if chat != owner {
            warn!("ignored a message from chat {chat} (not the configured chat_id)");
            return;
        }
        // Low-power mode: stay online for the next command.
        self.awake_until = Instant::now() + AWAKE;
        if is_set_current(&text) {
            self.send_text(chat, text::already_paired(self.lang)).await;
            return;
        }
        if let Some(command) = parse_lang(&text) {
            let reply = match command {
                LangCommand::Set(lang) => {
                    self.lang = lang;
                    self.set_menu().await;
                    text::lang_set(lang)
                }
                LangCommand::Help => text::lang_help(self.lang),
            };
            self.send_text(chat, reply).await;
            return;
        }
        let command = parse_command(&text).unwrap_or(Command::Help);
        info!("command: {command:?}");
        if let Some(reply) = self.run(command) {
            self.send_text(chat, &reply).await;
        }
    }

    /// Carries out a command and returns the answer; `None` if a photo is
    /// the answer.
    fn run(&self, command: Command) -> Option<String> {
        let lang = self.lang;
        Some(match command {
            Command::Help => text::help(lang).into(),
            Command::Photo => {
                PHOTO_REQUEST.store(true, Ordering::Relaxed);
                return None;
            }
            Command::Timelapse(seconds) => match seconds.unwrap_or(DEFAULT_TIMELAPSE_S) {
                0 => {
                    TIMELAPSE_S.store(0, Ordering::Relaxed);
                    text::timelapse_off(lang).into()
                }
                s if !(MIN_TIMELAPSE_S..=MAX_TIMELAPSE_S).contains(&s) => {
                    text::timelapse_range(lang, MIN_TIMELAPSE_S, MAX_TIMELAPSE_S)
                }
                s => {
                    LOW_POWER.store(false, Ordering::Relaxed);
                    TIMELAPSE_S.store(s, Ordering::Relaxed);
                    text::timelapse_on(lang, s)
                }
            },
            Command::Motion(Some(p)) | Command::LowPower(Some(p)) if !(1..=1000).contains(&p) => {
                text::sensitivity_range(lang).into()
            }
            Command::Motion(permille) => {
                if let Some(p) = permille {
                    PERMILLE.store(p, Ordering::Relaxed);
                }
                LOW_POWER.store(false, Ordering::Relaxed);
                MOTION_ON.store(true, Ordering::Relaxed);
                text::motion_on(lang, PERMILLE.load(Ordering::Relaxed), MOTION_GAP.as_secs())
            }
            Command::LowPower(permille) => {
                if let Some(p) = permille {
                    PERMILLE.store(p, Ordering::Relaxed);
                }
                TIMELAPSE_S.store(0, Ordering::Relaxed);
                MOTION_ON.store(false, Ordering::Relaxed);
                LOW_POWER.store(true, Ordering::Relaxed);
                text::low_power_on(
                    lang,
                    PERMILLE.load(Ordering::Relaxed),
                    AWAKE.as_secs(),
                    BURST_PICTURES,
                )
            }
            Command::Stop => {
                TIMELAPSE_S.store(0, Ordering::Relaxed);
                MOTION_ON.store(false, Ordering::Relaxed);
                LOW_POWER.store(false, Ordering::Relaxed);
                text::stopped(lang).into()
            }
            Command::Status => status(lang),
            Command::Unknown => text::unknown(lang).into(),
        })
    }

    /// Whether low-power mode wants the radio off now.
    fn sleep_due(&self) -> bool {
        LOW_POWER.load(Ordering::Relaxed) && Instant::now() >= self.awake_until && READY.is_empty()
    }
}

/// The `/status` answer.
fn status(lang: Lang) -> String {
    let time = clock().map(|clock| format!("{}", clock.now()));
    let free = |memory: MemoryCapability| esp_alloc::HEAP.free_caps(memory.into()) / 1024;
    let sent = |kind: Kind| SENT[kind.index()].load(Ordering::Relaxed);
    text::status(
        lang,
        &Status {
            timelapse_s: TIMELAPSE_S.load(Ordering::Relaxed),
            motion: MOTION_ON.load(Ordering::Relaxed),
            low_power: LOW_POWER.load(Ordering::Relaxed),
            permille: PERMILLE.load(Ordering::Relaxed),
            permille_now: MOTION_NOW.load(Ordering::Relaxed),
            fps_x10: FPS_X10.load(Ordering::Relaxed),
            sent: [sent(Kind::Photo), sent(Kind::Motion), sent(Kind::Timelapse)],
            failed: FAILED.load(Ordering::Relaxed),
            skipped: SKIPPED.load(Ordering::Relaxed),
            saved: CARD_OK
                .load(Ordering::Relaxed)
                .then(|| SAVED.load(Ordering::Relaxed)),
            rssi: net::rssi().unwrap_or(0),
            uptime_s: Instant::now().as_secs(),
            heap_kib: free(MemoryCapability::Internal),
            psram_kib: free(MemoryCapability::External),
            time: time.as_deref(),
        },
    )
}

/// Low-power mode: powers the radio down until the camera has a photo, then
/// connects again. Photos wait in [`READY`] if the network is unreachable.
async fn sleep_until_picture(stack: Stack<'static>, radio: &mut RadioSwitch) {
    info!("low power: radio off until something moves");
    radio.off().await;
    loop {
        READY.ready_to_receive().await;
        let t0 = Instant::now();
        info!("low power: photo taken, connecting");
        radio.on();
        if with_timeout(WAKE_TIMEOUT, stack.wait_config_up())
            .await
            .is_ok()
        {
            info!("low power: online after {} ms", t0.elapsed().as_millis());
            return;
        }
        warn!(
            "low power: no network, radio off, next attempt in {} s",
            WAKE_RETRY.as_secs()
        );
        radio.off().await;
        Timer::after(WAKE_RETRY).await;
    }
}

/// Takes over the time from NTP for the captions, the file dates and TLS.
fn use_clock(clock: Clock) {
    set_clock(clock);
    https::set_time(clock.unix());
}

/// Asks NTP for the time until it answers: certificates can't be checked
/// without it.
async fn sync_clock(stack: Stack<'static>) -> Clock {
    let mut retry = Duration::from_secs(2);
    loop {
        match Clock::sync(stack, NTP_SERVER).await {
            Ok(clock) => {
                use_clock(clock);
                return clock;
            }
            Err(e) => {
                warn!(
                    "NTP query to {NTP_SERVER} failed: {e}; retrying in {} s",
                    retry.as_secs()
                );
                Timer::after(retry).await;
                retry = (retry * 2).min(Duration::from_secs(60));
            }
        }
    }
}

/// Waits for the network, syncs the clock, then runs the bot.
#[allow(
    clippy::large_stack_frames,
    reason = "the TLS session lives in the task's future, which embassy keeps in a static pool"
)]
#[embassy_executor::task]
pub async fn bot_task(stack: Stack<'static>, mut radio: RadioSwitch, mut bot: Bot) {
    stack.wait_config_up().await;
    net::print_config(stack);
    let clock = sync_clock(stack).await;
    info!("NTP: {}", clock.now());
    let started_unix = clock.unix();
    let mut synced_at = Instant::now();

    if bot.set_menu().await {
        info!("bot online, waiting for commands");
    }
    if let Some(owner) = bot.owner {
        let text = text::online(bot.lang);
        bot.send_text(owner, &text).await;
    }

    let mut offset: i64 = 0;
    loop {
        if synced_at.elapsed() >= CLOCK_RESYNC {
            // Quietly keep the old time if NTP doesn't answer now.
            if let Ok(clock) = Clock::sync(stack, NTP_SERVER).await {
                use_clock(clock);
            }
            synced_at = Instant::now();
        }
        if let Ok(picture) = READY.try_receive() {
            bot.send_photo(picture).await;
            continue;
        }
        // Long poll, cut short when the camera has a photo: the updates
        // aren't confirmed yet, so Telegram sends them again next time.
        // In low-power mode it ends when the radio goes off; right after a
        // wake-up it only picks up the commands that are already waiting.
        let poll_s = if LOW_POWER.load(Ordering::Relaxed) {
            let awake = bot.awake_until.saturating_duration_since(Instant::now());
            awake.as_secs().min(POLL_S)
        } else {
            POLL_S
        };
        let method = format!(
            "getUpdates?offset={offset}&timeout={poll_s}&limit=5&allowed_updates=%5B%22message%22%5D"
        );
        let poll = bot.call(&method, "", &[], Duration::from_secs(poll_s));
        let len = match select(poll, READY.ready_to_receive()).await {
            Either::Second(()) => continue,
            Either::First(Ok(len)) => len,
            Either::First(Err(e)) => {
                warn!("getUpdates failed: {e}");
                if bot.sleep_due() {
                    sleep_until_picture(stack, &mut radio).await;
                    continue;
                }
                Timer::after(Duration::from_secs(5)).await;
                continue;
            }
        };
        let Some(updates) = core::str::from_utf8(&bot.buf[..len])
            .ok()
            .and_then(parse_updates)
        else {
            warn!("getUpdates: unexpected answer");
            Timer::after(Duration::from_secs(5)).await;
            continue;
        };
        // Only when no command is left: there may be more than one answer's worth.
        if updates.is_empty() && bot.sleep_due() {
            sleep_until_picture(stack, &mut radio).await;
            continue;
        }
        for update in updates {
            offset = update.update_id + 1;
            let Some(message) = update.message else {
                continue;
            };
            if message.date + STALE_S < started_unix {
                info!("skipped a message sent before the feeder started");
                continue;
            }
            bot.handle(message).await;
        }
    }
}
