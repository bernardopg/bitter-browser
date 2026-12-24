//! Opening a profile: finding its key, unlocking its encrypted databases
//! and moving the data of earlier versions into them.

use crate::preferences::PreferenceState;
use bitter_core::bookmarks::Bookmarks;
use bitter_core::config::ConfigStore;
use bitter_core::history::History;
use bitter_core::migrate::{self, Legacy, Report};
use bitter_core::paths::{DEFAULT_PROFILE, Profile};
use bitter_core::profiles::{ProfileEntry, Protection};
use bitter_core::vault::{Key, Store, Vault, rekey_database};
use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Keeps new profiles' keys out of the system keyring: `file` puts them in
/// a key file, `password` asks for a password. For test harnesses, which
/// must never reach a developer's real keyring, and for people who do not
/// want the keyring used.
pub const KEY_STORAGE_ENV: &str = "BITTER_BROWSER_KEY_STORAGE";

/// Where the key of a new profile goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStorage {
    /// The system keyring when there is one, otherwise the user chooses.
    Keyring,
    /// A key file next to the databases.
    File,
    /// A password, or a key file, chosen by the user.
    Ask,
}

impl KeyStorage {
    pub fn from_environment() -> Self {
        match std::env::var(KEY_STORAGE_ENV).as_deref() {
            Ok("file") => Self::File,
            Ok("password") => Self::Ask,
            _ => Self::Keyring,
        }
    }
}

/// Where keys can come from besides a password.
pub trait KeySources {
    fn keyring_available(&self) -> bool;
    fn keyring_lookup(&self, profile: &str) -> Result<Option<Key>, String>;
    fn keyring_store(&self, profile: &str, name: &str, key: &Key) -> Result<(), String>;
    fn keyring_delete(&self, profile: &str) -> Result<(), String>;
}

/// The file, next to the list of profiles, that names this configuration
/// directory in the keyring.
pub const KEYRING_ID_FILE: &str = "keyring-id";

/// Reads the identifier under which the keys of `config_root` are stored in
/// the keyring. With `create`, a missing identifier is made first.
///
/// One keyring serves every configuration directory of a user, and each has
/// a profile called `default`: without the identifier, a second copy of the
/// browser would replace the key of the first, whose data would be lost.
pub fn keyring_id(config_root: &Path, create: bool) -> io::Result<Option<String>> {
    let path = config_root.join(KEYRING_ID_FILE);
    let read = || -> io::Result<Option<String>> {
        let mut text = String::new();
        match std::fs::File::open(&path) {
            Ok(file) => file.take(128).read_to_string(&mut text)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let id = text.trim();
        if id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            Ok(Some(id.to_owned()))
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                crate::i18n::tr("{path} holds no identifier")
                    .replace("{path}", &path.to_string_lossy()),
            ))
        }
    };
    if let Some(id) = read()? {
        return Ok(Some(id));
    }
    if !create {
        return Ok(None);
    }
    let id: String = Key::generate()?
        .to_hex()
        .map(|hex| hex[..32].to_owned())
        .ok_or_else(|| io::Error::other("no random identifier"))?;
    std::fs::create_dir_all(config_root)?;
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut file| {
            file.write_all(id.as_bytes())?;
            file.sync_all()
        });
    match written {
        Ok(()) => Ok(Some(id)),
        // Another start of the browser wrote it first: use that one.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => read(),
        Err(error) => Err(error),
    }
}

/// The system keyring, looked up when it is first needed.
pub struct SystemKeys {
    /// `<config>/bitter-browser`, which holds the keyring identifier.
    config_root: PathBuf,
}

impl SystemKeys {
    pub fn new(config_root: &Path) -> Self {
        Self {
            config_root: config_root.to_owned(),
        }
    }

    fn keyring(&self, create: bool) -> Result<Option<crate::keyring::Keyring>, String> {
        let id = keyring_id(&self.config_root, create).map_err(|error| {
            crate::i18n::tr("the keyring identifier of this configuration directory could not be read ({error})").replace("{error}", &error.to_string())
        })?;
        id.map(|id| crate::keyring::Keyring::session(&id).map_err(|error| error.to_string()))
            .transpose()
    }
}

impl KeySources for SystemKeys {
    fn keyring_available(&self) -> bool {
        KeyStorage::from_environment() == KeyStorage::Keyring
            && matches!(self.keyring(true), Ok(Some(keyring)) if keyring.available())
    }

    fn keyring_lookup(&self, profile: &str) -> Result<Option<Key>, String> {
        // Without an identifier this directory never stored a key.
        match self.keyring(false)? {
            Some(keyring) => keyring.lookup(profile).map_err(|error| error.to_string()),
            None => Ok(None),
        }
    }

    fn keyring_store(&self, profile: &str, name: &str, key: &Key) -> Result<(), String> {
        self.keyring(true)?
            .ok_or_else(|| crate::i18n::tr("no keyring identifier").to_owned())?
            .store(profile, name, key)
            .map_err(|error| error.to_string())
    }

    fn keyring_delete(&self, profile: &str) -> Result<(), String> {
        match self.keyring(false)? {
            Some(keyring) => keyring.delete(profile).map_err(|error| error.to_string()),
            None => Ok(()),
        }
    }
}

/// What has to happen before a profile's databases can be opened.
#[derive(Debug, PartialEq, Eq)]
pub enum KeyPlan {
    /// The key is at hand.
    Ready(Key, Protection),
    /// The profile has a password: ask for it.
    AskPassword,
    /// A new profile on a system without a keyring: the user chooses a
    /// password or accepts a key file.
    ChooseProtection,
    /// The key cannot be found. The profile cannot be opened.
    Failed(String),
}

/// Reads a key file: 64 hexadecimal digits, private to the user.
pub fn read_key_file(path: &Path) -> io::Result<Key> {
    // The profile directory is private, so nothing else can swap the file.
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            crate::i18n::tr("the key file is not a regular file"),
        ));
    }
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(256)
        .read_to_string(&mut text)?;
    Key::from_hex(&text).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            crate::i18n::tr("the key file holds no key"),
        )
    })
}

/// Writes a key file readable only by the user. An existing file is kept:
/// replacing it would lose the profile it opens.
pub fn write_key_file(path: &Path, key: &Key) -> io::Result<()> {
    let hex = key.to_hex().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            crate::i18n::tr("not a random key"),
        )
    })?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(hex.as_bytes())?;
    file.sync_all()
}

pub fn plan_key_with(
    entry: &ProfileEntry,
    paths: &Profile,
    sources: &dyn KeySources,
    storage: KeyStorage,
) -> KeyPlan {
    let key_file = paths.key_file();
    let from_file = || {
        match read_key_file(&key_file) {
        Ok(key) => KeyPlan::Ready(key, Protection::KeyFile),
        Err(error) => KeyPlan::Failed(crate::i18n::tr("The key file of this profile could not be read ({error}). Without it the profile's data cannot be opened: {file}").replace("{error}",&error.to_string()).replace("{file}", &key_file.display().to_string())),
    }
    };
    match entry.protection {
        Some(Protection::Password) => KeyPlan::AskPassword,
        Some(Protection::KeyFile) => from_file(),
        Some(Protection::Keyring) => match sources.keyring_lookup(&entry.id) {
            Ok(Some(key)) => KeyPlan::Ready(key, Protection::Keyring),
            Ok(None) => KeyPlan::Failed(
                crate::i18n::tr("The key of this profile is no longer in the system keyring. Without it the profile's data cannot be opened. Restore the keyring from a backup, or remove the profile.")
                    .to_owned(),
            ),
            Err(error) => KeyPlan::Failed(crate::i18n::tr("The key of this profile is in the system keyring, but {error}. Unlock the keyring and start Bitter Browser again.").replace("{error}",&error.to_string())),
        },
        // Opened for the first time, or the list of profiles was lost.
        None if paths.vault_db().exists() => {
            if key_file.exists() {
                return from_file();
            }
            match sources.keyring_lookup(&entry.id) {
                Ok(Some(key)) => KeyPlan::Ready(key, Protection::Keyring),
                _ => KeyPlan::AskPassword,
            }
        }
        None => {
            let new_key = match Key::generate() {
                Ok(key) => key,
                Err(error) => return KeyPlan::Failed(crate::i18n::tr("No random key could be made: {error}").replace("{error}",&error.to_string())),
            };
            if storage == KeyStorage::File {
                return match write_key_file(&key_file, &new_key) {
                    Ok(()) => KeyPlan::Ready(new_key, Protection::KeyFile),
                    Err(error) => KeyPlan::Failed(crate::i18n::tr("The key file could not be written: {error}").replace("{error}",&error.to_string())),
                };
            }
            if storage == KeyStorage::Keyring
                && sources.keyring_available()
                && sources.keyring_store(&entry.id, &entry.name, &new_key).is_ok()
            {
                return KeyPlan::Ready(new_key, Protection::Keyring);
            }
            KeyPlan::ChooseProtection
        }
    }
}

/// Why a profile did not open.
#[derive(Debug)]
pub enum OpenError {
    /// The password or key does not fit.
    WrongKey,
    Other(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongKey => {
                formatter.write_str(crate::i18n::tr("That password does not open this profile."))
            }
            Self::Other(detail) => formatter.write_str(detail),
        }
    }
}

fn database_error(error: bitter_core::DatabaseError) -> OpenError {
    if error.is_wrong_key() {
        OpenError::WrongKey
    } else {
        OpenError::Other(crate::i18n::tr("{error}\n\nCheck permissions and available disk space. If the file is damaged, back up the profile before trying to recover it.").replace("{error}",&error.to_string()))
    }
}

/// What a browser window needs from an unlocked profile.
pub struct ProfileData {
    #[cfg_attr(not(test), allow(dead_code))]
    pub id: String,
    pub name: String,
    pub color: u8,
    pub web_data_dir: String,
    pub web_cache_dir: String,
    /// The engine keeps the sites' data (cookies, storage, cache) in
    /// memory and writes nothing to `web_data_dir` or `web_cache_dir`.
    /// A temporary profile does: its network process could otherwise
    /// write there after the profile was removed and leave it on disk.
    pub web_data_in_memory: bool,
    /// Downloaded filter lists; public data shared by every profile.
    pub filter_lists: PathBuf,
    /// The engine's compiled form of the filter lists.
    pub compiled_filters: PathBuf,
    pub history_db: PathBuf,
    pub bookmarks_db: PathBuf,
    pub key: Key,
    pub vault: Vault,
}

impl ProfileData {
    /// The store of one of the profile's documents.
    pub fn store(&self, name: &str) -> Store {
        self.vault.store(name)
    }
}

/// An unlocked profile with its databases open.
pub struct Unlocked {
    pub data: ProfileData,
    pub history: History,
    pub bookmarks: Bookmarks,
    pub config: PreferenceState,
    /// What was moved from an earlier version, if anything.
    pub migration: Report,
}

/// The plain files an earlier version left for the default profile.
pub fn legacy_of(paths: &Profile) -> Legacy {
    Legacy {
        data_dir: paths.data_dir().to_owned(),
        config_path: paths.config_path(),
    }
}

/// Opens the databases of `paths` with `key`. The default profile first
/// takes over the plain files of earlier versions.
pub fn unlock(paths: &Profile, entry: &ProfileEntry, key: Key) -> Result<Unlocked, OpenError> {
    let vault = Vault::open(&paths.vault_db(), &key).map_err(database_error)?;
    let (history_db, bookmarks_db) = (paths.history_db(), paths.bookmarks_db());
    let migration = if paths.id() == DEFAULT_PROFILE {
        let legacy = legacy_of(paths);
        if legacy.pending() {
            migrate::migrate(
                &legacy,
                &migrate::Target {
                    history_db: &history_db,
                    bookmarks_db: &bookmarks_db,
                    vault: &vault,
                    key: &key,
                },
            )
        } else {
            Report::default()
        }
    } else {
        Report::default()
    };
    for problem in &migration.problems {
        tracing::warn!("A file of an earlier version could not be moved: {problem}");
    }
    let history = History::open_at(&history_db, Some(&key)).map_err(database_error)?;
    let bookmarks = Bookmarks::open_at(&bookmarks_db, Some(&key)).map_err(database_error)?;
    let config = Rc::new(RefCell::new(ConfigStore::open(
        vault.store(migrate::CONFIG),
    )));
    Ok(Unlocked {
        data: ProfileData {
            id: entry.id.clone(),
            name: entry.name.clone(),
            color: entry.color,
            web_data_dir: paths.web_data_dir().to_owned(),
            web_cache_dir: paths.web_cache_dir().to_owned(),
            web_data_in_memory: false,
            filter_lists: paths.data_dir().join("filter-lists"),
            compiled_filters: Path::new(paths.web_cache_dir()).join("content-filters"),
            history_db,
            bookmarks_db,
            key,
            vault,
        },
        history,
        bookmarks,
        config,
        migration,
    })
}

/// Re-encrypts the three databases of a closed profile from `old` to `new`.
/// When one of them fails, the ones already changed are changed back, so
/// the profile keeps opening with `old`.
pub fn rekey_profile(paths: &Profile, old: &Key, new: &Key) -> Result<(), String> {
    let databases = [paths.vault_db(), paths.history_db(), paths.bookmarks_db()];
    let mut done: Vec<&PathBuf> = Vec::new();
    for database in &databases {
        if !database.exists() {
            continue;
        }
        if let Err(error) = rekey_database(database, old, new) {
            for changed in done {
                if let Err(undo) = rekey_database(changed, new, old) {
                    tracing::error!("Could not restore the key of a database: {undo}");
                }
            }
            return Err(format!("{}: {error}", database.display()));
        }
        done.push(database);
    }
    Ok(())
}

/// What a window can ask about and do with profiles. The application
/// implements it: switching a profile replaces the window.
pub trait ProfileHost {
    fn profiles(&self) -> Vec<ProfileEntry>;
    /// The id of the profile this window shows.
    fn current(&self) -> String;
    fn keyring_available(&self) -> bool;
    fn switch_to(&self, id: &str);
    fn create(&self, name: &str) -> Result<ProfileEntry, String>;
    fn rename(&self, id: &str, name: &str) -> Result<(), String>;
    /// Removes another profile and everything it stored.
    fn remove(&self, id: &str) -> Result<(), String>;
    /// Sets, changes or (with `None`) removes the password of the current
    /// profile. The window is reopened afterwards.
    fn set_password(&self, password: Option<&str>) -> Result<(), String>;
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A keyring in memory.
    #[derive(Default)]
    pub struct MemoryKeys {
        pub available: bool,
        pub keys: RefCell<HashMap<String, Key>>,
        pub fail: Option<&'static str>,
    }

    impl MemoryKeys {
        pub fn working() -> Self {
            Self {
                available: true,
                ..Self::default()
            }
        }
    }

    impl KeySources for MemoryKeys {
        fn keyring_available(&self) -> bool {
            self.available
        }
        fn keyring_lookup(&self, profile: &str) -> Result<Option<Key>, String> {
            match self.fail {
                Some(reason) => Err(reason.to_owned()),
                None if !self.available => Err("the system keyring is not available".into()),
                None => Ok(self.keys.borrow().get(profile).cloned()),
            }
        }
        fn keyring_store(&self, profile: &str, _: &str, key: &Key) -> Result<(), String> {
            if !self.available || self.fail.is_some() {
                return Err("the system keyring is not available".into());
            }
            self.keys
                .borrow_mut()
                .insert(profile.to_owned(), key.clone());
            Ok(())
        }
        fn keyring_delete(&self, profile: &str) -> Result<(), String> {
            self.keys.borrow_mut().remove(profile);
            Ok(())
        }
    }

    impl KeySources for Rc<MemoryKeys> {
        fn keyring_available(&self) -> bool {
            self.as_ref().keyring_available()
        }
        fn keyring_lookup(&self, profile: &str) -> Result<Option<Key>, String> {
            self.as_ref().keyring_lookup(profile)
        }
        fn keyring_store(&self, profile: &str, name: &str, key: &Key) -> Result<(), String> {
            self.as_ref().keyring_store(profile, name, key)
        }
        fn keyring_delete(&self, profile: &str) -> Result<(), String> {
            self.as_ref().keyring_delete(profile)
        }
    }

    /// A temporary set of XDG directories.
    pub struct Roots {
        pub dir: tempfile::TempDir,
    }

    impl Roots {
        pub fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
            }
        }
        pub fn config(&self) -> PathBuf {
            self.dir.path().join("config")
        }
        pub fn data(&self) -> PathBuf {
            self.dir.path().join("data")
        }
        pub fn cache(&self) -> PathBuf {
            self.dir.path().join("cache")
        }
        pub fn open(&self, id: &str) -> Profile {
            // A process that another test starts holds the lock files open
            // between its fork and its exec: a lock this test just released
            // can look taken for a moment.
            let began = std::time::Instant::now();
            loop {
                match Profile::open_named_at(&self.config(), &self.data(), &self.cache(), id) {
                    Err(bitter_core::paths::ProfileError::InUse(_))
                        if began.elapsed() < std::time::Duration::from_secs(5) =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    opened => return opened.unwrap(),
                }
            }
        }
    }

    pub fn entry(id: &str, name: &str, protection: Option<Protection>) -> ProfileEntry {
        ProfileEntry {
            id: id.to_owned(),
            name: name.to_owned(),
            protection,
            color: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use bitter_core::config::{Preferences, Theme};

    #[test]
    fn a_configuration_directory_has_one_private_keyring_identifier() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bitter-browser");
        // Looking up a key never creates the identifier.
        assert_eq!(keyring_id(&root, false).unwrap(), None);
        assert!(!root.exists());

        let id = keyring_id(&root, true).unwrap().unwrap();
        assert_eq!(id.len(), 32);
        assert!(id.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let path = root.join(KEYRING_ID_FILE);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        // It stays the same, and another directory gets another one.
        assert_eq!(keyring_id(&root, true).unwrap(), Some(id.clone()));
        assert_eq!(keyring_id(&root, false).unwrap(), Some(id.clone()));
        let other = keyring_id(&dir.path().join("other"), true)
            .unwrap()
            .unwrap();
        assert_ne!(other, id);

        // A damaged file is an error: a new identifier would hide the keys
        // stored under the old one.
        std::fs::write(&path, b"not an identifier").unwrap();
        let error = keyring_id(&root, true).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        // Without an identifier this directory has no key in the keyring,
        // and nothing reaches the keyring to find that out.
        let keys = SystemKeys::new(&dir.path().join("empty"));
        assert_eq!(keys.keyring_lookup("default").unwrap(), None);
        keys.keyring_delete("default").unwrap();
        assert!(SystemKeys::new(&root).keyring_lookup("default").is_err());
    }

    #[test]
    fn a_new_profile_gets_a_keyring_key_and_finds_it_again() {
        let roots = Roots::new();
        let paths = roots.open(DEFAULT_PROFILE);
        let keys = MemoryKeys::working();
        let fresh = entry(DEFAULT_PROFILE, "Default", None);
        let KeyPlan::Ready(key, Protection::Keyring) =
            plan_key_with(&fresh, &paths, &keys, KeyStorage::Keyring)
        else {
            panic!("a keyring key was expected");
        };
        assert_eq!(keys.keys.borrow().get(DEFAULT_PROFILE), Some(&key));
        assert!(!paths.key_file().exists());

        let known = entry(DEFAULT_PROFILE, "Default", Some(Protection::Keyring));
        assert_eq!(
            plan_key_with(&known, &paths, &keys, KeyStorage::Keyring),
            KeyPlan::Ready(key.clone(), Protection::Keyring)
        );

        // The key left the keyring: the profile cannot be opened, and no
        // new key is made that would hide the data for good.
        keys.keys.borrow_mut().clear();
        let KeyPlan::Failed(reason) = plan_key_with(&known, &paths, &keys, KeyStorage::Keyring)
        else {
            panic!("a failure was expected");
        };
        assert!(
            reason.contains("no longer in the system keyring"),
            "{reason}"
        );
        assert!(keys.keys.borrow().is_empty());
        // A locked or broken keyring says so.
        let locked = MemoryKeys {
            available: true,
            fail: Some("the system keyring is locked"),
            ..MemoryKeys::default()
        };
        let KeyPlan::Failed(reason) = plan_key_with(&known, &paths, &locked, KeyStorage::Keyring)
        else {
            panic!("a failure was expected");
        };
        assert!(reason.contains("the system keyring is locked"), "{reason}");
    }

    #[test]
    fn without_a_keyring_the_user_chooses_and_key_files_are_private() {
        let roots = Roots::new();
        let paths = roots.open("p-work");
        let none = MemoryKeys::default();
        let fresh = entry("p-work", "Work", None);
        assert_eq!(
            plan_key_with(&fresh, &paths, &none, KeyStorage::Keyring),
            KeyPlan::ChooseProtection
        );
        // A keyring that refuses the key leaves the choice to the user too.
        let refusing = MemoryKeys {
            available: true,
            fail: Some("denied"),
            ..MemoryKeys::default()
        };
        assert_eq!(
            plan_key_with(&fresh, &paths, &refusing, KeyStorage::Keyring),
            KeyPlan::ChooseProtection
        );
        assert_eq!(
            plan_key_with(
                &entry("p-work", "Work", Some(Protection::Password)),
                &paths,
                &none,
                KeyStorage::Keyring
            ),
            KeyPlan::AskPassword
        );

        // The key file mode writes the key once, for this user only.
        let KeyPlan::Ready(key, Protection::KeyFile) =
            plan_key_with(&fresh, &paths, &none, KeyStorage::File)
        else {
            panic!("a key file was expected");
        };
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(paths.key_file())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(read_key_file(&paths.key_file()).unwrap(), key);
        assert!(
            write_key_file(&paths.key_file(), &key).is_err(),
            "never replaced"
        );
        let with_file = entry("p-work", "Work", Some(Protection::KeyFile));
        assert_eq!(
            plan_key_with(&with_file, &paths, &none, KeyStorage::Keyring),
            KeyPlan::Ready(key.clone(), Protection::KeyFile)
        );
        assert!(
            write_key_file(&paths.database_dir().join("k2"), &Key::typed_password("x")).is_err()
        );

        // Asked to stay out of the keyring, a working one is not used.
        let working = MemoryKeys::working();
        let elsewhere = Roots::new();
        let other = elsewhere.open("p-ask");
        assert_eq!(
            plan_key_with(
                &entry("p-ask", "Ask", None),
                &other,
                &working,
                KeyStorage::Ask
            ),
            KeyPlan::ChooseProtection
        );
        assert!(working.keys.borrow().is_empty());
        assert!(!other.key_file().exists());

        // A damaged or missing key file is a failure that names the file.
        std::fs::write(paths.key_file(), b"not a key").unwrap();
        let KeyPlan::Failed(reason) = plan_key_with(&with_file, &paths, &none, KeyStorage::Keyring)
        else {
            panic!("a failure was expected");
        };
        assert!(reason.contains("key file"), "{reason}");
        std::fs::remove_file(paths.key_file()).unwrap();
        assert!(matches!(
            plan_key_with(&with_file, &paths, &none, KeyStorage::Keyring),
            KeyPlan::Failed(_)
        ));
    }

    #[test]
    fn a_lost_profile_list_is_recovered_from_the_key_that_exists() {
        let roots = Roots::new();
        let paths = roots.open("p-kept");
        let unknown = entry("p-kept", "Kept", None);

        // Databases exist with a key file.
        let key = Key::generate().unwrap();
        write_key_file(&paths.key_file(), &key).unwrap();
        drop(unlock(&paths, &unknown, key.clone()).unwrap());
        assert_eq!(
            plan_key_with(
                &unknown,
                &paths,
                &MemoryKeys::default(),
                KeyStorage::Keyring
            ),
            KeyPlan::Ready(key.clone(), Protection::KeyFile)
        );
        // … with a keyring key.
        std::fs::remove_file(paths.key_file()).unwrap();
        let keys = MemoryKeys::working();
        keys.keyring_store("p-kept", "Kept", &key).unwrap();
        assert_eq!(
            plan_key_with(&unknown, &paths, &keys, KeyStorage::Keyring),
            KeyPlan::Ready(key, Protection::Keyring)
        );
        // … with neither: it must have a password. No new key is made.
        keys.keyring_delete("p-kept").unwrap();
        assert_eq!(
            plan_key_with(&unknown, &paths, &keys, KeyStorage::File),
            KeyPlan::AskPassword
        );
        assert!(!paths.key_file().exists());
    }

    #[test]
    fn unlocking_opens_encrypted_databases_and_rejects_another_key() {
        let roots = Roots::new();
        let paths = roots.open("p-work");
        let work = entry("p-work", "Work", Some(Protection::Password));
        let password = Key::password("correct horse battery").unwrap();
        let unlocked = unlock(&paths, &work, password.clone()).unwrap();
        assert_eq!(unlocked.data.name, "Work");
        assert_eq!(unlocked.data.id, "p-work");
        assert!(!unlocked.migration.moved_anything());
        unlocked
            .history
            .add_visit("https://secret.example.test/", Some("Secret"))
            .unwrap();
        unlocked
            .bookmarks
            .add_bookmark("https://secret.example.test/", None)
            .unwrap();
        let preferences = Preferences {
            theme: Theme::Dark,
            ..Preferences::default()
        };
        unlocked
            .config
            .borrow_mut()
            .as_mut()
            .unwrap()
            .save(preferences)
            .unwrap();
        unlocked
            .data
            .store("session.json")
            .write_durably(b"{}")
            .unwrap();
        drop(unlocked);

        // Nothing in the profile directory is readable without the key.
        for file in std::fs::read_dir(paths.database_dir()).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|extension| extension == "db") {
                let bytes = std::fs::read(&path).unwrap();
                assert!(!bytes.starts_with(b"SQLite format 3"), "{}", path.display());
                assert!(
                    !bytes.windows(14).any(|window| window == b"secret.example"),
                    "{}",
                    path.display()
                );
            }
        }
        for wrong in [Key::typed_password("guess"), Key::generate().unwrap()] {
            let error = unlock(&paths, &work, wrong).err().expect("a wrong key");
            assert!(matches!(error, OpenError::WrongKey));
            assert_eq!(
                error.to_string(),
                "That password does not open this profile."
            );
        }
        let unlocked = unlock(&paths, &work, password).unwrap();
        assert_eq!(unlocked.history.count().unwrap(), 1);
        assert_eq!(unlocked.bookmarks.count().unwrap(), 1);
        assert_eq!(
            crate::preferences::current(&unlocked.config).theme,
            Theme::Dark
        );
    }

    #[test]
    fn the_default_profile_takes_over_the_files_of_earlier_versions() {
        let roots = Roots::new();
        let paths = roots.open(DEFAULT_PROFILE);
        let legacy = legacy_of(&paths);
        History::open(&legacy.data_dir)
            .unwrap()
            .add_visit("https://old.example.test/", Some("Old"))
            .unwrap();
        Bookmarks::open(&legacy.data_dir)
            .unwrap()
            .add_bookmark("https://old.example.test/", Some("Old"))
            .unwrap();
        let mut config = ConfigStore::open(legacy.config_path.clone()).unwrap();
        let preferences = Preferences {
            default_zoom: 125,
            ..Preferences::default()
        };
        config.save(preferences).unwrap();
        std::fs::write(
            legacy.data_dir.join("zoom.json"),
            br#"{"version":1,"sites":[]}"#,
        )
        .unwrap();

        let default = entry(DEFAULT_PROFILE, "Default", Some(Protection::KeyFile));
        let key = Key::generate().unwrap();
        let unlocked = unlock(&paths, &default, key.clone()).unwrap();
        assert_eq!(unlocked.migration.history, Some(1));
        assert_eq!(unlocked.migration.bookmarks, Some(1));
        assert_eq!(unlocked.migration.documents, ["config.toml", "zoom.json"]);
        assert!(unlocked.migration.problems.is_empty());
        assert_eq!(unlocked.history.count().unwrap(), 1);
        assert_eq!(
            crate::preferences::current(&unlocked.config).default_zoom,
            125
        );
        assert!(!legacy.pending(), "the plain files are gone");
        drop(unlocked);
        // The next start has nothing left to move.
        assert!(
            !unlock(&paths, &default, key)
                .unwrap()
                .migration
                .moved_anything()
        );

        // Another profile never touches the old files.
        drop(paths);
        std::fs::write(roots.data().join("bitter-browser/zoom.json"), b"{}").unwrap();
        let other = roots.open("p-other");
        let unlocked = unlock(
            &other,
            &entry("p-other", "Other", None),
            Key::generate().unwrap(),
        )
        .unwrap();
        assert!(!unlocked.migration.moved_anything());
        assert!(roots.data().join("bitter-browser/zoom.json").exists());
    }

    #[test]
    fn changing_the_key_re_encrypts_every_database_or_none() {
        let roots = Roots::new();
        let paths = roots.open("p-work");
        let work = entry("p-work", "Work", None);
        let (old, new) = (
            Key::generate().unwrap(),
            Key::password("a new password").unwrap(),
        );
        let unlocked = unlock(&paths, &work, old.clone()).unwrap();
        unlocked
            .history
            .add_visit("https://kept.example.test/", None)
            .unwrap();
        drop(unlocked);

        rekey_profile(&paths, &old, &new).unwrap();
        assert!(matches!(
            unlock(&paths, &work, old.clone()),
            Err(OpenError::WrongKey)
        ));
        assert_eq!(
            unlock(&paths, &work, new.clone())
                .unwrap()
                .history
                .count()
                .unwrap(),
            1
        );

        // One database cannot be changed: the others go back to the key
        // they had, and the profile still opens.
        std::fs::write(paths.bookmarks_db(), b"damaged").unwrap();
        let error = rekey_profile(&paths, &new, &old).unwrap_err();
        assert!(error.contains("bookmarks.db"), "{error}");
        std::fs::remove_file(paths.bookmarks_db()).unwrap();
        let unlocked = unlock(&paths, &work, new.clone()).unwrap();
        assert_eq!(unlocked.history.count().unwrap(), 1);
        drop(unlocked);
        // With the wrong old key nothing changes either.
        assert!(rekey_profile(&paths, &old, &Key::generate().unwrap()).is_err());
        assert!(unlock(&paths, &work, new).is_ok());
    }
}
