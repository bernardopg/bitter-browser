//! Moves the plain files of earlier versions into a profile's encrypted
//! databases.
//!
//! Before profiles existed, history and bookmarks were plain SQLite files
//! and the settings, session, zoom levels, site permissions and download
//! list were plain text files. The first start of a version with profiles
//! moves them into the default profile. Each file is copied, the copy is
//! checked, and only then is the plain file deleted, so an interrupted
//! migration loses nothing and is finished by the next start.

use crate::bookmarks::Bookmarks;
use crate::history::History;
use crate::i18n::tr;
use crate::vault::{Key, MAX_DOCUMENT_BYTES, Store, Vault};
use std::io;
use std::path::{Path, PathBuf};

/// The settings document of a profile.
pub const CONFIG: &str = "config.toml";
/// The plain text files of the old data directory, by their vault name.
pub const DOCUMENTS: [&str; 4] = [
    "session.json",
    "zoom.json",
    "downloads.json",
    "site-settings.json",
];

/// Where earlier versions kept their files.
#[derive(Clone, Debug)]
pub struct Legacy {
    /// `<data>/bitter-browser`.
    pub data_dir: PathBuf,
    /// `<config>/bitter-browser/config.toml`.
    pub config_path: PathBuf,
}

/// Where the profile keeps the same data, encrypted.
pub struct Target<'a> {
    pub history_db: &'a Path,
    pub bookmarks_db: &'a Path,
    pub vault: &'a Vault,
    pub key: &'a Key,
}

/// What a migration moved and what it had to leave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// History entries copied, when there was a history file.
    pub history: Option<usize>,
    /// Bookmarks copied, when there was a bookmarks file.
    pub bookmarks: Option<usize>,
    /// The documents moved into the vault.
    pub documents: Vec<&'static str>,
    /// Files that could not be moved. They are left where they were.
    pub problems: Vec<String>,
}

impl Report {
    pub fn moved_anything(&self) -> bool {
        self.history.is_some() || self.bookmarks.is_some() || !self.documents.is_empty()
    }
}

impl Legacy {
    fn history(&self) -> PathBuf {
        self.data_dir.join("history.sqlite")
    }

    fn bookmarks(&self) -> PathBuf {
        self.data_dir.join("bookmarks.sqlite")
    }

    /// Whether any plain file of an earlier version is still there.
    pub fn pending(&self) -> bool {
        self.history().exists()
            || self.bookmarks().exists()
            || self.config_path.exists()
            || DOCUMENTS
                .iter()
                .any(|name| self.data_dir.join(name).exists())
    }
}

/// Deletes a plain SQLite file with the journals SQLite may leave next to
/// it.
fn remove_database(path: &Path) -> io::Result<()> {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        match std::fs::remove_file(PathBuf::from(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn move_history(legacy: &Legacy, target: &Target) -> Result<Option<usize>, String> {
    let source = legacy.history();
    if !source.exists() {
        return Ok(None);
    }
    let fail = |error: &dyn std::fmt::Display| format!("{}: {error}", source.display());
    let plain = History::open(&legacy.data_dir).map_err(|error| fail(&error))?;
    let mut records = plain.export().map_err(|error| fail(&error))?;
    // Oldest first, so entries with equal times keep their order.
    records.reverse();
    let encrypted =
        History::open_at(target.history_db, Some(target.key)).map_err(|error| fail(&error))?;
    encrypted.import(&records).map_err(|error| fail(&error))?;
    let copied = encrypted.count().map_err(|error| fail(&error))?;
    if copied < records.len() as i64 {
        return Err(fail(&tr("the encrypted copy is incomplete")));
    }
    drop(plain);
    remove_database(&source).map_err(|error| fail(&error))?;
    Ok(Some(records.len()))
}

fn move_bookmarks(legacy: &Legacy, target: &Target) -> Result<Option<usize>, String> {
    let source = legacy.bookmarks();
    if !source.exists() {
        return Ok(None);
    }
    let fail = |error: &dyn std::fmt::Display| format!("{}: {error}", source.display());
    let plain = Bookmarks::open(&legacy.data_dir).map_err(|error| fail(&error))?;
    let mut records = plain.export().map_err(|error| fail(&error))?;
    records.reverse();
    let encrypted =
        Bookmarks::open_at(target.bookmarks_db, Some(target.key)).map_err(|error| fail(&error))?;
    encrypted.import(&records).map_err(|error| fail(&error))?;
    let copied = encrypted.count().map_err(|error| fail(&error))?;
    if copied < records.len() as i64 {
        return Err(fail(&tr("the encrypted copy is incomplete")));
    }
    drop(plain);
    remove_database(&source).map_err(|error| fail(&error))?;
    Ok(Some(records.len()))
}

/// Moves one plain file into the vault. Returns whether there was a file.
fn move_document(path: &Path, vault: &Vault, name: &str) -> Result<bool, String> {
    let fail = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let Some(bytes) = Store::from(path)
        .read(MAX_DOCUMENT_BYTES)
        .map_err(|error| fail(&error))?
    else {
        return Ok(false);
    };
    // A document the vault already has is newer than the plain file.
    if vault.read(name).map_err(|error| fail(&error))?.is_none() {
        vault.write(name, &bytes).map_err(|error| fail(&error))?;
        if vault.read(name).map_err(|error| fail(&error))?.as_deref() != Some(&bytes[..]) {
            return Err(fail(&tr("the encrypted copy differs")));
        }
    }
    std::fs::remove_file(path).map_err(|error| fail(&error))?;
    Ok(true)
}

/// Moves every plain file that is still there. Safe to run at every start.
pub fn migrate(legacy: &Legacy, target: &Target) -> Report {
    let mut report = Report::default();
    match move_history(legacy, target) {
        Ok(moved) => report.history = moved,
        Err(problem) => report.problems.push(problem),
    }
    match move_bookmarks(legacy, target) {
        Ok(moved) => report.bookmarks = moved,
        Err(problem) => report.problems.push(problem),
    }
    let documents = std::iter::once((CONFIG, legacy.config_path.clone())).chain(
        DOCUMENTS
            .iter()
            .map(|name| (*name, legacy.data_dir.join(name))),
    );
    for (name, path) in documents {
        match move_document(&path, target.vault, name) {
            Ok(true) => report.documents.push(name),
            Ok(false) => {}
            Err(problem) => report.problems.push(problem),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ConfigStore, Preferences, Theme};
    use crate::records::ZoomLevels;

    struct Setup {
        _dir: tempfile::TempDir,
        legacy: Legacy,
        history_db: PathBuf,
        bookmarks_db: PathBuf,
        vault: Vault,
        key: Key,
    }

    impl Setup {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let data_dir = dir.path().join("data");
            let config = dir.path().join("config");
            let profile = dir.path().join("profile");
            for path in [&data_dir, &config, &profile] {
                std::fs::create_dir(path).unwrap();
            }
            let key = Key::generate().unwrap();
            Self {
                legacy: Legacy {
                    data_dir,
                    config_path: config.join("config.toml"),
                },
                history_db: profile.join("history.db"),
                bookmarks_db: profile.join("bookmarks.db"),
                vault: Vault::open(&profile.join("vault.db"), &key).unwrap(),
                key,
                _dir: dir,
            }
        }

        fn run(&self) -> Report {
            migrate(
                &self.legacy,
                &Target {
                    history_db: &self.history_db,
                    bookmarks_db: &self.bookmarks_db,
                    vault: &self.vault,
                    key: &self.key,
                },
            )
        }
    }

    #[test]
    fn plain_files_move_into_the_encrypted_profile_and_are_deleted() {
        let setup = Setup::new();
        let data = &setup.legacy.data_dir;
        assert!(!setup.legacy.pending());
        {
            let history = History::open(data).unwrap();
            history
                .add_visit("https://a.example.test/", Some("A"))
                .unwrap();
            history
                .add_visit("https://b.example.test/", Some("B"))
                .unwrap();
            history
                .add_visit("https://a.example.test/", Some("A"))
                .unwrap();
            let bookmarks = Bookmarks::open(data).unwrap();
            bookmarks
                .add_bookmark("https://a.example.test/", Some("First"))
                .unwrap();
            bookmarks
                .add_bookmark("https://c.example.test/", Some("Second"))
                .unwrap();
            bookmarks
                .add_bookmark("https://d.example.test/", None)
                .unwrap();
        }
        let before_history = History::open(data).unwrap().export().unwrap();
        let before_bookmarks = Bookmarks::open(data).unwrap().get_all().unwrap();
        let mut config = ConfigStore::open(setup.legacy.config_path.clone()).unwrap();
        config
            .save(Preferences {
                theme: Theme::Dark,
                ..Preferences::default()
            })
            .unwrap();
        let (mut zoom, _) = ZoomLevels::open(data.join("zoom.json"));
        zoom.set("a.example.test", 1.25).unwrap();
        std::fs::write(data.join("session.json"), br#"{"version":1,"session":{"workspace":"main","workspaces":[{"tabs":[],"selected":0},{"tabs":[],"selected":0}]}}"#).unwrap();
        // A file the migration does not know stays untouched.
        std::fs::write(data.join("notes.txt"), b"mine").unwrap();
        assert!(setup.legacy.pending());

        let report = setup.run();
        assert_eq!(report.problems, Vec::<String>::new());
        assert_eq!(report.history, Some(2));
        assert_eq!(report.bookmarks, Some(3));
        assert_eq!(
            report.documents,
            ["config.toml", "session.json", "zoom.json"]
        );
        assert!(report.moved_anything());

        // The plain files are gone; the unknown one is not.
        assert!(!setup.legacy.pending());
        let left: Vec<_> = std::fs::read_dir(data)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(left, ["notes.txt"]);

        // The encrypted copies hold the same data, in the same order.
        let history = History::open_at(&setup.history_db, Some(&setup.key)).unwrap();
        assert_eq!(history.export().unwrap(), before_history);
        assert_eq!(history.search("example").unwrap().len(), 2, "search works");
        let bookmarks = Bookmarks::open_at(&setup.bookmarks_db, Some(&setup.key)).unwrap();
        assert_eq!(bookmarks.get_all().unwrap(), before_bookmarks);
        let config = ConfigStore::open(setup.vault.store(CONFIG)).unwrap();
        assert_eq!(config.current().theme, Theme::Dark);
        let (zoom, error) = ZoomLevels::open(setup.vault.store("zoom.json"));
        assert!(error.is_none());
        assert_eq!(zoom.get("a.example.test"), Some(1.25));
        assert!(crate::session::load_from(&setup.vault.store("session.json")).is_ok());
        // Neither encrypted database is readable as plain SQLite.
        for path in [&setup.history_db, &setup.bookmarks_db] {
            let bytes = std::fs::read(path).unwrap();
            assert!(!bytes.starts_with(b"SQLite format 3"));
            assert!(!bytes.windows(11).any(|window| window == b"example.tes"));
        }

        // A second run finds nothing to do.
        assert_eq!(setup.run(), Report::default());
        assert!(!Report::default().moved_anything());
    }

    #[test]
    fn an_interrupted_migration_is_finished_without_duplicates_or_loss() {
        let setup = Setup::new();
        let data = &setup.legacy.data_dir;
        {
            let history = History::open(data).unwrap();
            history
                .add_visit("https://old.example.test/", Some("Old"))
                .unwrap();
            let bookmarks = Bookmarks::open(data).unwrap();
            bookmarks
                .add_bookmark("https://old.example.test/", Some("Old title"))
                .unwrap();
        }
        // An earlier run already copied the data, and the profile was used.
        {
            let history = History::open_at(&setup.history_db, Some(&setup.key)).unwrap();
            history
                .add_visit("https://old.example.test/", Some("Old"))
                .unwrap();
            history
                .add_visit("https://new.example.test/", Some("New"))
                .unwrap();
            let bookmarks = Bookmarks::open_at(&setup.bookmarks_db, Some(&setup.key)).unwrap();
            bookmarks
                .add_bookmark("https://old.example.test/", Some("Renamed since"))
                .unwrap();
        }
        setup.vault.write("zoom.json", b"newer").unwrap();
        std::fs::write(data.join("zoom.json"), b"older").unwrap();

        let report = setup.run();
        assert_eq!(report.problems, Vec::<String>::new());
        assert!(!setup.legacy.pending());
        let history = History::open_at(&setup.history_db, Some(&setup.key)).unwrap();
        assert_eq!(history.count().unwrap(), 2);
        let bookmarks = Bookmarks::open_at(&setup.bookmarks_db, Some(&setup.key)).unwrap();
        assert_eq!(bookmarks.count().unwrap(), 1);
        assert_eq!(
            bookmarks
                .title("https://old.example.test/")
                .unwrap()
                .as_deref(),
            Some("Renamed since")
        );
        // The vault's newer document wins over the stale plain file.
        assert_eq!(
            setup.vault.read("zoom.json").unwrap().as_deref(),
            Some(&b"newer"[..])
        );
    }

    #[test]
    fn files_that_cannot_be_moved_are_reported_and_left_in_place() {
        let setup = Setup::new();
        let data = &setup.legacy.data_dir;
        std::fs::write(data.join("history.sqlite"), b"this is not a database").unwrap();
        std::os::unix::fs::symlink(data.join("elsewhere"), data.join("zoom.json")).unwrap();
        std::fs::write(data.join("downloads.json"), b"{}").unwrap();

        let report = setup.run();
        assert_eq!(report.history, None);
        assert_eq!(report.documents, ["downloads.json"]);
        assert_eq!(report.problems.len(), 2, "{:?}", report.problems);
        assert!(report.problems[0].contains("history.sqlite"));
        assert!(report.problems[1].contains("zoom.json"));
        // The damaged database is kept for recovery.
        assert_eq!(
            std::fs::read(data.join("history.sqlite")).unwrap(),
            b"this is not a database"
        );
        assert!(setup.legacy.pending());
        assert_eq!(setup.vault.read("zoom.json").unwrap(), None);

        // With the wrong key nothing is copied and nothing is deleted.
        let other = Setup::new();
        History::open(&other.legacy.data_dir)
            .unwrap()
            .add_visit("https://kept.example.test/", None)
            .unwrap();
        drop(History::open_at(&other.history_db, Some(&other.key)).unwrap());
        let wrong = Key::generate().unwrap();
        let report = migrate(
            &other.legacy,
            &Target {
                history_db: &other.history_db,
                bookmarks_db: &other.bookmarks_db,
                vault: &other.vault,
                key: &wrong,
            },
        );
        assert_eq!(report.history, None);
        assert_eq!(report.problems.len(), 1);
        assert!(other.legacy.history().exists());
    }
}
