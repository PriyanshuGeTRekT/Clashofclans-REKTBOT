//! The languages of the window. A text without a translation shows in English.
use serde_json::{json, Value};

macro_rules! languages {
    ($($code:literal $name:literal),* $(,)?) => {
        const LANGUAGES: &[(&str, &str, &str)] = &[$(($code, $name, include_str!(concat!("../../../lang/", $code, ".json")))),*];
    };
}

languages! {
    "ar" "العربية", "de" "Deutsch", "es" "Español", "fa" "فارسی", "fi" "Suomi", "fr" "Français", "hi" "हिन्दी", "id" "Bahasa Indonesia",
    "it" "Italiano", "ja" "日本語", "ko" "한국어", "ms" "Bahasa Melayu", "nl" "Nederlands", "no" "Norsk", "pl" "Polski", "pt" "Português (Brasil)",
    "ru" "Русский", "th" "ไทย", "tr" "Türkçe", "tw" "繁體中文", "uk" "Українська", "vi" "Tiếng Việt", "zh" "简体中文",
}

pub fn list() -> Value {
    std::iter::once(json!(["en", "English"])).chain(LANGUAGES.iter().map(|l| json!([l.0, l.1]))).collect()
}

/// The translations of a language as one JSON object.
pub fn of(code: &str) -> Value {
    LANGUAGES.iter().find(|l| l.0 == code).and_then(|l| serde_json::from_str(l.2).ok()).unwrap_or_else(|| json!({}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_language_can_be_read() {
        for l in super::LANGUAGES {
            let v = super::of(l.0);
            assert!(v.as_object().is_some_and(|m| m.len() > 500), "{}", l.0);
        }
    }
}
