use std::sync::LazyLock;
use libretranslate::{translate, Language};
use tracing::error;
use crate::Application;

static COMMON_FOREIGN_WORDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    vec![
        // German
        "und", "der", "das", "die", "ist", "du", "ich", "nicht", "die", "es", "ein", "wir", "sie", "er", "zu",
        // Spanish
        "de", "la", "que", "el", "los", "se", "del", "las", "un", "por", "con", "una",
        // French
        "le", "les", "des", "du", "une", "est", "pour", "qui", "dans", "par",
        // Italian
        "di", "il", "che", "per", "una", "ha", "sono", "con", "su", "gli", "da", "se",
        // Dutch
        "het", "een", "dat", "ik", "te", "de", "hij", "niet", "zijn", "op", "met", "voor",
        // Portuguese
        "do", "da", "os", "um", "para", "é", "com", "não", "uma", "os",
        // Russian
        "и", "в", "не", "на", "я", "быть", "он", "с", "что", "а", "по", "это", "она", "этот", "к", "но", "они", "мы", "как", "из", "у", "который",
    ]
});

pub fn should_translate(text: &str) -> bool {
    let lower_text = text.to_lowercase();
    let words: Vec<&str> = lower_text.split_whitespace().collect();

    let mut foreign_word_count = 0;
    for word in &words {
        if COMMON_FOREIGN_WORDS.iter().any(|&w| w == word) {
            foreign_word_count += 1;
        }
    }

    // Heuristic: If we find any common foreign words, assume it needs translation.
    foreign_word_count > 0
}

pub async fn translate_text(text: &str) -> Option<String> {
    if !should_translate(text) {
        return None;
    }

    let url = Application::default().settings().string("libretranslate-url").to_string();
    if url.is_empty() {
        return None;
    }

    // Attempt to translate to the system language (or English as fallback)
    let lang = match gettextrs::setlocale(gettextrs::LocaleCategory::LcMessages, "") {
        Some(l) if l.starts_with("es") => Language::Spanish,
        Some(l) if l.starts_with("de") => Language::German,
        Some(l) if l.starts_with("fr") => Language::French,
        Some(l) if l.starts_with("it") => Language::Italian,
        Some(l) if l.starts_with("pt") => Language::Portuguese,
        Some(l) if l.starts_with("nl") => Language::Dutch,
        Some(l) if l.starts_with("ru") => Language::Russian,
        _ => Language::English,
    };

    match translate(Language::Auto, lang, text, &url, None).await {
        Ok(translated) => Some(translated),
        Err(e) => {
            error!("Translation failed: {}", e);
            None
        }
    }
}
