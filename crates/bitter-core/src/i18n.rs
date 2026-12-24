//! The language of the text a person reads, and the catalog lookup
//! (`docs/adr/0003-interface-language.md`). A program that never calls
//! [`start`] speaks English, and so does every test.

use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const LANGUAGES: [&str; 2] = ["en-US", "pt-BR"];
static LANGUAGE: OnceLock<usize> = OnceLock::new();

/// The file with the chosen language: one for all profiles.
pub fn path() -> std::io::Result<std::path::PathBuf> {
    crate::paths::Profile::config_root()
        .map(|dir| dir.join("language"))
        .map_err(std::io::Error::other)
}

/// The language that the next start uses.
pub fn configured() -> usize {
    path()
        .and_then(std::fs::read_to_string)
        .map_or(0, |language| position(&language))
}

fn position(language: &str) -> usize {
    LANGUAGES
        .iter()
        .position(|id| *id == language.trim())
        .unwrap_or(0)
}

/// Takes the configured language for the rest of the process. Call it once,
/// before any text is made.
pub fn start() {
    let _ = LANGUAGE.set(configured());
}

pub fn selected() -> usize {
    LANGUAGE.get().copied().unwrap_or(0)
}

/// The text for the selected language, or `source` when there is none.
pub fn tr(source: &str) -> &str {
    #[cfg(feature = "test-support")]
    if let Some(marked) = marks::of(source) {
        return marked;
    }
    if selected() == 0 {
        return source;
    }
    portuguese(source).unwrap_or(source)
}

fn portuguese(source: &str) -> Option<&'static str> {
    static CATALOG: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../../locales/pt-BR.json")).unwrap_or_default()
        })
        .get(source)
        .map(String::as_str)
        .filter(|text| !text.is_empty())
}

/// A language for tests: every text of the catalog comes back between marks,
/// so text without them did not go through the catalog.
#[cfg(feature = "test-support")]
pub mod marks {
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    pub const OPEN: char = '⟦';
    pub const CLOSE: char = '⟧';
    static ON: AtomicBool = AtomicBool::new(false);
    static MARKED: Mutex<BTreeMap<String, &'static str>> = Mutex::new(BTreeMap::new());

    /// Marks every text from now on, for the rest of the process.
    pub fn start() {
        ON.store(true, Ordering::Relaxed);
    }

    pub(super) fn of(source: &str) -> Option<&'static str> {
        if !ON.load(Ordering::Relaxed) {
            return None;
        }
        // Text that was looked up already stays as it is.
        if source.contains(OPEN) {
            return None;
        }
        let mut marked = MARKED.lock().unwrap();
        if let Some(text) = marked.get(source) {
            return Some(text);
        }
        let text: &'static str = Box::leak(format!("{OPEN}{source}{CLOSE}").into_boxed_str());
        marked.insert(source.to_owned(), text);
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_read_by_its_id_and_anything_else_is_english() {
        assert_eq!(position("pt-BR\n"), 1);
        assert_eq!(position("en-US"), 0);
        assert_eq!(position("tlh"), 0);
        assert_eq!(position(""), 0);
    }

    #[test]
    fn a_text_without_a_translation_stays_in_english() {
        assert_eq!(portuguese("Cancel"), Some("Cancelar"));
        assert_eq!(portuguese("not in the catalog"), None);
        // No test starts another language.
        assert_eq!(tr("Cancel"), "Cancel");
    }
}
