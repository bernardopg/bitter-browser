//! Encrypted storage for a profile.
//!
//! Every database of a profile is a SQLCipher database (AES-256 with a
//! per-page HMAC) opened with the profile's [`Key`]. History and bookmarks
//! are such databases; the [`Vault`] is a third one that holds the profile's
//! small documents: settings, session, zoom levels, site permissions and the
//! download list. A [`Store`] says where one document lives, in the vault
//! or, for tests and the files of earlier versions, in a plain file.

use crate::i18n::tr;
use rusqlite::{Connection, OptionalExtension};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// The shortest password a profile accepts.
pub const MIN_PASSWORD_CHARS: usize = 8;
/// The longest password a profile accepts, in bytes.
pub const MAX_PASSWORD_BYTES: usize = 1024;

/// The error of the database layer, for callers that report it.
pub type SqlError = rusqlite::Error;

/// What opens a profile's databases.
#[derive(Clone, PartialEq, Eq)]
pub enum Key {
    /// 256 random bits, kept in the system keyring or a key file.
    Raw([u8; 32]),
    /// A password. SQLCipher derives the key from it with PBKDF2-HMAC-SHA512
    /// and a random salt stored in each database.
    Password(String),
}

impl std::fmt::Debug for Key {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A key must never reach a log.
        formatter.write_str(match self {
            Self::Raw(_) => "Key::Raw(…)",
            Self::Password(_) => "Key::Password(…)",
        })
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        match self {
            Self::Raw(bytes) => bytes.fill(0),
            Self::Password(text) => {
                // SAFETY: zero bytes are valid UTF-8, and the string is
                // dropped right after.
                unsafe { text.as_bytes_mut() }.fill(0);
            }
        }
    }
}

impl Key {
    /// A new random key from the operating system.
    pub fn generate() -> io::Result<Self> {
        let mut bytes = [0u8; 32];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(Self::Raw(bytes))
    }

    /// Checks a password the user chose for a profile.
    pub fn password(text: &str) -> Result<Self, &'static str> {
        if text.chars().count() < MIN_PASSWORD_CHARS {
            return Err("Use at least 8 characters.");
        }
        if text.len() > MAX_PASSWORD_BYTES {
            return Err("The password is too long.");
        }
        if text.chars().any(|ch| ch == '\0') {
            return Err("The password has a character that cannot be used.");
        }
        Ok(Self::Password(text.to_owned()))
    }

    /// A password typed to open a profile; any text may have been valid
    /// when it was set.
    pub fn typed_password(text: &str) -> Self {
        Self::Password(text.to_owned())
    }

    /// The 64 hexadecimal digits of a raw key, as the keyring stores it.
    pub fn to_hex(&self) -> Option<String> {
        match self {
            Self::Raw(bytes) => Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect()),
            Self::Password(_) => None,
        }
    }

    /// Reads a raw key from its 64 hexadecimal digits.
    pub fn from_hex(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.len() != 64 || !text.is_ascii() {
            return None;
        }
        let mut bytes = [0u8; 32];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok()?;
        }
        Some(Self::Raw(bytes))
    }

    /// The value SQLCipher takes for `PRAGMA key` and `PRAGMA rekey`.
    fn pragma_value(&self) -> String {
        match self {
            Self::Raw(_) => format!("x'{}'", self.to_hex().unwrap_or_default()),
            Self::Password(text) => text.clone(),
        }
    }

    /// Gives a connection its key. Must be the first statement on it.
    pub(crate) fn apply(&self, conn: &Connection) -> rusqlite::Result<()> {
        // A wrong password is an answer the caller handles, not something
        // for SQLCipher to print on the terminal. The setting touches no
        // page, so the key is still the first thing the database sees.
        let _ = conn.execute_batch("PRAGMA cipher_log_level = NONE;");
        let mut value = self.pragma_value();
        let result = conn.pragma_update(None, "key", &value);
        // SAFETY: zero bytes are valid UTF-8; the string is dropped next.
        unsafe { value.as_bytes_mut() }.fill(0);
        result
    }

    /// Re-encrypts an open database with this key.
    pub(crate) fn rekey(&self, conn: &Connection) -> rusqlite::Result<()> {
        let mut value = self.pragma_value();
        let result = conn.pragma_update(None, "rekey", &value);
        // SAFETY: as in `apply`.
        unsafe { value.as_bytes_mut() }.fill(0);
        result
    }
}

/// Whether an error from opening a database means the key did not fit.
/// SQLCipher reports a wrong key the way SQLite reports a file that is not
/// a database.
pub fn is_wrong_key(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.code == rusqlite::ErrorCode::NotADatabase
    )
}

/// Re-encrypts the database at `path` from `old` to `new`.
pub fn rekey_database(path: &Path, old: &Key, new: &Key) -> rusqlite::Result<()> {
    let conn = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    old.apply(&conn)?;
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    new.rekey(&conn)
}

const DOCUMENTS: &str = "
    CREATE TABLE IF NOT EXISTS documents (
        name TEXT PRIMARY KEY,
        body BLOB NOT NULL,
        updated INTEGER NOT NULL
    ) WITHOUT ROWID;
";

/// The largest document the vault holds.
pub const MAX_DOCUMENT_BYTES: usize = 8 * 1024 * 1024;

/// A profile's encrypted document database. Clones share one connection,
/// so a clone can be given to another thread.
#[derive(Clone)]
pub struct Vault {
    conn: Arc<Mutex<Connection>>,
    path: PathBuf,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Vault({})", self.path.display())
    }
}

fn storage_error(error: rusqlite::Error) -> io::Error {
    io::Error::other(error)
}

impl Vault {
    pub fn open(path: &Path, key: &Key) -> Result<Self, crate::DatabaseError> {
        let conn = crate::storage::open(
            path,
            Some(key),
            DOCUMENTS,
            &["SELECT name, body, updated FROM documents LIMIT 0"],
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: path.to_owned(),
        })
    }

    /// Opens an existing vault for reading only, for diagnostics. Nothing
    /// is created or migrated.
    pub fn open_read_only(path: &Path, key: &Key) -> rusqlite::Result<Self> {
        let conn = crate::storage::open_read_only(path, Some(key))?;
        // The browser may be saving the session right now. A diagnostic
        // read waits for that write instead of failing as "busy".
        conn.busy_timeout(std::time::Duration::from_secs(3))?;
        conn.query_row("SELECT count(*) FROM documents", [], |_| Ok(()))?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: path.to_owned(),
        })
    }

    /// Makes the vault behave as if the disk were full, or lifts that and
    /// checks the database. For tests of failure handling.
    #[cfg(feature = "test-support")]
    pub fn simulate_full_disk(&self, full: bool) -> io::Result<()> {
        self.with(|conn| crate::storage::simulate_full_disk(conn, full))
    }

    fn with<T>(&self, run: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> io::Result<T> {
        let conn = self.conn.lock().unwrap_or_else(PoisonError::into_inner);
        run(&conn).map_err(storage_error)
    }

    pub fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.with(|conn| {
            conn.query_row(
                "SELECT body FROM documents WHERE name = ?1",
                [name],
                |row| row.get(0),
            )
            .optional()
        })
    }

    pub fn write(&self, name: &str, body: &[u8]) -> io::Result<()> {
        if body.len() > MAX_DOCUMENT_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                tr("document is too large"),
            ));
        }
        self.with(|conn| {
            conn.execute(
                "INSERT INTO documents (name, body, updated) VALUES (?1, ?2, ?3)
                 ON CONFLICT(name) DO UPDATE SET body = excluded.body, updated = excluded.updated",
                rusqlite::params![name, body, crate::storage::unix_seconds()],
            )
            .map(|_| ())
        })
    }

    pub fn remove(&self, name: &str) -> io::Result<bool> {
        self.with(|conn| conn.execute("DELETE FROM documents WHERE name = ?1", [name]))
            .map(|removed| removed > 0)
    }

    /// The names of the stored documents, in order.
    pub fn names(&self) -> io::Result<Vec<String>> {
        self.with(|conn| {
            conn.prepare("SELECT name FROM documents ORDER BY name")?
                .query_map([], |row| row.get(0))?
                .collect()
        })
    }

    /// Re-encrypts the vault with another key.
    pub fn rekey(&self, key: &Key) -> io::Result<()> {
        self.with(|conn| key.rekey(conn))
    }

    /// The store of one named document.
    pub fn store(&self, name: &str) -> Store {
        Store::Vault(self.clone(), name.to_owned())
    }
}

/// Whether a write is known to survive a crash.
#[derive(Debug)]
pub enum Durability {
    Durable,
    /// The new content is in place, but the filesystem did not confirm it.
    DirectorySyncFailed(io::Error),
}

/// Where one document is kept.
#[derive(Clone, Debug)]
pub enum Store {
    /// A plain file, written atomically and never read through a symlink.
    File(PathBuf),
    /// A named document in a profile's vault.
    Vault(Vault, String),
}

impl Default for Store {
    fn default() -> Self {
        Self::File(PathBuf::new())
    }
}

impl From<PathBuf> for Store {
    fn from(path: PathBuf) -> Self {
        Self::File(path)
    }
}

impl From<&Path> for Store {
    fn from(path: &Path) -> Self {
        Self::File(path.to_owned())
    }
}

impl Store {
    /// A name for error messages: the file path, or the document's name.
    pub fn describe(&self) -> String {
        match self {
            Self::File(path) => path.display().to_string(),
            Self::Vault(vault, name) => format!("{name} in {}", vault.path.display()),
        }
    }

    /// Reads the document, or `None` when it does not exist. A document
    /// larger than `limit` bytes is an error.
    pub fn read(&self, limit: usize) -> io::Result<Option<Vec<u8>>> {
        let too_large = || io::Error::new(io::ErrorKind::InvalidData, tr("file is too large"));
        match self {
            Self::File(path) => {
                let file = match OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(path)
                {
                    Ok(file) => file,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                    Err(error) => return Err(error),
                };
                if !file.metadata()?.is_file() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        tr("expected a regular file"),
                    ));
                }
                let mut bytes = Vec::new();
                file.take((limit + 1) as u64).read_to_end(&mut bytes)?;
                if bytes.len() > limit {
                    return Err(too_large());
                }
                Ok(Some(bytes))
            }
            Self::Vault(vault, name) => match vault.read(name)? {
                Some(bytes) if bytes.len() > limit => Err(too_large()),
                other => Ok(other),
            },
        }
    }

    /// Replaces the document. A file is staged next to its name and renamed
    /// into place; a vault document is one database transaction.
    pub fn write(&self, bytes: &[u8]) -> io::Result<Durability> {
        match self {
            Self::File(path) => {
                let parent = path
                    .parent()
                    .ok_or_else(|| io::Error::other(tr("missing parent directory")))?;
                let directory = File::open(parent)?;
                crate::config::stage(parent, ".store-", bytes)?
                    .persist(path)
                    .map_err(|error| error.error)?;
                Ok(match directory.sync_all() {
                    Ok(()) => Durability::Durable,
                    Err(error) => Durability::DirectorySyncFailed(error),
                })
            }
            Self::Vault(vault, name) => vault.write(name, bytes).map(|()| Durability::Durable),
        }
    }

    /// Like [`Store::write`], with an unconfirmed write counted as a failure.
    pub fn write_durably(&self, bytes: &[u8]) -> io::Result<()> {
        match self.write(bytes)? {
            Durability::Durable => Ok(()),
            Durability::DirectorySyncFailed(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_as_hex_and_never_print_their_value() {
        let key = Key::generate().unwrap();
        let other = Key::generate().unwrap();
        assert_ne!(key, other);
        let hex = key.to_hex().unwrap();
        assert_eq!(hex.len(), 64);
        assert_eq!(Key::from_hex(&hex), Some(key.clone()));
        assert_eq!(Key::from_hex(&format!("  {hex}\n")), Some(key.clone()));
        assert_eq!(format!("{key:?}"), "Key::Raw(…)");
        assert!(!format!("{key:?}").contains(&hex[..8]));
        for invalid in [
            "",
            "abc",
            &hex[1..],
            &format!("{}zz", &hex[2..]),
            &"é".repeat(32),
        ] {
            assert_eq!(Key::from_hex(invalid), None, "{invalid:?}");
        }

        let password = Key::password("correct horse").unwrap();
        assert_eq!(format!("{password:?}"), "Key::Password(…)");
        assert_eq!(password.to_hex(), None);
        assert_eq!(
            Key::password("short").unwrap_err(),
            "Use at least 8 characters."
        );
        // Length is counted in characters, not bytes.
        assert!(Key::password("ççççççç").is_err());
        assert!(Key::password("çççççççç").is_ok());
        assert_eq!(
            Key::password(&"a".repeat(MAX_PASSWORD_BYTES + 1)).unwrap_err(),
            "The password is too long."
        );
        assert!(Key::password("nul\0inside").is_err());
        assert_eq!(Key::typed_password("x"), Key::Password("x".into()));
    }

    #[test]
    fn a_vault_is_unreadable_without_its_key_and_holds_no_plain_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let key = Key::generate().unwrap();
        let vault = Vault::open(&path, &key).unwrap();
        assert_eq!(vault.read("session").unwrap(), None);
        let secret = b"https://secret.example.test/visited-page";
        vault.write("session", secret).unwrap();
        vault.write("zoom", b"first").unwrap();
        vault.write("zoom", b"second").unwrap();
        assert_eq!(vault.read("session").unwrap().as_deref(), Some(&secret[..]));
        assert_eq!(vault.read("zoom").unwrap().as_deref(), Some(&b"second"[..]));
        assert_eq!(vault.names().unwrap(), ["session", "zoom"]);
        assert!(vault.remove("zoom").unwrap());
        assert!(!vault.remove("zoom").unwrap());
        assert!(format!("{vault:?}").ends_with("vault.db)"));
        // A clone shares the connection, also from another thread.
        let clone = vault.clone();
        std::thread::spawn(move || clone.write("thread", b"ok").unwrap())
            .join()
            .unwrap();
        assert_eq!(vault.read("thread").unwrap().as_deref(), Some(&b"ok"[..]));
        drop(vault);

        // Nothing readable is on disk: no SQLite header, no document text.
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.starts_with(b"SQLite format 3"));
        let contains = |needle: &[u8]| bytes.windows(needle.len()).any(|window| window == needle);
        assert!(!contains(b"secret.example.test"));
        assert!(!contains(b"documents"));

        // Another key, a password or no key at all do not open it.
        let wrong = Vault::open(&path, &Key::generate().unwrap()).unwrap_err();
        assert!(wrong.is_wrong_key(), "{wrong}");
        assert!(
            Vault::open(&path, &Key::typed_password("guess"))
                .unwrap_err()
                .is_wrong_key()
        );
        let plain = Connection::open(&path).unwrap();
        assert!(
            plain
                .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
                .is_err()
        );
        drop(plain);
        // A read-only view reads and cannot write; it needs the key too.
        let view = Vault::open_read_only(&path, &key).unwrap();
        assert_eq!(view.read("session").unwrap().as_deref(), Some(&secret[..]));
        assert!(view.write("session", b"changed").is_err());
        assert!(is_wrong_key(
            &Vault::open_read_only(&path, &Key::generate().unwrap()).unwrap_err()
        ));
        assert!(Vault::open_read_only(&dir.path().join("missing.db"), &key).is_err());
        drop(view);
        // The right key still opens it, with its content intact.
        let vault = Vault::open(&path, &key).unwrap();
        assert_eq!(vault.read("session").unwrap().as_deref(), Some(&secret[..]));
        assert!(
            vault
                .write("large", &vec![0u8; MAX_DOCUMENT_BYTES + 1])
                .is_err()
        );
    }

    #[test]
    fn a_vault_can_move_between_a_random_key_and_a_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let random = Key::generate().unwrap();
        let password = Key::password("a long password").unwrap();
        let vault = Vault::open(&path, &random).unwrap();
        vault.write("note", b"kept").unwrap();
        vault.rekey(&password).unwrap();
        vault.write("after", b"rekey").unwrap();
        drop(vault);
        assert!(Vault::open(&path, &random).unwrap_err().is_wrong_key());
        let vault = Vault::open(&path, &password).unwrap();
        assert_eq!(vault.read("note").unwrap().as_deref(), Some(&b"kept"[..]));
        assert_eq!(vault.read("after").unwrap().as_deref(), Some(&b"rekey"[..]));
        drop(vault);

        // History and bookmarks change their key the same way.
        let history_path = dir.path().join("history.db");
        let history = crate::history::History::open_at(&history_path, Some(&random)).unwrap();
        history
            .add_visit("https://kept.example.test/", None)
            .unwrap();
        history.rekey(&password).unwrap();
        drop(history);
        assert!(crate::history::History::open_at(&history_path, Some(&random)).is_err());
        let history = crate::history::History::open_at(&history_path, Some(&password)).unwrap();
        assert_eq!(history.count().unwrap(), 1);
        let bookmarks_path = dir.path().join("bookmarks.db");
        let bookmarks =
            crate::bookmarks::Bookmarks::open_at(&bookmarks_path, Some(&random)).unwrap();
        bookmarks
            .add_bookmark("https://kept.example.test/", None)
            .unwrap();
        bookmarks.rekey(&password).unwrap();
        drop(bookmarks);
        let bookmarks =
            crate::bookmarks::Bookmarks::open_at(&bookmarks_path, Some(&password)).unwrap();
        assert_eq!(bookmarks.count().unwrap(), 1);
        // A search connection needs the key as well.
        assert_eq!(
            crate::bookmarks::Bookmarks::open_for_search_at(&bookmarks_path, Some(&password))
                .unwrap()
                .search("kept")
                .unwrap()
                .len(),
            1
        );
        assert!(
            crate::bookmarks::Bookmarks::open_for_search_at(&bookmarks_path, Some(&random))
                .unwrap()
                .search("kept")
                .is_err()
        );

        // A closed database is re-encrypted in place, and only with its key.
        assert!(rekey_database(&path, &random, &random).is_err());
        rekey_database(&path, &password, &random).unwrap();
        let vault = Vault::open(&path, &random).unwrap();
        assert_eq!(vault.read("note").unwrap().as_deref(), Some(&b"kept"[..]));
        assert!(is_wrong_key(
            &rekey_database(&path, &password, &random).unwrap_err()
        ));
    }

    #[test]
    fn stores_read_and_write_files_and_vault_documents_alike() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(&dir.path().join("vault.db"), &Key::generate().unwrap()).unwrap();
        let file: Store = dir.path().join("plain.json").into();
        let document = vault.store("plain.json");
        for store in [&file, &document] {
            assert_eq!(store.read(64).unwrap(), None, "{}", store.describe());
            assert!(matches!(
                store.write(b"hello").unwrap(),
                Durability::Durable
            ));
            store.write_durably(b"hello world").unwrap();
            assert_eq!(
                store.read(64).unwrap().as_deref(),
                Some(&b"hello world"[..])
            );
            let error = store.read(4).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
        assert!(file.describe().ends_with("plain.json"));
        assert!(document.describe().starts_with("plain.json in "));
        assert_eq!(
            std::fs::read(dir.path().join("plain.json")).unwrap(),
            b"hello world"
        );
        // A file store never follows a symlink and needs its directory.
        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(dir.path().join("plain.json"), &link).unwrap();
        assert!(Store::from(link.as_path()).read(64).is_err());
        assert!(Store::from(dir.path()).read(64).is_err());
        assert!(
            Store::from(dir.path().join("missing").join("x.json"))
                .write(b"x")
                .is_err()
        );
        assert!(Store::default().write(b"x").is_err());
    }
}
