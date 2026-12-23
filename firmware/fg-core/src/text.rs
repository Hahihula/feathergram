//! Everything the bot says, in Czech and English. Each function handles both
//! languages, so the compiler finds a missing translation.

use alloc::{format, string::String};
use core::fmt::Write;

use crate::lang::Lang;

/// `cs` or `en`, by `lang`.
const fn pick(lang: Lang, cs: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Cs => cs,
        Lang::En => en,
    }
}

/// A share of the picture: `150 ‰ (15 %)`. The commands take per mille; the
/// percentage is there because `‰` is easily read as `%`.
fn share(lang: Lang, permille: u16) -> String {
    let (whole, tenth) = (permille / 10, permille % 10);
    match (tenth, lang) {
        (0, _) => format!("{permille} ‰ ({whole} %)"),
        (_, Lang::Cs) => format!("{permille} ‰ ({whole},{tenth} %)"),
        (_, Lang::En) => format!("{permille} ‰ ({whole}.{tenth} %)"),
    }
}

/// The command menu Telegram shows, the body of `setMyCommands`.
#[must_use]
pub const fn commands_json(lang: Lang) -> &'static str {
    match lang {
        Lang::Cs => {
            r#"{"commands":[
{"command":"photo","description":"Vyfotit teď"},
{"command":"lowpower","description":"Fotky při pohybu, Wi-Fi mezitím vypnutá: /lowpower [citlivost 1-1000]"},
{"command":"motion","description":"Fotka, když se něco pohne: /motion [citlivost 1-1000]"},
{"command":"timelapse","description":"Fotka každých n sekund: /timelapse 60, 0 = vypnout"},
{"command":"stop","description":"Vypnout časosběr, pohyb i úsporný režim"},
{"command":"status","description":"Stav krmítka a připojení"},
{"command":"lang","description":"Jazyk: /lang cs nebo /lang en"},
{"command":"help","description":"Co umím"}]}"#
        }
        Lang::En => {
            r#"{"commands":[
{"command":"photo","description":"Take a photo now"},
{"command":"lowpower","description":"Motion photos with Wi-Fi off in between: /lowpower [sensitivity 1-1000]"},
{"command":"motion","description":"A photo when something moves: /motion [sensitivity 1-1000]"},
{"command":"timelapse","description":"A photo every n seconds: /timelapse 60, 0 = off"},
{"command":"stop","description":"Time-lapse, motion and low-power mode off"},
{"command":"status","description":"Feeder and connection status"},
{"command":"lang","description":"Language: /lang cs or /lang en"},
{"command":"help","description":"What I can do"}]}"#
        }
    }
}

/// Sent to the owner when the feeder comes online.
#[must_use]
pub fn online(lang: Lang) -> String {
    let version = crate::VERSION;
    match lang {
        Lang::Cs => format!(
            "🐦 Feathergram v{version} je online a čeká na příkazy.\n\
             Focení při pohybu zapneš příkazem /lowpower, všechny příkazy ukáže /help."
        ),
        Lang::En => format!(
            "🐦 Feathergram v{version} is online and waiting for commands.\n\
             /lowpower starts taking photos on motion, /help lists all commands."
        ),
    }
}

/// The answer to `/help`.
#[must_use]
pub const fn help(lang: Lang) -> &'static str {
    pick(
        lang,
        "🐦 Feathergram – chytré krmítko\n\
         /photo – vyfotím teď\n\
         /lowpower – fotky při pohybu, Wi-Fi je mezitím vypnutá; /lowpower 300 = menší citlivost\n\
         /motion – fotka, když se něco pohne, Wi-Fi zůstává zapnutá; /motion 300 = menší citlivost\n\
         /timelapse 60 – fotka každých 60 s (0 = vypnout)\n\
         /stop – vypnu časosběr, pohyb i úsporný režim\n\
         /status – co právě dělám\n\
         /lang en – switch to English",
        "🐦 Feathergram – the smart bird feeder\n\
         /photo – a photo now\n\
         /lowpower – motion photos with Wi-Fi off in between; /lowpower 300 = less sensitive\n\
         /motion – a photo when something moves, Wi-Fi stays on; /motion 300 = less sensitive\n\
         /timelapse 60 – a photo every 60 s (0 = off)\n\
         /stop – time-lapse, motion and low-power mode off\n\
         /status – what I'm doing\n\
         /lang cs – přepnout do češtiny",
    )
}

/// The answer to any message while no owner chat is configured.
#[must_use]
pub fn unpaired(lang: Lang, chat: i64) -> String {
    match lang {
        Lang::Cs => format!(
            "Krmítko ještě není spárované s žádným chatem. Tvoje chat id je {chat}.\n\
             Pošli příkaz /setcurrent a spáruju se s tímto chatem.\n\n\
             Nebo ulož na SD kartu soubor SETUP.TXT s tímto obsahem a vlož ji do krmítka:\n\n\
             [feathergram]\nchat_id = {chat}"
        ),
        Lang::En => format!(
            "This feeder isn't paired with a chat yet. Your chat id is {chat}.\n\
             Send /setcurrent to pair it with this chat.\n\n\
             Or put a file SETUP.TXT with these lines on the SD card and insert it into the feeder:\n\n\
             [feathergram]\nchat_id = {chat}"
        ),
    }
}

/// The answer in a group while no owner chat is configured.
#[must_use]
pub const fn unpaired_group(lang: Lang) -> &'static str {
    pick(
        lang,
        "Krmítko ještě není spárované a se skupinou to neumím. Napiš mi v soukromém chatu.",
        "This feeder isn't paired yet, and I can't pair with a group. Message me in a private chat.",
    )
}

/// The answer to `/setcurrent`. `saved`: the pairing survives a restart.
#[must_use]
pub const fn paired(lang: Lang, saved: bool) -> &'static str {
    if saved {
        pick(
            lang,
            "✅ Spárováno! Od teď poslouchám jen tento chat, i po restartu.\n\
             Focení při pohybu zapneš příkazem /lowpower, všechny příkazy ukáže /help.",
            "✅ Paired! From now on I only listen to this chat, also after a restart.\n\
             /lowpower starts taking photos on motion, /help lists all commands.",
        )
    } else {
        pick(
            lang,
            "⚠️ Spárováno, ale nepovedlo se to uložit: po restartu pošli /setcurrent znovu.\n\
             Všechny příkazy ukáže /help.",
            "⚠️ Paired, but saving it failed: send /setcurrent again after a restart.\n\
             /help lists all commands.",
        )
    }
}

/// The answer to `/setcurrent` in the chat that is paired already.
#[must_use]
pub const fn already_paired(lang: Lang) -> &'static str {
    pick(
        lang,
        "S tímto chatem už spárovaný jsem.",
        "I'm already paired with this chat.",
    )
}

/// The answer to `/lang cs` and `/lang en`, in the new language.
#[must_use]
pub const fn lang_set(lang: Lang) -> &'static str {
    pick(
        lang,
        "Od teď mluvím česky. Po restartu zase použiju jazyk z nastavení.",
        "I speak English now. After a restart I use the configured language again.",
    )
}

/// The answer to `/lang` without a language I know.
#[must_use]
pub const fn lang_help(lang: Lang) -> &'static str {
    pick(
        lang,
        "Umím česky a anglicky: /lang cs nebo /lang en.",
        "I speak Czech and English: /lang cs or /lang en.",
    )
}

/// The answer to a command that doesn't exist.
#[must_use]
pub const fn unknown(lang: Lang) -> &'static str {
    pick(
        lang,
        "Tenhle příkaz neznám. Seznam najdeš v /help.",
        "I don't know that command. /help lists mine.",
    )
}

/// The answer to `/timelapse 0`.
#[must_use]
pub const fn timelapse_off(lang: Lang) -> &'static str {
    pick(lang, "Časosběr je vypnutý.", "Time-lapse off.")
}

/// The answer to `/timelapse` with an interval outside `min..=max`.
#[must_use]
pub fn timelapse_range(lang: Lang, min: u32, max: u32) -> String {
    match lang {
        Lang::Cs => format!("Interval musí být {min} až {max} s (nebo 0 = vypnout)."),
        Lang::En => format!("The interval must be {min} to {max} s (or 0 = off)."),
    }
}

/// The answer to `/timelapse seconds`.
#[must_use]
pub fn timelapse_on(lang: Lang, seconds: u32) -> String {
    match lang {
        Lang::Cs => format!("Časosběr je zapnutý: fotka každých {seconds} s, první hned teď."),
        Lang::En => format!("Time-lapse on: a photo every {seconds} s, the first one now."),
    }
}

/// The answer to a sensitivity outside 1 to 1000.
#[must_use]
pub const fn sensitivity_range(lang: Lang) -> &'static str {
    pick(
        lang,
        "Citlivost je změněná část obrazu v promile: 1 až 1000 (150 = 15 %).",
        "The sensitivity is the changed area in per mille: 1 to 1000 (150 = 15 %).",
    )
}

/// The answer to `/motion`.
#[must_use]
pub fn motion_on(lang: Lang, permille: u16, gap_s: u64) -> String {
    let permille = share(lang, permille);
    match lang {
        Lang::Cs => format!(
            "Hlídám pohyb: vyfotím, když se změní {permille} obrazu, nejvýš jednou za {gap_s} s."
        ),
        Lang::En => format!(
            "Motion alerts on: a photo when {permille} of the picture changes, \
             at most one every {gap_s} s."
        ),
    }
}

/// The answer to `/lowpower`.
#[must_use]
pub fn low_power_on(lang: Lang, permille: u16, awake_s: u64, pictures: u8) -> String {
    let permille = share(lang, permille);
    match lang {
        Lang::Cs => format!(
            "Úsporný režim je zapnutý, časosběr a /motion jsou vypnuté. Wi-Fi vypnu {awake_s} s \
             po tvém posledním příkazu a zapnu ji, když se změní {permille} obrazu. Pak ti \
             pošlu fotky ({pictures}).\n\
             S vypnutou Wi-Fi tě neslyším: příkazy, i /stop, počkají na další pohyb. Restart \
             krmítka úsporný režim vypne."
        ),
        Lang::En => format!(
            "Low-power mode on; time-lapse and /motion are off. Wi-Fi goes off {awake_s} s after \
             your last command and comes back when {permille} of the picture changes, to send \
             {pictures} photos.\n\
             While it is off I can't hear you: commands, also /stop, wait until the next motion. \
             Restarting the feeder ends low-power mode."
        ),
    }
}

/// The answer to `/stop`.
#[must_use]
pub const fn stopped(lang: Lang) -> &'static str {
    pick(
        lang,
        "Časosběr, hlídání pohybu i úsporný režim jsou vypnuté.",
        "Time-lapse, motion alerts and low-power mode off.",
    )
}

/// Why a photo was taken, for its caption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// `/photo`
    Asked,
    /// The time-lapse.
    Timelapse,
    /// Motion, with the changed area in ‰.
    Motion(u16),
}

/// The caption of a photo, without its time.
#[must_use]
pub fn caption(lang: Lang, reason: Reason) -> String {
    match (reason, lang) {
        (Reason::Asked, Lang::Cs) => String::from("📷 Fotka"),
        (Reason::Asked, Lang::En) => String::from("📷 Photo"),
        (Reason::Timelapse, Lang::Cs) => String::from("⏱ Časosběr"),
        (Reason::Timelapse, Lang::En) => String::from("⏱ Time-lapse"),
        (Reason::Motion(p), Lang::Cs) => {
            let p = share(lang, p);
            format!("🐦 Pohyb: změnilo se {p} obrazu")
        }
        (Reason::Motion(p), Lang::En) => {
            let p = share(lang, p);
            format!("🐦 Motion: {p} of the picture changed")
        }
    }
}

/// What `/status` reports.
#[derive(Debug, Clone, Copy, Default)]
pub struct Status<'a> {
    /// Seconds between time-lapse photos, 0 = off.
    pub timelapse_s: u32,
    /// `/motion` is on.
    pub motion: bool,
    /// `/lowpower` is on.
    pub low_power: bool,
    /// The sensitivity in ‰.
    pub permille: u16,
    /// The changed area right now in ‰.
    pub permille_now: u16,
    /// Frames per second, times 10.
    pub fps_x10: u32,
    /// Photos sent: asked for, motion, time-lapse.
    pub sent: [u32; 3],
    /// Photos that couldn't be sent.
    pub failed: u32,
    /// Photos not sent because too many were waiting.
    pub skipped: u32,
    /// Photos saved on the card since the start, `None` without a usable card.
    pub saved: Option<u32>,
    /// Wi-Fi signal in dBm.
    pub rssi: i32,
    /// Seconds since the start.
    pub uptime_s: u64,
    /// Free internal heap in KiB.
    pub heap_kib: usize,
    /// Free PSRAM in KiB.
    pub psram_kib: usize,
    /// The date and time, if known.
    pub time: Option<&'a str>,
}

/// The answer to `/status`.
#[must_use]
pub fn status(lang: Lang, s: &Status<'_>) -> String {
    let mut o = String::with_capacity(512);
    let cs = lang == Lang::Cs;
    let _ = writeln!(o, "🐦 Feathergram v{}", crate::VERSION);
    let _ = match (s.timelapse_s, cs) {
        (0, true) => writeln!(o, "Časosběr: vypnutý"),
        (0, false) => writeln!(o, "Time-lapse: off"),
        (t, true) => writeln!(o, "Časosběr: každých {t} s"),
        (t, false) => writeln!(o, "Time-lapse: every {t} s"),
    };
    let _ = match (s.low_power, cs) {
        (true, true) => writeln!(o, "Úsporný režim: zapnutý, Wi-Fi je mezi pohyby vypnutá"),
        (false, true) => writeln!(o, "Úsporný režim: vypnutý"),
        (true, false) => writeln!(o, "Low power: on, Wi-Fi off between motions"),
        (false, false) => writeln!(o, "Low power: off"),
    };
    let (p, now) = (share(lang, s.permille), share(lang, s.permille_now));
    let _ = match (s.motion || s.low_power, cs) {
        (true, true) => writeln!(o, "Pohyb: hlídám od {p} (teď {now})"),
        (false, true) => writeln!(o, "Pohyb: nehlídám"),
        (true, false) => writeln!(o, "Motion: on at {p} (now {now})"),
        (false, false) => writeln!(o, "Motion: off"),
    };
    let (fps, tenth) = (s.fps_x10 / 10, s.fps_x10 % 10);
    let [asked, motion, timelapse] = s.sent;
    let (failed, skipped) = (s.failed, s.skipped);
    let (h, min) = (s.uptime_s / 3600, s.uptime_s / 60 % 60);
    let (rssi, heap, psram) = (s.rssi, s.heap_kib, s.psram_kib);
    if cs {
        let _ = writeln!(o, "Kamera: {fps},{tenth} snímků/s");
        let _ = writeln!(
            o,
            "Odesláno: na přání {asked}, pohyb {motion}, časosběr {timelapse} \
             (chyby {failed}, vynecháno {skipped})"
        );
        let _ = match s.saved {
            Some(n) => writeln!(o, "SD karta: od startu uloženo {n}"),
            None => writeln!(o, "SD karta: žádná nebo nejde použít, fotky jen posílám"),
        };
        let _ = writeln!(o, "Wi-Fi: {rssi} dBm\nBěžím: {h} h {min} min");
        let _ = write!(o, "Volná paměť: {heap} KiB, PSRAM {psram} KiB");
    } else {
        let _ = writeln!(o, "Camera: {fps}.{tenth} frames/s");
        let _ = writeln!(
            o,
            "Sent: {asked} on request, {motion} motion, {timelapse} time-lapse \
             ({failed} failed, {skipped} skipped)"
        );
        let _ = match s.saved {
            Some(n) => writeln!(o, "SD card: {n} saved since the start"),
            None => writeln!(o, "SD card: none or not usable, photos are only sent"),
        };
        let _ = writeln!(o, "Wi-Fi: {rssi} dBm\nUptime: {h} h {min} min");
        let _ = write!(o, "Free memory: {heap} KiB, PSRAM {psram} KiB");
    }
    if let Some(time) = s.time {
        let _ = write!(o, "\n{time}");
    }
    o
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    const BOTH: [Lang; 2] = [Lang::Cs, Lang::En];

    /// The command words in the menu JSON, in order.
    fn menu(lang: Lang) -> Vec<&'static str> {
        commands_json(lang)
            .split("\"command\":\"")
            .skip(1)
            .filter_map(|s| s.split('"').next())
            .collect()
    }

    #[test]
    fn menus_match_and_fit_telegram() {
        assert_eq!(menu(Lang::Cs), menu(Lang::En));
        assert_eq!(menu(Lang::Cs).len(), 8);
        for lang in BOTH {
            for description in commands_json(lang).split("\"description\":\"").skip(1) {
                let n = description.split('"').next().unwrap().chars().count();
                assert!((3..=256).contains(&n));
            }
        }
    }

    #[test]
    fn help_lists_every_command() {
        for lang in BOTH {
            for word in menu(lang).into_iter().filter(|w| *w != "help") {
                assert!(help(lang).contains(&format!("/{word}")), "{lang:?} {word}");
            }
        }
    }

    #[test]
    fn shares_show_percent_too() {
        assert_eq!(share(Lang::Cs, 150), "150 ‰ (15 %)");
        assert_eq!(share(Lang::Cs, 945), "945 ‰ (94,5 %)");
        assert_eq!(share(Lang::En, 5), "5 ‰ (0.5 %)");
        assert_eq!(share(Lang::En, 1000), "1000 ‰ (100 %)");
    }

    #[test]
    fn numbers_appear_in_both_languages() {
        for lang in BOTH {
            let t = unpaired(lang, 5_551_234);
            assert!(t.contains("chat_id = 5551234") && t.contains("/setcurrent"));
            assert!(timelapse_on(lang, 77).contains("77 s"));
            let t = low_power_on(lang, 15, 60, 4);
            assert!(t.contains("15 ‰") && t.contains("60 s") && t.contains('4'));
            let t = motion_on(lang, 15, 10);
            assert!(t.contains("15 ‰") && t.contains("10 s"));
            assert!(caption(lang, Reason::Motion(42)).contains("42 ‰"));
            assert!(online(lang).contains(crate::VERSION));
        }
    }

    #[test]
    fn status_reports_modes_and_card() {
        let mut s = Status {
            low_power: true,
            permille: 15,
            fps_x10: 277,
            sent: [1, 2, 3],
            uptime_s: 3_720,
            time: Some("2026-12-24 10:00:00 UTC"),
            ..Status::default()
        };
        let cs = status(Lang::Cs, &s);
        assert!(cs.contains("Úsporný režim: zapnutý"));
        assert!(cs.contains("hlídám od 15 ‰"));
        assert!(cs.contains("27,7 snímků/s"));
        assert!(cs.contains("1 h 2 min"));
        assert!(cs.contains("SD karta: žádná"));
        assert!(cs.ends_with("UTC"));
        s.low_power = false;
        s.saved = Some(9);
        let en = status(Lang::En, &s);
        assert!(en.contains("Motion: off") && en.contains("Low power: off"));
        assert!(en.contains("SD card: 9 saved"));
    }
}
