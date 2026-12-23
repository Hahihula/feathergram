//! The `/lang` and `/setcurrent` commands. The other commands are the ones of
//! the XIAO app helpers (`xiao_esp32s3_sense_app::telegram::parse_command`).

use crate::lang::Lang;

/// What `/lang` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LangCommand {
    /// `/lang cs`, `/lang en`: switch.
    Set(Lang),
    /// `/lang` alone or with an unknown language: explain.
    Help,
}

/// Splits `/word arg`, `None` if `text` is no command. Drops the bot's name
/// from `/word@BotName`, as Telegram sends it in groups.
fn split(text: &str) -> Option<(&str, &str)> {
    let rest = text.trim().strip_prefix('/')?;
    let (word, arg) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    Some((word.split('@').next().unwrap_or(word), arg))
}

/// Whether `text` is `/setcurrent`: pair the feeder with this chat.
#[must_use]
pub fn is_set_current(text: &str) -> bool {
    split(text).is_some_and(|(word, _)| word.eq_ignore_ascii_case("setcurrent"))
}

/// Parses `/lang [code]`, `None` if `text` is something else.
#[must_use]
pub fn parse_lang(text: &str) -> Option<LangCommand> {
    let (word, arg) = split(text)?;
    if !word.eq_ignore_ascii_case("lang") {
        return None;
    }
    Some(Lang::from_code(arg).map_or(LangCommand::Help, LangCommand::Set))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_current_command() {
        assert!(is_set_current("/setcurrent"));
        assert!(is_set_current(" /SetCurrent@SomeBot "));
        assert!(!is_set_current("setcurrent"));
        assert!(!is_set_current("/setcurrently"));
        assert!(!is_set_current("/start"));
    }

    #[test]
    fn lang_command() {
        assert_eq!(parse_lang("/lang cs"), Some(LangCommand::Set(Lang::Cs)));
        assert_eq!(parse_lang(" /LANG  CZ "), Some(LangCommand::Set(Lang::Cs)));
        assert_eq!(
            parse_lang("/lang@SomeBot en"),
            Some(LangCommand::Set(Lang::En))
        );
        assert_eq!(parse_lang("/lang"), Some(LangCommand::Help));
        assert_eq!(parse_lang("/lang de"), Some(LangCommand::Help));
        assert_eq!(parse_lang("/language en"), None);
        assert_eq!(parse_lang("/photo"), None);
        assert_eq!(parse_lang("lang cs"), None);
    }
}
