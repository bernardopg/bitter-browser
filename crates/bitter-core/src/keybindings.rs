//! Keyboard shortcuts the person changed, by command. A command that is not
//! listed keeps its default shortcuts; one listed with no shortcut has none.
//!
//! The shortcuts are GTK accelerator strings such as `<Control><Shift>t`.
//! This crate stores them; the browser checks that GTK can read them.

use crate::records::{invalid, load, save};
use crate::vault::Store;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;

const VERSION: u32 = 1;
/// The most commands with changed shortcuts.
pub const MAX_COMMANDS: usize = 200;
/// The most shortcuts of one command.
pub const MAX_SHORTCUTS: usize = 4;
const MAX_ID_CHARS: usize = 64;
const MAX_SHORTCUT_CHARS: usize = 64;

#[derive(Default, Deserialize, Serialize)]
struct Data {
    commands: BTreeMap<String, Vec<String>>,
}

/// The changed shortcuts of a profile.
#[derive(Debug, Default)]
pub struct KeyBindings {
    store: Store,
    commands: BTreeMap<String, Vec<String>>,
}

impl KeyBindings {
    /// Opens the document; an unreadable one is reported, and the defaults
    /// stay in use until the next change replaces it.
    pub fn open(store: impl Into<Store>) -> (Self, Option<io::Error>) {
        let store = store.into();
        let (commands, error) = match load::<Data>(&store, VERSION) {
            Ok(data) => (data.commands, None),
            Err(error) => (BTreeMap::new(), Some(error)),
        };
        let commands = commands
            .into_iter()
            .filter(|(id, shortcuts)| valid_id(id) && valid_shortcuts(shortcuts))
            .take(MAX_COMMANDS)
            .collect();
        (Self { store, commands }, error)
    }

    /// The shortcuts of a command the person changed, or `None` for the
    /// default ones.
    pub fn get(&self, id: &str) -> Option<&[String]> {
        self.commands.get(id).map(Vec::as_slice)
    }

    /// Every command whose shortcuts were changed.
    pub fn changed(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.commands
            .iter()
            .map(|(id, shortcuts)| (id.as_str(), shortcuts.as_slice()))
    }

    /// Gives a command these shortcuts; none removes its shortcuts.
    pub fn set(&mut self, id: &str, shortcuts: Vec<String>) -> io::Result<()> {
        if !valid_id(id) || !valid_shortcuts(&shortcuts) {
            return Err(invalid("invalid shortcut"));
        }
        if !self.commands.contains_key(id) && self.commands.len() >= MAX_COMMANDS {
            return Err(invalid("too many changed shortcuts"));
        }
        let previous = self.commands.insert(id.to_owned(), shortcuts);
        self.write().inspect_err(|_| {
            match previous {
                Some(previous) => self.commands.insert(id.to_owned(), previous),
                None => self.commands.remove(id),
            };
        })
    }

    /// Gives a command its default shortcuts again.
    pub fn reset(&mut self, id: &str) -> io::Result<()> {
        let Some(previous) = self.commands.remove(id) else {
            return Ok(());
        };
        self.write().inspect_err(|_| {
            self.commands.insert(id.to_owned(), previous);
        })
    }

    /// Gives every command its default shortcuts again.
    pub fn reset_all(&mut self) -> io::Result<()> {
        if self.commands.is_empty() {
            return Ok(());
        }
        let previous = std::mem::take(&mut self.commands);
        self.write()
            .inspect_err(|_| self.commands = previous.clone())
    }

    fn write(&self) -> io::Result<()> {
        save(
            &self.store,
            VERSION,
            &Data {
                commands: self.commands.clone(),
            },
        )
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= MAX_ID_CHARS
        && id.chars().all(|ch| ch.is_ascii_lowercase() || ch == '_')
}

fn valid_shortcuts(shortcuts: &[String]) -> bool {
    shortcuts.len() <= MAX_SHORTCUTS
        && shortcuts.iter().all(|shortcut| {
            !shortcut.is_empty()
                && shortcut.chars().count() <= MAX_SHORTCUT_CHARS
                && shortcut.chars().all(|ch| ch.is_ascii_graphic())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(dir: &tempfile::TempDir) -> Store {
        Store::File(dir.path().join("shortcuts.json"))
    }

    #[test]
    fn changes_are_kept_reset_and_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let (mut bindings, error) = KeyBindings::open(store(&dir));
        assert!(error.is_none());
        assert_eq!(bindings.get("new_tab"), None);
        bindings
            .set("new_tab", vec!["<Control><Alt>t".into()])
            .unwrap();
        bindings.set("print", Vec::new()).unwrap();
        let (bindings, _) = KeyBindings::open(store(&dir));
        assert_eq!(
            bindings.get("new_tab"),
            Some(&["<Control><Alt>t".to_owned()][..])
        );
        assert_eq!(bindings.get("print"), Some(&[][..]));
        assert_eq!(bindings.changed().count(), 2);

        let (mut bindings, _) = KeyBindings::open(store(&dir));
        bindings.reset("print").unwrap();
        bindings.reset("missing").unwrap();
        assert_eq!(bindings.get("print"), None);
        bindings.reset_all().unwrap();
        let (bindings, _) = KeyBindings::open(store(&dir));
        assert_eq!(bindings.changed().count(), 0);
    }

    #[test]
    fn malformed_entries_are_refused_and_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let (mut bindings, _) = KeyBindings::open(store(&dir));
        for (id, shortcuts) in [
            ("", vec!["F1".to_owned()]),
            ("New Tab", vec!["F1".to_owned()]),
            ("new_tab", vec![String::new()]),
            ("new_tab", vec!["<Control> t".to_owned()]),
            ("new_tab", vec!["F1".to_owned(); MAX_SHORTCUTS + 1]),
        ] {
            assert!(bindings.set(id, shortcuts).is_err(), "{id}");
        }
        std::fs::write(
            dir.path().join("shortcuts.json"),
            br#"{"version":1,"commands":{"ok":["F2"],"Bad Id":["F3"],"bad_keys":["a b"]}}"#,
        )
        .unwrap();
        let (bindings, error) = KeyBindings::open(store(&dir));
        assert!(error.is_none());
        assert_eq!(
            bindings.changed().map(|(id, _)| id).collect::<Vec<_>>(),
            ["ok"]
        );
        // Another version is reported, and the defaults stay in use.
        std::fs::write(
            dir.path().join("shortcuts.json"),
            br#"{"version":9,"commands":{}}"#,
        )
        .unwrap();
        let (bindings, error) = KeyBindings::open(store(&dir));
        assert!(error.is_some());
        assert_eq!(bindings.changed().count(), 0);
    }
}
