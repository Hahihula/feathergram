//! The settings: stored in flash, set with `SETUP.TXT` on the SD card or on
//! the USB console (`esp-hal-provisioning`).
//!
//! - Nothing stored: `SETUP.TXT` gets a template, the USB console asks, and
//!   whichever answers first wins.
//! - Settings stored: a `SETUP.TXT` on the card changes the fields in it.
//! - The stored Wi-Fi can't be reached: the Wi-Fi setup starts again.

use alloc::{
    format,
    string::{String, ToString},
};
use core::fmt::Debug;

use embassy_time::{Duration, with_timeout};
use esp_hal::{
    Async,
    peripherals::{FLASH, USB_DEVICE, WIFI},
    usb::usb_serial_jtag::UsbSerialJtag,
};
use esp_hal_provisioning::{
    Field, NoVerify, Options, Request, Schema, Transport, Values,
    cli::Cli,
    file::{
        self, FileSystem, FileTransport, Fingerprint,
        format::{FILE_HEADER, template},
        sd::SdFileSystem,
    },
    provision,
    store::{self, EspFlashStore, Store},
    wifi::{self, WifiConfig, WifiCredentials},
};
use esp_radio::wifi::WifiController;
use fg_core::{lang::Lang, settings};
use log::{info, warn};
use xiao_esp32s3_sense::sdcard::{MAX_CLOCK, SdCard};

/// The setup file on the card.
pub const SETUP_FILE: &str = "SETUP.TXT";
/// How long the console may take to print that the settings were saved.
const CONSOLE_TIMEOUT: Duration = Duration::from_secs(1);

/// The `[feathergram]` section.
static SCHEMA: Schema = Schema::new(
    "feathergram",
    "Feathergram",
    &[
        Field::secret(
            "bot_token",
            "Token bota / Bot token",
            "Pošle ti ho @BotFather v Telegramu / @BotFather sends it to you on Telegram",
        )
        .with_len(32, 100)
        .with_validator(settings::check_token),
        Field::text(
            "chat_id",
            "Chat id",
            "Tvůj Telegram chat. Nech prázdné a pošli botovi /setcurrent / \
             Your Telegram chat. Leave it empty and send /setcurrent to the bot",
        )
        .optional()
        .with_validator(settings::check_chat_id),
        Field::text(
            "language",
            "Jazyk / Language",
            "cs = čeština (výchozí), en = angličtina / cs = Czech (default), en = English",
        )
        .optional()
        .with_validator(settings::check_language),
    ],
);

/// The `[feathergram]` settings.
pub struct Settings {
    pub token: String,
    /// The chat that controls the feeder.
    pub owner: Option<i64>,
    /// The language after a start.
    pub lang: Lang,
}

impl Settings {
    fn from_values(values: &Values) -> Self {
        Self {
            token: values.get("bot_token").unwrap_or_default().to_string(),
            owner: values.get("chat_id").and_then(|id| id.parse().ok()),
            lang: values
                .get("language")
                .and_then(Lang::from_code)
                .unwrap_or_default(),
        }
    }
}

/// The stored settings, for changes while the application runs.
pub struct SettingsStore(EspFlashStore<'static>);

impl SettingsStore {
    /// Stores the chat that controls the feeder.
    ///
    /// # Errors
    ///
    /// If the flash fails.
    pub async fn save_owner(&mut self, chat: i64) -> Result<(), String> {
        let key = format!("{}/chat_id", SCHEMA.namespace);
        self.0.write(&key, &chat.to_string()).await.map_err(debug)
    }
}

/// What [`run`] hands to the application.
pub struct Setup {
    pub wifi: WifiCredentials,
    pub settings: Settings,
    pub store: SettingsStore,
    pub card: SdCard<'static>,
    /// What was left in `SETUP.TXT` (e.g. rejected settings): not to be
    /// applied again until it changes.
    pub handled: Option<Fingerprint>,
}

/// The USB console. Without a computer (or a terminal) at the other end,
/// writes wait forever: fine while asking, because the questions appear as
/// soon as a terminal opens, but not once the SD card has answered.
struct Console(Cli<UsbSerialJtag<'static, Async>>);

impl Transport for Console {
    type Error = <Cli<UsbSerialJtag<'static, Async>> as Transport>::Error;

    async fn collect(&mut self, request: &Request<'_>) -> Result<Values, Self::Error> {
        self.0.collect(request).await
    }

    async fn finished(&mut self, schema: &Schema) -> Result<(), Self::Error> {
        with_timeout(CONSOLE_TIMEOUT, self.0.finished(schema))
            .await
            .unwrap_or(Ok(()))
    }
}

/// Loads the settings, applies `SETUP.TXT` and asks for what is missing.
/// Returns once Wi-Fi has worked with the settings.
///
/// # Errors
///
/// If the radio or the flash fails.
#[allow(
    clippy::large_stack_frames,
    reason = "called once from main, at start-up"
)]
pub async fn run(
    flash: FLASH<'static>,
    usb: USB_DEVICE<'static>,
    radio: WIFI<'_>,
    card: SdCard<'static>,
) -> Result<Setup, String> {
    let mut store = store::nvs_store(flash).map_err(debug)?;
    let mut controller = WifiController::new(radio, Default::default()).map_err(debug)?;
    let mut sd = FileTransport::new(
        SdFileSystem::new(card)
            .on_error(|card| card.reset())
            .on_success(|card| {
                let _ = card.set_clock(MAX_CLOCK);
            }),
    );
    let wifi_config = WifiConfig::default();

    // Changes to stored settings.
    let mut creds = store::load(&mut store, &wifi::SCHEMA)
        .await
        .map_err(debug)?
        .as_ref()
        .and_then(WifiCredentials::from_values);
    let app = store::load(&mut store, &SCHEMA).await.map_err(debug)?;
    if creds.is_some() {
        match wifi::update(&mut controller, &mut store, &mut sd, &wifi_config).await {
            Ok(file::Update::Applied(new)) => {
                info!("{SETUP_FILE}: Wi-Fi changed");
                creds = Some(new);
            }
            Ok(file::Update::Rejected(reason)) => warn!("{SETUP_FILE}: Wi-Fi rejected: {reason}"),
            Ok(_) => {}
            Err(e) => info!("no SD card to read {SETUP_FILE} from ({e:?})"),
        }
    }
    if app.is_some() {
        match file::update(&SCHEMA, &mut store, &mut sd, &mut NoVerify).await {
            Ok(file::Update::Applied(_)) => info!("{SETUP_FILE}: settings changed"),
            Ok(file::Update::Rejected(reason)) => {
                warn!("{SETUP_FILE}: settings rejected: {reason}");
            }
            Ok(_) | Err(_) => {}
        }
    }

    if creds.is_none() && app.is_none() {
        sd = write_full_template(sd).await;
    }

    let console = Console(Cli::new(UsbSerialJtag::new(usb).into_async()));
    let mut transports = (console, sd);
    let creds = match creds {
        // The update above has left it connected.
        Some(creds) if controller.is_connected() => creds,
        _ => {
            info!("connecting to Wi-Fi; setup: {SETUP_FILE} on the SD card or this console");
            wifi::provision(&mut controller, &mut store, &mut transports, &wifi_config)
                .await
                .map_err(debug)?
        }
    };
    let app = provision(
        &SCHEMA,
        &mut store,
        &mut transports,
        &mut NoVerify,
        &Options::default(),
    )
    .await
    .map_err(debug)?;

    let mut sd = transports.1;
    let handled = sd.pending().await.ok().flatten();
    let settings = Settings::from_values(&app);
    info!(
        "settings: Wi-Fi '{}', language {}, {}",
        creds.ssid,
        settings.lang.code(),
        if settings.owner.is_some() {
            "paired with a chat"
        } else {
            "not paired yet: send /setcurrent to the bot"
        }
    );
    // The application starts the radio again, with its own reconnect.
    let _ = controller.disconnect_async().await;
    Ok(Setup {
        wifi: creds,
        settings,
        store: SettingsStore(store),
        card: sd.into_inner().into_inner().0,
        handled,
    })
}

/// Puts a template with both sections on a card without `SETUP.TXT`, so it
/// has to go to the computer only once. Cards inserted later get the
/// sections one by one.
#[allow(
    clippy::large_stack_frames,
    reason = "called once from main, at start-up"
)]
async fn write_full_template(
    sd: FileTransport<SdFileSystem<SdCard<'static>>>,
) -> FileTransport<SdFileSystem<SdCard<'static>>> {
    let mut fs = sd.into_inner();
    if matches!(fs.read(SETUP_FILE).await, Ok(None)) {
        let section = |schema| {
            template(&Request {
                schema,
                choices: &[],
                current: None,
                attempt: 1,
                last_error: None,
            })
        };
        let text = format!(
            "{FILE_HEADER}\n\n{}\n{}",
            section(&wifi::SCHEMA),
            section(&SCHEMA)
        );
        match fs.write(SETUP_FILE, text.as_bytes()).await {
            Ok(()) => info!("wrote a template to {SETUP_FILE} on the SD card"),
            Err(e) => warn!("could not write {SETUP_FILE}: {e:?}"),
        }
    }
    FileTransport::new(fs)
}

fn debug(e: impl Debug) -> String {
    format!("{e:?}")
}
