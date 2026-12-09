//! Where the control socket and the session token are, and how the token
//! is made and checked.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The socket's file name in the control directory.
pub const SOCKET_NAME: &str = "agent.sock";
/// The token's file name in the control directory.
pub const TOKEN_NAME: &str = "agent.token";
/// The file that receives what the started browser writes to its error
/// output.
pub const LOG_NAME: &str = "agent.log";

/// Overrides the control directory, for tests and for more than one
/// automation session on a machine.
pub const DIRECTORY_ENV: &str = "BITTER_AGENT_DIR";

/// The directory with the socket and the token: `BITTER_AGENT_DIR`, else
/// `bitter-browser` in the runtime directory, else in the cache directory
/// (a container often has no runtime directory). Inside Flatpak, where
/// each start of the application has a runtime directory of its own, it
/// is in the part that all of them share: `app/<application id>`.
pub fn control_dir(
    explicit: Option<OsString>,
    runtime: Option<OsString>,
    flatpak_id: Option<OsString>,
    cache: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let absolute =
        |value: Option<OsString>| value.map(PathBuf::from).filter(|path| path.is_absolute());
    if let Some(directory) = absolute(explicit) {
        return Some(directory);
    }
    if let Some(runtime) = absolute(runtime) {
        let shared = match flatpak_id.filter(|id| !id.is_empty()) {
            Some(id) => runtime.join("app").join(id),
            None => runtime,
        };
        return Some(shared.join("bitter-browser"));
    }
    absolute(cache)
        .or_else(|| absolute(home).map(|home| home.join(".cache")))
        .map(|cache| cache.join("bitter-browser").join("run"))
}

/// The directory below the control directory of a window the person let
/// a program control: a browser that was not started with automation.
pub const ATTACHED_DIR: &str = "attached";
/// The file in it that says the person refused the last request.
pub const REFUSED_NAME: &str = "refused";
/// The file in the control directory where a person's browser puts the
/// sign-ins they agreed to share with the `Agent` profile, for its
/// owner only, until `bitter-cli agent sign-ins` takes it.
pub const SIGN_INS_NAME: &str = "shared-sign-ins.json";
/// The file in the control directory that says the person refused to
/// share their sign-ins.
pub const SIGN_INS_REFUSED_NAME: &str = "shared-sign-ins.refused";

/// The directory below the control directory that holds one directory
/// per named session.
pub const SESSIONS_DIR: &str = "sessions";

/// Whether a session may have this name: 1 to 32 letters, digits, `-`
/// and `_`. It becomes a directory name and part of a profile name.
pub fn valid_session_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The control directory of a named session.
pub fn session_dir(base: &Path, name: &str) -> PathBuf {
    base.join(SESSIONS_DIR).join(name)
}

/// The names of the sessions that have a control directory, sorted.
pub fn session_names(base: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(base.join(SESSIONS_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| valid_session_name(name))
        .collect();
    names.sort();
    names
}

/// The runtime directory of this user when the environment does not
/// name it: `<base>/<user id>`, if it is a directory of this user alone.
///
/// Programs that start an MCP server often give it a short list of
/// environment variables without `XDG_RUNTIME_DIR`. Without this, such a
/// server would look for the browser in the cache directory, and never
/// find one that was started from a terminal.
pub fn user_runtime_dir(base: &Path) -> Option<OsString> {
    use std::os::unix::fs::MetadataExt;
    let user = std::fs::metadata("/proc/self").ok()?.uid();
    let directory = base.join(user.to_string());
    let info = std::fs::metadata(&directory).ok()?;
    (info.is_dir() && info.uid() == user && info.mode() & 0o077 == 0)
        .then(|| directory.into_os_string())
}

/// The control directory of this process's environment.
pub fn control_dir_from_environment() -> Option<PathBuf> {
    control_dir(
        std::env::var_os(DIRECTORY_ENV),
        std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|runtime| !runtime.is_empty())
            .or_else(|| user_runtime_dir(Path::new("/run/user"))),
        std::env::var_os("FLATPAK_ID"),
        std::env::var_os("XDG_CACHE_HOME"),
        std::env::var_os("HOME"),
    )
}

/// Creates the control directory for its owner only. A directory that
/// others can enter is refused: the token inside it is the key to the
/// browser.
/// The longest path a Unix socket address holds (`sun_path` less its
/// final zero byte).
pub const MAX_SOCKET_PATH: usize = 107;

/// A path to reach a Unix socket by, for `bind` and `connect`: the path
/// itself when it fits in a socket address, else the same file through
/// `/proc/self/fd/N`, where N is the socket's directory opened by this
/// process. Keep the returned directory open while the path is used.
pub fn socket_address(socket: &Path) -> std::io::Result<(PathBuf, Option<std::fs::File>)> {
    if socket.as_os_str().len() <= MAX_SOCKET_PATH {
        return Ok((socket.to_owned(), None));
    }
    let (Some(directory), Some(name)) = (socket.parent(), socket.file_name()) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a socket path needs a directory and a name",
        ));
    };
    let folder = std::fs::File::open(directory)?;
    let short = Path::new(&format!(
        "/proc/self/fd/{}",
        std::os::fd::AsRawFd::as_raw_fd(&folder)
    ))
    .join(name);
    if short.as_os_str().len() > MAX_SOCKET_PATH || !short.parent().is_some_and(Path::is_dir) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "{} is longer than the {MAX_SOCKET_PATH} bytes a socket address holds, and \
                 /proc is not there to shorten it",
                socket.display()
            ),
        ));
    }
    Ok((short, Some(folder)))
}

/// Connects to a Unix socket, also one whose path is too long for a socket
/// address.
pub fn connect_socket(socket: &Path) -> std::io::Result<std::os::unix::net::UnixStream> {
    let (address, _folder) = socket_address(socket)?;
    std::os::unix::net::UnixStream::connect(address)
}

pub fn prepare_dir(directory: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    let mode = std::fs::metadata(directory)?.permissions().mode();
    if mode & 0o077 != 0 {
        std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// A new random token: 64 hexadecimal digits.
pub fn new_token() -> std::io::Result<String> {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Writes the token for its owner only, replacing an earlier one.
pub fn write_token(directory: &Path, token: &str) -> std::io::Result<()> {
    let path = directory.join(TOKEN_NAME);
    // A leftover file may have other permissions: start from a new one.
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(token.as_bytes())
}

/// Reads the token a browser wrote.
pub fn read_token(directory: &Path) -> std::io::Result<String> {
    Ok(std::fs::read_to_string(directory.join(TOKEN_NAME))?
        .trim()
        .to_owned())
}

/// Compares two tokens without stopping at the first difference.
pub fn same_token(expected: &str, given: &str) -> bool {
    let (expected, given) = (expected.as_bytes(), given.as_bytes());
    let mut difference = expected.len() ^ given.len();
    for (index, byte) in given.iter().enumerate() {
        difference |= usize::from(byte ^ expected.get(index).copied().unwrap_or(0));
    }
    difference == 0 && !expected.is_empty()
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_socket_with_a_long_path_is_reached_through_its_directory() {
        let root = tempfile::tempdir().unwrap();
        let short = root.path().join("s.sock");
        assert_eq!(socket_address(&short).unwrap().0, short);
        let directory = root.path().join("x".repeat(MAX_SOCKET_PATH));
        std::fs::create_dir(&directory).unwrap();
        let socket = directory.join("agent.sock");
        let (address, folder) = socket_address(&socket).unwrap();
        assert!(folder.is_some());
        assert!(
            address.as_os_str().len() <= MAX_SOCKET_PATH,
            "{}",
            address.display()
        );
        let listener = std::os::unix::net::UnixListener::bind(&address).unwrap();
        // The socket is made where its long path says.
        assert!(socket.exists());
        let mut client = connect_socket(&socket).unwrap();
        let (mut accepted, _) = listener.accept().unwrap();
        client.write_all(b"hi").unwrap();
        let mut got = [0u8; 2];
        accepted.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"hi");
    }

    use super::*;

    fn os(text: &str) -> Option<OsString> {
        Some(OsString::from(text))
    }

    #[test]
    fn the_runtime_directory_is_found_without_the_environment() {
        use std::os::unix::fs::MetadataExt;
        let user = std::fs::metadata("/proc/self").unwrap().uid().to_string();
        let base = tempfile::tempdir().unwrap();
        assert_eq!(user_runtime_dir(base.path()), None);
        // One that others can enter is not trusted with the token.
        let directory = base.path().join(&user);
        std::fs::create_dir(&directory).unwrap();
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(user_runtime_dir(base.path()), None);
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            user_runtime_dir(base.path()),
            Some(directory.clone().into_os_string())
        );
        // A file of that name is not a directory.
        std::fs::remove_dir(&directory).unwrap();
        std::fs::write(&directory, "").unwrap();
        assert_eq!(user_runtime_dir(base.path()), None);
    }

    #[test]
    fn sessions_have_safe_names_and_their_own_directories() {
        for name in ["shop", "a", "Work_2-b", &"x".repeat(32)] {
            assert!(valid_session_name(name), "{name}");
        }
        for name in ["", "a b", "a/b", "..", "é", &"x".repeat(33)] {
            assert!(!valid_session_name(name), "{name}");
        }
        let base = tempfile::tempdir().unwrap();
        assert_eq!(session_names(base.path()), Vec::<String>::new());
        assert_eq!(
            session_dir(base.path(), "shop"),
            base.path().join("sessions/shop")
        );
        for name in ["b", "a", "not a name"] {
            std::fs::create_dir_all(base.path().join(SESSIONS_DIR).join(name)).unwrap();
        }
        std::fs::write(base.path().join(SESSIONS_DIR).join("file"), "").unwrap();
        assert_eq!(session_names(base.path()), ["a", "b"]);
    }

    #[test]
    fn the_control_directory_follows_the_environment() {
        assert_eq!(
            control_dir(os("/x/agent"), os("/run/user/1"), None, os("/c"), os("/h")),
            Some(PathBuf::from("/x/agent"))
        );
        assert_eq!(
            control_dir(None, os("/run/user/1"), None, os("/c"), os("/h")),
            Some(PathBuf::from("/run/user/1/bitter-browser"))
        );
        // Inside Flatpak, the part of the runtime directory that every
        // start of the application shares.
        assert_eq!(
            control_dir(None, os("/run/user/1"), os("org.example.App"), None, None),
            Some(PathBuf::from(
                "/run/user/1/app/org.example.App/bitter-browser"
            ))
        );
        assert_eq!(
            control_dir(None, os("/run/user/1"), os(""), None, None),
            Some(PathBuf::from("/run/user/1/bitter-browser"))
        );
        assert_eq!(
            control_dir(None, None, None, os("/c"), os("/h")),
            Some(PathBuf::from("/c/bitter-browser/run"))
        );
        assert_eq!(
            control_dir(None, None, None, None, os("/h")),
            Some(PathBuf::from("/h/.cache/bitter-browser/run"))
        );
        // Relative values are not trusted.
        assert_eq!(
            control_dir(os("agent"), os("run"), None, os("cache"), os("/h")),
            Some(PathBuf::from("/h/.cache/bitter-browser/run"))
        );
        assert_eq!(control_dir(None, None, None, None, None), None);
        assert!(control_dir_from_environment().is_some());
    }

    #[test]
    fn the_directory_and_the_token_are_for_the_owner_only() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("a").join("control");
        prepare_dir(&directory).unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&directory), 0o700);
        // A directory left open by something else is closed again.
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755)).unwrap();
        prepare_dir(&directory).unwrap();
        assert_eq!(mode(&directory), 0o700);

        let token = new_token().unwrap();
        assert_eq!(token.len(), 64);
        assert!(token.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(token, new_token().unwrap());
        write_token(&directory, &token).unwrap();
        assert_eq!(mode(&directory.join(TOKEN_NAME)), 0o600);
        assert_eq!(read_token(&directory).unwrap(), token);
        // A second session replaces the token.
        write_token(&directory, "other").unwrap();
        assert_eq!(read_token(&directory).unwrap(), "other");
        assert!(read_token(root.path()).is_err());
        assert!(write_token(&root.path().join("missing"), "x").is_err());
    }

    #[test]
    fn tokens_match_only_when_equal_and_not_empty() {
        assert!(same_token("abc", "abc"));
        assert!(!same_token("abc", "abd"));
        assert!(!same_token("abc", "ab"));
        assert!(!same_token("abc", "abcd"));
        assert!(!same_token("", ""));
        assert!(!same_token("abc", ""));
    }
}
