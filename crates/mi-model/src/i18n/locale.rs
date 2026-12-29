use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UiLanguagePreference {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "zh-Hans")]
    ZhHans,
    #[serde(rename = "en")]
    En,
}

impl UiLanguagePreference {
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::System)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::ZhHans => "zh-Hans",
            Self::En => "en",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResolvedLocale {
    #[default]
    #[serde(rename = "zh-Hans")]
    ZhHans,
    #[serde(rename = "en")]
    En,
}

impl ResolvedLocale {
    pub const fn index(self) -> usize {
        match self {
            Self::ZhHans => 0,
            Self::En => 1,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ZhHans => "zh-Hans",
            Self::En => "en",
        }
    }

    pub const fn resolve(pref: UiLanguagePreference, system_locale: Self) -> Self {
        match pref {
            UiLanguagePreference::System => system_locale,
            UiLanguagePreference::ZhHans => Self::ZhHans,
            UiLanguagePreference::En => Self::En,
        }
    }

    pub fn from_bcp47_tags<S: AsRef<str>>(tags: &[S]) -> Self {
        tags.iter()
            .find_map(|tag| Self::from_tag(tag.as_ref()))
            .unwrap_or_default()
    }

    fn from_tag(tag: &str) -> Option<Self> {
        let language = tag.trim().split(['-', '_']).next()?;
        if language.eq_ignore_ascii_case("zh") {
            Some(Self::ZhHans)
        } else if language.eq_ignore_ascii_case("en") {
            Some(Self::En)
        } else {
            None
        }
    }

    pub const fn select<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::ZhHans => zh,
            Self::En => en,
        }
    }
}
