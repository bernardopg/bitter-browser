use crate::i18n::tr;
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const PROFILE_DIR: &str = "bitter-browser";
/// The id of the profile every installation has.
pub const DEFAULT_PROFILE: &str = "default";

/// Profile ids are directory names made by the browser: lower-case
/// letters, digits and hyphens.
pub fn valid_profile_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !id.starts_with('-')
}
// Keep WebKit's previous default directories so existing website data stays available.
const WEBKIT_DIR: &str = "bitter-ui";

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("{}", tr("Could not find an absolute {label} directory. Check HOME and your XDG settings.").replace("{label}", &tr(.0)))]
    MissingBase(&'static str),
    #[error("{}", tr("Could not access {path}: {error}").replace("{error}", &.source.to_string()).replace("{path}", &.path.to_string_lossy()))]
    Access { path: PathBuf, source: io::Error },
    #[error("{}", tr("This profile is already open. Close the other Bitter Browser instance and try again. Profile: {path}").replace("{path}", &.0.to_string_lossy()))]
    InUse(PathBuf),
    #[error("{}", tr("WebKit requires a UTF-8 profile path. Check your XDG settings: {path}").replace("{path}", &.0.to_string_lossy()))]
    UnsupportedPath(PathBuf),
}

#[derive(Debug)]
pub struct Profile {
    id: String,
    config: PathBuf,
    data: PathBuf,
    databases: PathBuf,
    web_data: String,
    web_cache: String,
    // Keep these files open until the application exits. Never unlink a held lock.
    _locks: Vec<File>,
}

impl Profile {
    pub fn open() -> Result<Self, ProfileError> {
        Self::open_at(
            &base(dirs::config_dir(), "configuration")?,
            &base(dirs::data_dir(), "data")?,
            &base(dirs::cache_dir(), "cache")?,
        )
    }

    /// Opens the default profile below explicit base directories instead of
    /// the XDG ones, for tests and tools that must not touch the user's
    /// profile.
    pub fn open_at(config: &Path, data: &Path, cache: &Path) -> Result<Self, ProfileError> {
        Self::open_named_at(config, data, cache, DEFAULT_PROFILE)
    }

    /// Opens the profile with this id in the XDG directories.
    pub fn open_named(id: &str) -> Result<Self, ProfileError> {
        Self::open_named_at(
            &base(dirs::config_dir(), "configuration")?,
            &base(dirs::data_dir(), "data")?,
            &base(dirs::cache_dir(), "cache")?,
            id,
        )
    }

    /// Opens the profile with this id below explicit base directories.
    ///
    /// Every profile keeps its encrypted databases in
    /// `<config>/bitter-browser/profiles/<id>/`. The default profile keeps
    /// the website data directories of earlier versions; other profiles get
    /// their own below `bitter-browser/profiles/<id>/web`.
    pub fn open_named_at(
        config: &Path,
        data: &Path,
        cache: &Path,
        id: &str,
    ) -> Result<Self, ProfileError> {
        if !valid_profile_id(id) {
            return Err(access(
                &config.join(PROFILE_DIR).join("profiles").join(id),
                io::Error::new(io::ErrorKind::InvalidInput, tr("invalid profile id")),
            ));
        }
        let data_dir = data.join(PROFILE_DIR);
        let config = config.join(PROFILE_DIR);
        let cache_dir = cache.join(PROFILE_DIR);
        let databases = config.join("profiles").join(id);
        let mut directories = vec![
            data_dir.clone(),
            config.clone(),
            config.join("profiles"),
            databases.clone(),
        ];
        let (web_data, web_cache) = if id == DEFAULT_PROFILE {
            (data.join(WEBKIT_DIR), cache.join(WEBKIT_DIR))
        } else {
            let data_profile = data_dir.join("profiles").join(id);
            let cache_profile = cache_dir.join("profiles").join(id);
            directories.extend([
                data_dir.join("profiles"),
                data_profile.clone(),
                cache_dir.clone(),
                cache_dir.join("profiles"),
                cache_profile.clone(),
            ]);
            (data_profile.join("web"), cache_profile.join("web"))
        };
        directories.extend([web_data.clone(), web_cache.clone()]);
        let web_data_utf8 = webkit_path(&web_data)?;
        let web_cache_utf8 = webkit_path(&web_cache)?;
        let lockable = [&data_dir, &config, &databases, &web_data, &web_cache];
        let mut locked = std::collections::HashSet::new();
        let mut locks = Vec::new();
        for path in &directories {
            let directory = private_directory(path)?;
            if lockable.contains(&path) && locked.insert(directory) {
                locks.push(lock_directory(path)?);
            }
        }

        Ok(Self {
            id: id.to_owned(),
            config,
            data: data_dir,
            databases,
            web_data: web_data_utf8,
            web_cache: web_cache_utf8,
            _locks: locks,
        })
    }

    /// Removes everything a profile other than the default one stored:
    /// its encrypted databases, website data and cache. The profile must
    /// not be open.
    ///
    /// The cache is not deleted in place: it is moved below
    /// `<cache>/bitter-browser/removed/` and emptied there, all but its
    /// disk cache directories (`WebKitCache`), which stay empty until
    /// [`Profile::remove_set_aside_at`] removes them once this process
    /// has ended. WebKit's network process serves every profile of the
    /// browser, keeps the session of a closed window while its web
    /// processes live, and watches a file in the disk cache of each
    /// session with a monitor it never disconnects, also after the
    /// session ends. Deleting the directory in place made the session
    /// write it anew a few seconds later, and the watch then called into
    /// the cache; after the session ends that call crashes the network
    /// process, and the pages of the open profile with it
    /// (`NetworkCache::dumpFileChanged`, WebKitGTK 2.54.5, 2026-12-16).
    /// Moving a directory above the watched one sends the watch no event.
    pub fn remove_named_at(
        config: &Path,
        data: &Path,
        cache: &Path,
        id: &str,
    ) -> Result<(), ProfileError> {
        if !valid_profile_id(id) || id == DEFAULT_PROFILE {
            return Err(access(
                &config.join(PROFILE_DIR).join("profiles").join(id),
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    tr("this profile cannot be removed"),
                ),
            ));
        }
        for directory in [
            config.join(PROFILE_DIR).join("profiles").join(id),
            data.join(PROFILE_DIR).join("profiles").join(id),
        ] {
            remove_directory(&directory)?;
        }
        set_cache_aside(cache, id)
    }

    /// Removes the website data of a removed profile when it came back:
    /// WebKit's network process keeps the session of a closed window for a
    /// while and can write to its directory again (2026-12-22). Whether
    /// there was any. The cache stays: see [`Profile::remove_named_at`].
    /// The profile must not be listed any more.
    pub fn remove_data_written_again_at(data: &Path, id: &str) -> Result<bool, ProfileError> {
        let directory = data.join(PROFILE_DIR).join("profiles").join(id);
        if !valid_profile_id(id) || id == DEFAULT_PROFILE || !directory.exists() {
            return Ok(false);
        }
        remove_directory(&directory).map(|()| true)
    }

    /// Removes what [`Profile::remove_named_at`] set aside in browsers
    /// that have ended, and what their network process wrote again for
    /// the profiles they removed. Run it before a profile is opened.
    /// What could not be removed is returned, and tried again at the
    /// next call.
    pub fn remove_set_aside_at(config: &Path, data: &Path, cache: &Path) -> Vec<ProfileError> {
        let mut failed = Vec::new();
        let aside = cache.join(PROFILE_DIR).join(REMOVED_DIR);
        for entry in fs::read_dir(&aside).into_iter().flatten().flatten() {
            let name = entry.file_name();
            // `<process id>.<profile id>`, and a number after another dot.
            let mut parts = name.to_str().unwrap_or_default().split('.');
            let (Some(pid), Some(id)) = (parts.next(), parts.next()) else {
                continue;
            };
            let Ok(pid) = pid.parse::<u32>() else {
                continue;
            };
            // The browser that set it aside, or a process that took its
            // id since, still runs.
            if pid == std::process::id() || Path::new("/proc").join(pid.to_string()).exists() {
                continue;
            }
            if valid_profile_id(id)
                && id != DEFAULT_PROFILE
                && !config.join(PROFILE_DIR).join("profiles").join(id).exists()
            {
                for directory in [
                    data.join(PROFILE_DIR).join("profiles").join(id),
                    cache.join(PROFILE_DIR).join("profiles").join(id),
                ] {
                    failed.extend(remove_directory(&directory).err());
                }
            }
            failed.extend(remove_directory(&entry.path()).err());
        }
        failed
    }

    /// [`Profile::remove_named_at`] in the XDG directories.
    pub fn remove_named(id: &str) -> Result<(), ProfileError> {
        Self::remove_named_at(
            &base(dirs::config_dir(), "configuration")?,
            &base(dirs::data_dir(), "data")?,
            &base(dirs::cache_dir(), "cache")?,
            id,
        )
    }

    /// The directory that holds the list of profiles:
    /// `<config>/bitter-browser`.
    pub fn config_root() -> Result<PathBuf, ProfileError> {
        Ok(base(dirs::config_dir(), "configuration")?.join(PROFILE_DIR))
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// The directory of this profile's encrypted databases.
    pub fn database_dir(&self) -> &Path {
        &self.databases
    }

    pub fn history_db(&self) -> PathBuf {
        self.databases.join("history.db")
    }

    pub fn bookmarks_db(&self) -> PathBuf {
        self.databases.join("bookmarks.db")
    }

    pub fn vault_db(&self) -> PathBuf {
        self.databases.join("vault.db")
    }

    /// Where the key is kept for a profile protected by a key file.
    pub fn key_file(&self) -> PathBuf {
        self.databases.join("key")
    }

    /// The directory with the list of profiles.
    pub fn config_dir(&self) -> &Path {
        &self.config
    }

    pub fn config_path(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    pub fn data_dir(&self) -> &Path {
        &self.data
    }

    pub fn web_data_dir(&self) -> &str {
        &self.web_data
    }

    pub fn web_cache_dir(&self) -> &str {
        &self.web_cache
    }
}

/// Removes the directories in which WebKit keeps a site's address but no
/// data of it: `storage/<site>/<site>/` with nothing in it but a file
/// `origin`. Clearing the data of a site that was used since the browser
/// started leaves one (WebKitGTK 2.54.5, 2026-12-22), and so names the
/// site. Run it before the engine opens `web_data`: it makes the file
/// again only when it opens the site's storage. What could not be removed
/// is returned.
pub fn remove_storage_without_data(web_data: &Path) -> Vec<ProfileError> {
    let mut failed = Vec::new();
    let directories = |parent: &Path| {
        fs::read_dir(parent)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .collect::<Vec<_>>()
    };
    for site in directories(&web_data.join("storage")) {
        for frame in directories(&site) {
            if holds_no_data(&frame, true).unwrap_or(false) {
                failed.extend(remove_directory(&frame).err());
            }
        }
        // Only when it is empty now.
        let _ = fs::remove_dir(&site);
    }
    failed
}

/// Whether there is no file below `directory`, but one `origin` directly in
/// it when `top`. Anything that cannot be read counts as data.
fn holds_no_data(directory: &Path, top: bool) -> io::Result<bool> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let known = if kind.is_dir() {
            holds_no_data(&entry.path(), false)?
        } else {
            top && kind.is_file() && entry.file_name() == "origin"
        };
        if !known {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The directory, in the browser's cache directory, where the caches of
/// removed profiles wait until the browser that removed them has ended.
/// Each is named `<process id>.<profile id>`, with a number after another
/// dot when the name was taken.
const REMOVED_DIR: &str = "removed";
/// WebKit's disk cache, in a profile's web cache directory.
const DISK_CACHE_DIR: &str = "WebKitCache";

fn remove_directory(directory: &Path) -> Result<(), ProfileError> {
    match fs::remove_dir_all(directory) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(access(directory, error)),
    }
}

/// Moves the cache directory of the profile `id` below the removed
/// caches and empties it there, all but its disk caches; see
/// [`Profile::remove_named_at`].
fn set_cache_aside(cache: &Path, id: &str) -> Result<(), ProfileError> {
    let from = cache.join(PROFILE_DIR).join("profiles").join(id);
    if fs::symlink_metadata(&from).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        return Ok(());
    }
    let aside = cache.join(PROFILE_DIR).join(REMOVED_DIR);
    private_directory(&aside)?;
    // A removal that failed half-way can have left one: it may hold a
    // watched disk cache, so it is kept too.
    let name = format!("{}.{id}", std::process::id());
    let mut to = aside.join(&name);
    let mut number = 1;
    while fs::symlink_metadata(&to).is_ok() {
        number += 1;
        to = aside.join(format!("{name}.{number}"));
    }
    fs::rename(&from, &to).map_err(|error| access(&from, error))?;
    match empty_but_disk_caches(&to) {
        Ok(false) => remove_directory(&to),
        Ok(true) => Ok(()),
        Err(error) => Err(access(&to, error)),
    }
}

/// Removes everything below `directory` but the directories named
/// `WebKitCache`, which are emptied. Whether one was kept.
fn empty_but_disk_caches(directory: &Path) -> io::Result<bool> {
    let mut kept = false;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        // The type of the entry itself: a link is removed, not followed.
        if !entry.file_type()?.is_dir() {
            fs::remove_file(&path)?;
        } else if entry.file_name() == DISK_CACHE_DIR {
            // The watched file is directly in it: removing what else is
            // there sends the watch events about other names only.
            for inner in fs::read_dir(&path)? {
                let inner = inner?;
                if inner.file_type()?.is_dir() {
                    fs::remove_dir_all(inner.path())?;
                } else {
                    fs::remove_file(inner.path())?;
                }
            }
            kept = true;
        } else if empty_but_disk_caches(&path)? {
            kept = true;
        } else {
            fs::remove_dir(&path)?;
        }
    }
    Ok(kept)
}

fn base(path: Option<PathBuf>, label: &'static str) -> Result<PathBuf, ProfileError> {
    path.filter(|path| path.is_absolute())
        .ok_or(ProfileError::MissingBase(label))
}

fn webkit_path(path: &Path) -> Result<String, ProfileError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| ProfileError::UnsupportedPath(path.to_owned()))
}

fn access(path: &Path, source: io::Error) -> ProfileError {
    ProfileError::Access {
        path: path.to_owned(),
        source,
    }
}

fn owned_by_user(info: &fs::Metadata) -> bool {
    // SAFETY: geteuid has no arguments and returns the process's effective user ID.
    info.uid() == unsafe { libc::geteuid() }
}

fn lock_directory(path: &Path) -> Result<File, ProfileError> {
    let lock_path = path.join("profile.lock");
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&lock_path)
        .map_err(|error| access(&lock_path, error))?;
    let info = lock.metadata().map_err(|error| access(&lock_path, error))?;
    if !info.is_file() || !owned_by_user(&info) || info.nlink() != 1 {
        return Err(access(
            &lock_path,
            io::Error::other(tr("expected a private lock file")),
        ));
    }
    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(TryLockError::WouldBlock) => Err(ProfileError::InUse(path.to_owned())),
        Err(TryLockError::Error(error)) => Err(access(&lock_path, error)),
    }
}

fn private_directory(path: &Path) -> Result<(u64, u64), ProfileError> {
    fn prepare(path: &Path) -> io::Result<(u64, u64)> {
        fs::create_dir_all(path.parent().expect("profile has a base directory"))?;
        match DirBuilder::new().mode(0o700).create(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        let info = directory.metadata()?;
        if !owned_by_user(&info) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                tr("directory belongs to another user"),
            ));
        }
        if info.mode() & 0o7777 != 0o700 {
            directory.set_permissions(fs::Permissions::from_mode(0o700))?;
        }
        Ok((info.dev(), info.ino()))
    }

    prepare(path).map_err(|error| access(path, error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn locks_and_reopens_an_isolated_profile_with_legacy_paths() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let data = root.path().join("data");
        let cache = root.path().join("cache");
        let old_web_data = data.join(WEBKIT_DIR);
        fs::create_dir_all(&old_web_data).unwrap();
        fs::set_permissions(&old_web_data, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(old_web_data.join("existing"), b"example").unwrap();

        let profile = Profile::open_at(&config, &data, &cache).unwrap();
        assert_eq!(
            profile.config_path(),
            config.join("bitter-browser/config.toml")
        );
        assert_eq!(profile.data_dir(), data.join("bitter-browser"));
        assert_eq!(profile.web_data_dir(), old_web_data.to_str().unwrap());
        assert_eq!(
            profile.web_cache_dir(),
            cache.join(WEBKIT_DIR).to_str().unwrap()
        );
        assert_eq!(fs::read(old_web_data.join("existing")).unwrap(), b"example");
        for path in [
            profile.config_path().parent().unwrap().to_owned(),
            profile.data_dir().to_owned(),
            old_web_data,
            cache.join(WEBKIT_DIR),
        ] {
            assert_eq!(fs::metadata(path).unwrap().mode() & 0o777, 0o700);
        }
        assert!(matches!(
            Profile::open_at(&config, &data, &cache),
            Err(ProfileError::InUse(_))
        ));
        let other = root.path().join("other");
        assert!(Profile::open_at(&other, &other, &other).is_ok());
        // Sharing any one of the roots would still share persistent state.
        assert!(matches!(
            Profile::open_at(&config, &other, &other),
            Err(ProfileError::InUse(_))
        ));
        assert!(matches!(
            Profile::open_at(&other, &other, &cache),
            Err(ProfileError::InUse(_))
        ));
        assert!(Profile::open_at(&other, &other, &other).is_ok());
        drop(profile);
        assert!(Profile::open_at(&config, &data, &cache).is_ok());
    }

    #[test]
    fn rejects_relative_bases_symlinks_and_non_directories() {
        assert!(matches!(
            base(Some("relative".into()), "data"),
            Err(ProfileError::MissingBase("data"))
        ));
        assert!(base(None, "data").is_err());
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let path = root.path().join(PROFILE_DIR);
        symlink(outside.path(), &path).unwrap();
        assert!(Profile::open_at(root.path(), root.path(), root.path()).is_err());
        assert!(!outside.path().join("profile.lock").exists());
        fs::remove_file(&path).unwrap();
        fs::write(&path, b"existing").unwrap();
        assert!(Profile::open_at(root.path(), root.path(), root.path()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"existing");
    }

    #[test]
    fn rejects_a_lock_symlink_without_changing_the_target() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join(PROFILE_DIR);
        fs::create_dir(&data).unwrap();
        let sentinel = root.path().join("sentinel");
        fs::write(&sentinel, b"unchanged").unwrap();
        symlink(&sentinel, data.join("profile.lock")).unwrap();
        assert!(Profile::open_at(root.path(), root.path(), root.path()).is_err());
        assert_eq!(fs::read(sentinel).unwrap(), b"unchanged");
    }

    #[test]
    fn webkit_path_requires_utf8() {
        use std::os::unix::ffi::OsStringExt;
        let invalid = PathBuf::from(std::ffi::OsString::from_vec(vec![0xff, b'x']));
        assert!(matches!(
            webkit_path(&invalid),
            Err(ProfileError::UnsupportedPath(_))
        ));
        assert!(webkit_path(Path::new("/tmp/bitter")).is_ok());
    }

    #[test]
    fn reports_create_dir_failures() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("readonly");
        fs::create_dir(&base).unwrap();
        let mut perms = fs::metadata(&base).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o500);
        fs::set_permissions(&base, perms.clone()).unwrap();
        let result = Profile::open_at(&base, root.path(), root.path());
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o700);
        fs::set_permissions(&base, perms).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn rejects_lock_files_with_extra_hard_links() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config").join(PROFILE_DIR);
        fs::create_dir_all(&config).unwrap();
        let lock = config.join("profile.lock");
        fs::write(&lock, b"").unwrap();
        fs::hard_link(&lock, config.join("profile.lock.extra")).unwrap();
        let err = Profile::open_at(
            &root.path().join("config"),
            &root.path().join("data"),
            &root.path().join("cache"),
        );
        assert!(matches!(err, Err(ProfileError::Access { .. })));
    }

    #[test]
    fn reports_create_errors_for_unwritable_profile_parents() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let data = root.path().join("data");
        let cache = root.path().join("cache");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&cache).unwrap();
        fs::set_permissions(&data, fs::Permissions::from_mode(0o555)).unwrap();
        let err = Profile::open_at(&config, &data, &cache);
        fs::set_permissions(&data, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(err, Err(ProfileError::Access { .. })));
    }

    #[test]
    fn open_uses_xdg_directories() {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK.lock().unwrap();
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let data = root.path().join("data");
        let cache = root.path().join("cache");
        let old_config = std::env::var_os("XDG_CONFIG_HOME");
        let old_data = std::env::var_os("XDG_DATA_HOME");
        let old_cache = std::env::var_os("XDG_CACHE_HOME");
        unsafe {
            std::env::set_var("XDG_CONFIG_HOME", &config);
            std::env::set_var("XDG_DATA_HOME", &data);
            std::env::set_var("XDG_CACHE_HOME", &cache);
        }
        let profile = Profile::open().unwrap();
        assert_eq!(
            profile.config_path(),
            config.join("bitter-browser/config.toml")
        );
        assert_eq!(profile.id(), DEFAULT_PROFILE);
        assert_eq!(
            Profile::config_root().unwrap(),
            config.join("bitter-browser")
        );
        drop(profile);
        // Named profiles use the same XDG directories.
        let named = Profile::open_named("p-xdg").unwrap();
        assert_eq!(
            named.database_dir(),
            config.join("bitter-browser/profiles/p-xdg")
        );
        drop(named);
        Profile::remove_named("p-xdg").unwrap();
        assert!(!config.join("bitter-browser/profiles/p-xdg").exists());
        assert!(Profile::remove_named(DEFAULT_PROFILE).is_err());
        let profile = Profile::open().unwrap();
        unsafe {
            match old_config {
                Some(value) => std::env::set_var("XDG_CONFIG_HOME", value),
                None => std::env::remove_var("XDG_CONFIG_HOME"),
            }
            match old_data {
                Some(value) => std::env::set_var("XDG_DATA_HOME", value),
                None => std::env::remove_var("XDG_DATA_HOME"),
            }
            match old_cache {
                Some(value) => std::env::set_var("XDG_CACHE_HOME", value),
                None => std::env::remove_var("XDG_CACHE_HOME"),
            }
        }
        drop(profile);
    }

    #[test]
    fn rejects_a_lock_file_that_is_not_a_regular_file() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join(PROFILE_DIR);
        fs::create_dir(&data).unwrap();
        let lock = data.join("profile.lock");
        let c_path = std::ffi::CString::new(lock.as_os_str().as_encoded_bytes()).unwrap();
        let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
        assert_eq!(rc, 0);
        assert!(Profile::open_at(root.path(), root.path(), root.path()).is_err());
    }

    #[test]
    fn named_profiles_get_their_own_private_directories() {
        let root = tempfile::tempdir().unwrap();
        let (config, data, cache) = (
            root.path().join("config"),
            root.path().join("data"),
            root.path().join("cache"),
        );
        let work = Profile::open_named_at(&config, &data, &cache, "p-work").unwrap();
        assert_eq!(work.id(), "p-work");
        let databases = config.join("bitter-browser/profiles/p-work");
        assert_eq!(work.database_dir(), databases);
        assert_eq!(work.history_db(), databases.join("history.db"));
        assert_eq!(work.bookmarks_db(), databases.join("bookmarks.db"));
        assert_eq!(work.vault_db(), databases.join("vault.db"));
        assert_eq!(work.key_file(), databases.join("key"));
        assert_eq!(work.config_dir(), config.join("bitter-browser"));
        assert_eq!(
            work.web_data_dir(),
            data.join("bitter-browser/profiles/p-work/web")
                .to_str()
                .unwrap()
        );
        assert_eq!(
            work.web_cache_dir(),
            cache
                .join("bitter-browser/profiles/p-work/web")
                .to_str()
                .unwrap()
        );
        for directory in [
            databases.clone(),
            config.join("bitter-browser/profiles"),
            data.join("bitter-browser/profiles/p-work"),
            data.join("bitter-browser/profiles/p-work/web"),
            cache.join("bitter-browser/profiles/p-work/web"),
        ] {
            let mode = fs::metadata(&directory).unwrap().mode() & 0o7777;
            assert_eq!(mode, 0o700, "{}", directory.display());
        }
        // The same profile cannot be opened twice.
        assert!(matches!(
            Profile::open_named_at(&config, &data, &cache, "p-work"),
            Err(ProfileError::InUse(_))
        ));
        drop(work);

        // The default profile keeps the website data of earlier versions.
        let default = Profile::open_named_at(&config, &data, &cache, DEFAULT_PROFILE).unwrap();
        assert_eq!(default.id(), DEFAULT_PROFILE);
        assert_eq!(
            default.web_data_dir(),
            data.join(WEBKIT_DIR).to_str().unwrap()
        );
        assert_eq!(
            default.database_dir(),
            config.join("bitter-browser/profiles/default")
        );
        drop(default);

        for invalid in [
            "",
            "../escape",
            "Upper",
            "with space",
            "-leading",
            &"a".repeat(41),
        ] {
            assert!(!valid_profile_id(invalid), "{invalid:?}");
            assert!(Profile::open_named_at(&config, &data, &cache, invalid).is_err());
            assert!(Profile::remove_named_at(&config, &data, &cache, invalid).is_err());
        }
        assert!(!config.join("escape").exists());

        // Removing a profile deletes its three directories and nothing else.
        fs::write(databases.join("vault.db"), b"x").unwrap();
        Profile::remove_named_at(&config, &data, &cache, "p-work").unwrap();
        assert!(!databases.exists());
        assert!(!data.join("bitter-browser/profiles/p-work").exists());
        assert!(!cache.join("bitter-browser/profiles/p-work").exists());
        // Without a disk cache nothing is set aside.
        assert_eq!(
            fs::read_dir(cache.join("bitter-browser/removed"))
                .unwrap()
                .count(),
            0
        );
        assert!(config.join("bitter-browser/profiles/default").exists());
        Profile::remove_named_at(&config, &data, &cache, "p-work").unwrap();
        assert!(Profile::remove_named_at(&config, &data, &cache, DEFAULT_PROFILE).is_err());
    }

    /// Every path below `directory`, relative to it, in order.
    fn tree(directory: &Path) -> Vec<String> {
        let mut found = Vec::new();
        for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
            let path = entry.path();
            found.push(path.strip_prefix(directory).unwrap().display().to_string());
            if entry.file_type().unwrap().is_dir() {
                for inner in tree(&path) {
                    found.push(format!("{}/{inner}", entry.file_name().display()));
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn a_removed_profile_keeps_its_emptied_disk_cache_until_its_browser_has_ended() {
        let root = tempfile::tempdir().unwrap();
        let (config, data, cache) = (
            root.path().join("config"),
            root.path().join("data"),
            root.path().join("cache"),
        );
        let outside = root.path().join("outside");
        fs::write(&outside, b"kept").unwrap();
        let work = Profile::open_named_at(&config, &data, &cache, "p-work").unwrap();
        let web = PathBuf::from(work.web_cache_dir());
        drop(work);
        fs::create_dir_all(web.join("WebKitCache/Version 17/Records/A1")).unwrap();
        fs::write(web.join("WebKitCache/Version 17/salt"), b"salt").unwrap();
        fs::write(web.join("WebKitCache/other"), b"x").unwrap();
        fs::create_dir_all(web.join("CacheStorage")).unwrap();
        fs::write(web.join("CacheStorage/salt"), b"salt").unwrap();
        symlink(&outside, web.join("link")).unwrap();
        let watched = fs::metadata(web.join("WebKitCache")).unwrap().ino();

        Profile::remove_named_at(&config, &data, &cache, "p-work").unwrap();
        assert!(!cache.join("bitter-browser/profiles/p-work").exists());
        assert!(!data.join("bitter-browser/profiles/p-work").exists());
        let removed = cache.join("bitter-browser/removed");
        let aside = removed.join(format!("{}.p-work", std::process::id()));
        // The same directory, moved and emptied; the link's target stays.
        assert_eq!(tree(&aside), ["web", "web/WebKitCache"]);
        assert_eq!(
            fs::metadata(aside.join("web/WebKitCache")).unwrap().ino(),
            watched
        );
        assert_eq!(
            fs::metadata(&removed).unwrap().mode() & 0o7777,
            0o700,
            "{}",
            removed.display()
        );
        assert!(outside.exists());

        // The network process writes the profile's cache again, and the
        // same profile is removed again: what was set aside first stays.
        fs::create_dir_all(cache.join("bitter-browser/profiles/p-work/web/WebKitCache")).unwrap();
        Profile::remove_named_at(&config, &data, &cache, "p-work").unwrap();
        let again = removed.join(format!("{}.p-work.2", std::process::id()));
        assert_eq!(tree(&again), ["web", "web/WebKitCache"]);
        assert_eq!(tree(&aside), ["web", "web/WebKitCache"]);
        // Website data that came back goes at once.
        let written = data.join("bitter-browser/profiles/p-work/web");
        fs::create_dir_all(&written).unwrap();
        fs::write(written.join("observations.db"), b"site").unwrap();
        assert!(Profile::remove_data_written_again_at(&data, "p-work").unwrap());
        assert!(!written.parent().unwrap().exists());
        assert!(!Profile::remove_data_written_again_at(&data, "p-work").unwrap());
        fs::create_dir_all(data.join("bitter-browser/web")).unwrap();
        for id in [DEFAULT_PROFILE, "..", ""] {
            assert!(!Profile::remove_data_written_again_at(&data, id).unwrap());
        }
        assert!(data.join("bitter-browser/web").exists());
        // While this browser runs, nothing is removed.
        fs::create_dir_all(cache.join("bitter-browser/profiles/p-work/web/WebKitCache")).unwrap();
        fs::create_dir_all(data.join("bitter-browser/profiles/p-work/web")).unwrap();
        assert!(Profile::remove_set_aside_at(&config, &data, &cache).is_empty());
        assert!(aside.exists() && again.exists());

        // Once the browser that set them aside has ended, the next start
        // removes them, with what its network process wrote again, but not
        // the directories of a profile that is listed.
        // A process id no process can have: ids stay below `pid_max`. The
        // test does not start a process for one: a child started while
        // another test drops a profile shares that profile's lock until
        // it executes, and the other test then finds the profile in use.
        let pid: u32 = fs::read_to_string("/proc/sys/kernel/pid_max")
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        fs::rename(&aside, removed.join(format!("{pid}.p-work"))).unwrap();
        fs::rename(&again, removed.join(format!("{pid}.p-work.2"))).unwrap();
        let listed = Profile::open_named_at(&config, &data, &cache, "p-listed").unwrap();
        drop(listed);
        fs::create_dir_all(removed.join(format!("{pid}.p-listed/web/WebKitCache"))).unwrap();
        fs::create_dir_all(removed.join("not-a-process")).unwrap();
        assert!(Profile::remove_set_aside_at(&config, &data, &cache).is_empty());
        assert_eq!(tree(&removed), ["not-a-process"]);
        assert!(!cache.join("bitter-browser/profiles/p-work").exists());
        assert!(!data.join("bitter-browser/profiles/p-work").exists());
        assert!(cache.join("bitter-browser/profiles/p-listed/web").is_dir());
        assert!(data.join("bitter-browser/profiles/p-listed/web").is_dir());
    }

    #[test]
    fn storage_that_only_names_its_site_is_removed() {
        let root = tempfile::tempdir().unwrap();
        let storage = root.path().join("storage");
        let write = |path: &str| {
            let path = storage.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        };
        write("salt");
        write("cleared/cleared/origin");
        fs::create_dir_all(storage.join("cleared/cleared/LocalStorage")).unwrap();
        write("used/used/origin");
        write("used/used/LocalStorage/localstorage.sqlite3");
        // A frame of another site in it, without data.
        write("used/frame/origin");
        // A name of the engine's that is not known here.
        write("other/other/origin");
        write("other/other/persisted");
        write("nested/nested/IndexedDB/origin");
        std::os::unix::fs::symlink(root.path(), storage.join("link")).unwrap();

        assert!(remove_storage_without_data(root.path()).is_empty());
        assert!(!storage.join("cleared").exists());
        assert!(!storage.join("used/frame").exists());
        for kept in [
            "salt",
            "used/used/origin",
            "used/used/LocalStorage/localstorage.sqlite3",
            "other/other/origin",
            "nested/nested/IndexedDB/origin",
            "link",
        ] {
            assert!(storage.join(kept).exists(), "{kept}");
        }
        // Nothing to do, and no storage at all.
        assert!(remove_storage_without_data(root.path()).is_empty());
        assert!(remove_storage_without_data(&root.path().join("missing")).is_empty());
    }
}
