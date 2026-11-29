//! `bitter-ui --inspect-profile WHAT`: prints one part of a profile as
//! JSON, for diagnostics and for the test harnesses.
//!
//! A profile's data is encrypted, so a script cannot read it from the
//! files. This reads it with the profile's own key, from the keyring or the
//! key file, without taking the profile's lock: it works while the browser
//! runs. A profile protected by a password cannot be inspected; its key is
//! only in the user's head.

use crate::profile_session::{KeySources, read_key_file};
use bitter_core::bookmarks::Bookmarks;
use bitter_core::history::History;
use bitter_core::paths::valid_profile_id;
use bitter_core::profiles::{Protection, Registry};
use bitter_core::vault::{Key, Vault};
use std::path::Path;

/// What can be printed, with the vault document behind each name.
const DOCUMENTS: [(&str, &str); 5] = [
    ("session", "session.json"),
    ("zoom", "zoom.json"),
    ("downloads", "downloads.json"),
    ("site-settings", "site-settings.json"),
    ("config", "config.toml"),
];

pub fn topics() -> String {
    let mut names: Vec<&str> = DOCUMENTS.iter().map(|(name, _)| *name).collect();
    names.extend(["history", "bookmarks", "profiles"]);
    names.join(", ")
}

fn key_of(
    directory: &Path,
    id: &str,
    protection: Option<Protection>,
    keys: &dyn KeySources,
) -> Result<Key, String> {
    match protection {
        Some(Protection::Password) => {
            Err("This profile is protected by a password and cannot be inspected.".to_owned())
        }
        Some(Protection::Keyring) => keys
            .keyring_lookup(id)?
            .ok_or_else(|| "The key of this profile is not in the system keyring.".to_owned()),
        Some(Protection::KeyFile) | None => read_key_file(&directory.join("key"))
            .map_err(|error| format!("The key file of this profile could not be read: {error}")),
    }
}

/// Prints `what` of the profile named `profile` (the last one used when
/// `None`) in `config_root` (`<config>/bitter-browser`).
pub fn inspect(
    config_root: &Path,
    profile: Option<&str>,
    what: &str,
    keys: &dyn KeySources,
) -> Result<String, String> {
    let registry = Registry::open(config_root).map_err(|error| error.to_string())?;
    if what == "profiles" {
        let rows: Vec<serde_json::Value> = registry
            .profiles()
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "id": entry.id,
                    "name": entry.name,
                    "protection": entry.protection,
                    "last_used": entry.id == registry.last_used().id,
                })
            })
            .collect();
        return Ok(serde_json::Value::Array(rows).to_string());
    }
    let entry = match profile {
        Some(name) => registry
            .find_by_name(name)
            .or_else(|| registry.get(name))
            .ok_or_else(|| format!("There is no profile named “{name}”."))?,
        None => registry.last_used(),
    };
    if !valid_profile_id(&entry.id) {
        return Err("The profile has an invalid id.".to_owned());
    }
    let directory = config_root.join("profiles").join(&entry.id);
    let key = key_of(&directory, &entry.id, entry.protection, keys)?;
    let read = |error: rusqlite_error::Error| format!("The profile could not be read: {error}");
    if let Some((_, document)) = DOCUMENTS.iter().find(|(name, _)| *name == what) {
        let vault = Vault::open_read_only(&directory.join("vault.db"), &key).map_err(read)?;
        let bytes = vault
            .read(document)
            .map_err(|error| format!("The profile could not be read: {error}"))?;
        return Ok(match bytes {
            Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            None => "null".to_owned(),
        });
    }
    match what {
        "history" => {
            let history = History::open_for_search_at(&directory.join("history.db"), Some(&key))
                .map_err(read)?;
            let rows: Vec<serde_json::Value> = history
                .export()
                .map_err(read)?
                .into_iter()
                .map(|record| {
                    serde_json::json!({
                        "url": record.url,
                        "title": record.title,
                        "visits": record.visits,
                        "last_visit": record.last_visit,
                    })
                })
                .collect();
            Ok(serde_json::Value::Array(rows).to_string())
        }
        "bookmarks" => {
            let bookmarks =
                Bookmarks::open_for_search_at(&directory.join("bookmarks.db"), Some(&key))
                    .map_err(read)?;
            let rows: Vec<serde_json::Value> = bookmarks
                .export()
                .map_err(read)?
                .into_iter()
                .map(|record| {
                    serde_json::json!({
                        "url": record.url,
                        "title": record.title,
                        "added": record.added,
                    })
                })
                .collect();
            Ok(serde_json::Value::Array(rows).to_string())
        }
        other => Err(format!(
            "“{other}” cannot be inspected. Choose one of: {}.",
            topics()
        )),
    }
}

/// The error type of the database layer, named once.
mod rusqlite_error {
    pub use bitter_core::vault::SqlError as Error;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_session::testing::{MemoryKeys, Roots, entry};
    use crate::profile_session::{unlock, write_key_file};

    #[test]
    fn a_profile_is_printed_with_its_own_key_and_never_with_a_password() {
        let roots = Roots::new();
        let config_root = roots.config().join("bitter-browser");
        let none = MemoryKeys::default();
        // A profile with a key file, used a little.
        let paths = roots.open("default");
        let key = Key::generate().unwrap();
        write_key_file(&paths.key_file(), &key).unwrap();
        let default = entry("default", "Default", Some(Protection::KeyFile));
        let unlocked = unlock(&paths, &default, key).unwrap();
        unlocked
            .history
            .add_visit("https://a.example.test/", Some("A"))
            .unwrap();
        unlocked
            .bookmarks
            .add_bookmark("https://b.example.test/", Some("B"))
            .unwrap();
        unlocked
            .data
            .store("session.json")
            .write_durably(br#"{"version":1}"#)
            .unwrap();
        let mut registry = Registry::open(&config_root).unwrap();
        registry
            .set_protection("default", Protection::KeyFile)
            .unwrap();

        // It can be read while the profile is open and locked.
        let print = |what: &str| inspect(&config_root, None, what, &none);
        assert_eq!(print("session").unwrap(), r#"{"version":1}"#);
        assert_eq!(print("zoom").unwrap(), "null");
        let history: serde_json::Value = serde_json::from_str(&print("history").unwrap()).unwrap();
        assert_eq!(history[0]["url"], "https://a.example.test/");
        assert_eq!(history[0]["visits"], 1);
        let bookmarks: serde_json::Value =
            serde_json::from_str(&print("bookmarks").unwrap()).unwrap();
        assert_eq!(bookmarks[0]["title"], "B");
        let profiles: serde_json::Value =
            serde_json::from_str(&print("profiles").unwrap()).unwrap();
        assert_eq!(profiles[0]["name"], "Default");
        assert_eq!(profiles[0]["protection"], "key_file");
        assert_eq!(profiles[0]["last_used"], true);
        assert!(
            print("passwords")
                .unwrap_err()
                .contains("cannot be inspected")
        );
        assert!(topics().contains("site-settings"));
        drop(unlocked);
        // One profile is open at a time: release this one for the next.
        let key_file = paths.key_file();
        drop(paths);

        // By name, with a keyring key.
        let work = registry.create("Work").unwrap();
        registry
            .set_protection(&work.id, Protection::Keyring)
            .unwrap();
        let keys = MemoryKeys::working();
        let work_key = Key::generate().unwrap();
        keys.keyring_store(&work.id, "Work", &work_key).unwrap();
        drop(unlock(&roots.open(&work.id), &work, work_key).unwrap());
        assert_eq!(
            inspect(&config_root, Some("work"), "history", &keys).unwrap(),
            "[]"
        );
        assert!(
            inspect(&config_root, Some("Work"), "history", &none)
                .unwrap_err()
                .contains("keyring")
        );
        let empty = MemoryKeys::working();
        assert_eq!(
            inspect(&config_root, Some(&work.id), "history", &empty).unwrap_err(),
            "The key of this profile is not in the system keyring."
        );
        assert_eq!(
            inspect(&config_root, Some("Nobody"), "history", &keys).unwrap_err(),
            "There is no profile named “Nobody”."
        );

        // A password profile is refused; a wrong key file is reported.
        registry
            .set_protection(&work.id, Protection::Password)
            .unwrap();
        assert_eq!(
            inspect(&config_root, Some("Work"), "session", &keys).unwrap_err(),
            "This profile is protected by a password and cannot be inspected."
        );
        std::fs::remove_file(&key_file).unwrap();
        assert!(print("session").unwrap_err().contains("key file"));
        write_key_file(&key_file, &Key::generate().unwrap()).unwrap();
        assert!(
            print("session")
                .unwrap_err()
                .starts_with("The profile could not be read")
        );
    }
}
