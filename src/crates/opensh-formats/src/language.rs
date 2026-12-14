//! Language codes in the data's order (`documentation/game/languages.md`); what a set
//! offers and the loaders are `opensh_assets::language`.
//!
//! The data numbers its languages in `data/Cfg/Localization.cfg` (entry 0 English, 1 German,
//! 2 French in every set: `[Speech]`, `[LipsSync]`, `[SingleMissions]`, ...); `Main.cfg
//! [SETTINGS] TextsLanguage` / `VoicesLanguage` are indices into that order.

/// The settings codes in the data's language order (`Localization.cfg` entry numbers).
pub const CODES: [&str; 3] = ["en", "de", "fr"];

/// English: the data's language 0 and the fallback of every per-language file.
pub const ENGLISH: &str = "en";

/// The settings code of a language name or code (`de`, `ge` (the data's file suffix),
/// `german`, `deutsch`; any case); `None` for a language the data does not number.
pub fn code(name: &str) -> Option<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "en" | "english" => Some("en"),
        "de" | "ge" | "german" | "deutsch" => Some("de"),
        "fr" | "french" | "francais" | "français" => Some("fr"),
        _ => None,
    }
}

/// The path of a language's menu string table.
pub fn menu_path(lang: &str) -> String {
    format!("data/Menu/{}_menu.txt", code(lang).unwrap_or(ENGLISH))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_paths() {
        assert_eq!(code("GE"), Some("de"));
        assert_eq!(code("Deutsch"), Some("de"));
        assert_eq!(code("it"), None);
        assert_eq!(menu_path("de"), "data/Menu/de_menu.txt");
        assert_eq!(menu_path("xx"), "data/Menu/en_menu.txt");
        assert_eq!(CODES[0], ENGLISH);
    }
}
