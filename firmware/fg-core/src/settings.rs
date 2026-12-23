//! Checks for the values of the setup (`SETUP.TXT` or the USB console). The
//! error texts are shown to the user there.

use crate::lang::Lang;

/// Checks that `token` looks like `123456789:AAH...`, what @BotFather hands
/// out. The error says what is wrong without quoting the token.
///
/// # Errors
///
/// The reason, for the user.
pub fn check_token(token: &str) -> Result<(), &'static str> {
    if token.starts_with("bot") {
        return Err("remove \"bot\" from the start of the token");
    }
    let Some((id, secret)) = token.split_once(':') else {
        return Err("expected <numbers>:<letters>, as sent by @BotFather");
    };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("the part before ':' must be a number");
    }
    if secret.len() < 30 {
        return Err("the part after ':' is too short");
    }
    if !secret
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("the part after ':' has characters that don't belong there");
    }
    Ok(())
}

/// Checks a Telegram chat id: a positive number (groups aren't supported).
///
/// # Errors
///
/// The reason, for the user.
pub fn check_chat_id(id: &str) -> Result<(), &'static str> {
    match id.parse::<i64>() {
        Ok(id) if id > 0 => Ok(()),
        _ => Err("must be a positive whole number"),
    }
}

/// Checks a language code, see [`Lang::from_code`].
///
/// # Errors
///
/// The reason, for the user.
pub fn check_language(code: &str) -> Result<(), &'static str> {
    Lang::from_code(code).map(|_| ()).ok_or("must be cs or en")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens() {
        const SECRET: &str = "AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw";
        let with = |s: &str| alloc::format!("{s}{SECRET}");
        assert_eq!(check_token(&with("123456789:")), Ok(()));
        assert!(check_token(&with("bot123456789:")).is_err());
        assert!(check_token(&with("12a:")).is_err());
        assert!(check_token(&with(":")).is_err());
        assert!(check_token(SECRET).is_err());
        assert!(check_token("123:short").is_err());
        assert!(check_token(&with("123: ")).is_err());
    }

    #[test]
    fn chat_ids_and_languages() {
        assert_eq!(check_chat_id("5551234"), Ok(()));
        assert!(check_chat_id("-100200").is_err());
        assert!(check_chat_id("0").is_err());
        assert!(check_chat_id("me").is_err());
        assert_eq!(check_language("cz"), Ok(()));
        assert!(check_language("cs/en").is_err());
    }
}
