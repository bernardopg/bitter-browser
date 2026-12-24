//! Application-wide language, selected before GTK initializes gettext.
pub use bitter_core::i18n::{LANGUAGES, selected, start, tr};

/// The language that the next start uses. Tests do not read the user's.
pub fn configured() -> usize {
    if cfg!(test) {
        return 0;
    }
    bitter_core::i18n::configured()
}

pub fn save(index: usize) -> Result<(), gtk4::glib::Error> {
    let path = bitter_core::i18n::path().map_err(|_| {
        gtk4::glib::Error::new(
            gtk4::gio::IOErrorEnum::Failed,
            tr("Configuration directory unavailable"),
        )
    })?;
    gtk4::glib::file_set_contents(path, LANGUAGES[index].as_bytes())
}

#[test]
fn catalogs_have_the_same_keys_and_all_commands() {
    use std::collections::BTreeMap;
    let source: BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../../locales/en-US.json")).unwrap();
    let pt: BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../../locales/pt-BR.json")).unwrap();
    assert!(source.keys().eq(pt.keys()));
    for (key, text) in &source {
        assert_eq!(key, text);
        // Translators may reorder fields, but must preserve their names.
        fn fields(text: &str) -> Vec<&str> {
            let mut result: Vec<_> = text
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}').map(|(field, _)| field))
                .collect();
            result.sort_unstable();
            result
        }
        assert_eq!(fields(key), fields(&pt[key]), "{key}");
    }
    assert!(pt.values().all(|value| !value.trim().is_empty()));
    for cmd in crate::commands::COMMANDS {
        assert!(source.contains_key(cmd.title), "{}", cmd.title);
    }
}
