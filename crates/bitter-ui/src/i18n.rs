//! Application-wide language, selected before GTK initializes gettext.
use std::{collections::BTreeMap, sync::OnceLock};

pub const LANGUAGES: [&str; 2] = ["en-US", "pt-BR"];
static LANGUAGE: OnceLock<usize> = OnceLock::new();

fn path() -> std::io::Result<std::path::PathBuf> {
    bitter_core::paths::Profile::config_root()
        .map(|dir| dir.join("language"))
        .map_err(std::io::Error::other)
}

pub fn selected() -> usize {
    *LANGUAGE.get_or_init(configured)
}

pub fn configured() -> usize {
    if cfg!(test) {
        return 0;
    }
    path()
        .and_then(std::fs::read_to_string)
        .ok()
        .and_then(|language| LANGUAGES.iter().position(|id| *id == language.trim()))
        .unwrap_or(0)
}

pub fn save(index: usize) -> Result<(), gtk4::glib::Error> {
    let path = path().map_err(|_| {
        gtk4::glib::Error::new(
            gtk4::gio::IOErrorEnum::Failed,
            "Configuration directory unavailable",
        )
    })?;
    gtk4::glib::file_set_contents(path, LANGUAGES[index].as_bytes())
}

pub fn tr(source: &str) -> &str {
    if selected() == 0 {
        return source;
    }
    static PT: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    PT.get_or_init(|| {
        serde_json::from_str(include_str!("../../../locales/pt-BR.json")).unwrap_or_default()
    })
    .get(source)
    .filter(|s| !s.is_empty())
    .map_or(source, String::as_str)
}

#[test]
fn catalogs_have_the_same_keys_and_all_commands() {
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
