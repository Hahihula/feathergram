//! The languages the bot speaks.

/// A language of the bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    /// Czech, used when the configuration doesn't say.
    #[default]
    Cs,
    /// English.
    En,
}

impl Lang {
    /// The language called `code`: `cs` (or `cz`) or `en`, in any case.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim();
        if code.eq_ignore_ascii_case("cs") || code.eq_ignore_ascii_case("cz") {
            Some(Self::Cs)
        } else if code.eq_ignore_ascii_case("en") {
            Some(Self::En)
        } else {
            None
        }
    }

    /// The code [`from_code`](Self::from_code) accepts.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Cs => "cs",
            Self::En => "en",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert_eq!(Lang::from_code("cs"), Some(Lang::Cs));
        assert_eq!(Lang::from_code(" CZ "), Some(Lang::Cs));
        assert_eq!(Lang::from_code("En"), Some(Lang::En));
        assert_eq!(Lang::from_code("de"), None);
        assert_eq!(Lang::from_code(""), None);
        assert_eq!(Lang::default(), Lang::Cs);
        for lang in [Lang::Cs, Lang::En] {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
        }
    }
}
