//! Headless mode: the browser on a display of its own that nobody sees.
//!
//! GTK and WebKitGTK need a display server. In headless mode the browser
//! starts a private one and connects to it, so it also runs where there
//! is no display at all: a container, a CI runner, a remote shell.
//!
//! The first choice is an X server without a screen (Xvfb): pages get a
//! screen of a known size and real pointer and key input. Where Xvfb is
//! not installed, such as inside the Flatpak package, the browser uses
//! GTK's own Broadway display daemon, which is part of GTK 4. Broadway
//! draws for web clients that nobody connects here; its window has the
//! size GTK gives it, and input is made by script.

use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The size of the screen the pages are drawn on, in pixels at a scale
/// of 1.
const SCREEN: (u32, u32) = (1440, 900);
/// The largest device scale a headless display has.
pub const MAX_SCALE: u32 = 3;

/// The screen of the X server for a scale: larger by it, so the window has
/// the same size in CSS pixels.
fn screen(scale: u32) -> String {
    format!("{}x{}x24", SCREEN.0 * scale, SCREEN.1 * scale)
}

/// The private display server. Dropping it stops the server.
pub struct Display {
    child: Child,
    /// What the server left behind and does not remove itself.
    leftovers: Vec<PathBuf>,
    /// The file with the cookie a client needs to connect, for an X
    /// server.
    authority: Option<PathBuf>,
}

impl Drop for Display {
    fn drop(&mut self) {
        stop(&mut self.child);
        for path in &self.leftovers {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(path);
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// How long a display server may take to stop before it is killed.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// Stops a display server. It gets `SIGTERM` first: an X server then
/// removes its lock file and socket, which `SIGKILL` would leave behind,
/// keeping the display number taken.
fn stop(child: &mut Child) {
    if matches!(child.try_wait(), Ok(None)) {
        if let Ok(pid) = libc::pid_t::try_from(child.id()) {
            // SAFETY: the child has not been waited for, so its process
            // ID still names it.
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
        let started = Instant::now();
        while matches!(child.try_wait(), Ok(None)) && started.elapsed() < STOP_WAIT {
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
    }
    let _ = child.wait();
}

/// Why a display server did not start.
#[derive(Debug, PartialEq, Eq)]
pub enum StartError {
    /// The program is not installed.
    Missing(String),
    /// It is installed and did not come up.
    Failed(String),
}

#[cfg(test)]
impl StartError {
    fn into_message(self) -> String {
        match self {
            Self::Missing(message) | Self::Failed(message) => message,
        }
    }
}

/// Makes the kernel stop the server when the browser dies, also when the
/// browser is killed and cannot clean up.
fn stop_with_the_browser(command: &mut Command) {
    // SAFETY: `prctl` is async-signal-safe and touches no memory of this
    // process.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
}

/// The display numbers headless mode tries, in order. Low numbers belong
/// to desktops: `:0` is often a desktop's Xwayland, which holds no lock
/// file.
const DISPLAYS: std::ops::RangeInclusive<u32> = 99..=599;
/// How long an X server may take to accept connections.
const XVFB_WAIT: Duration = Duration::from_secs(30);

/// Where X servers keep their lock files (`.X<n>-lock`) and sockets
/// (`X<n>`). Xvfb has both built in; tests use directories of their own.
struct XDirs {
    locks: PathBuf,
    sockets: PathBuf,
}

impl XDirs {
    fn system() -> Self {
        Self {
            locks: PathBuf::from("/tmp"),
            sockets: PathBuf::from("/tmp/.X11-unix"),
        }
    }

    /// The inodes of the sockets listening as display `number`, with a
    /// path or, as on Linux, in the abstract namespace.
    fn socket_inodes(&self, number: u32) -> Vec<String> {
        let path = self.sockets.join(format!("X{number}"));
        let path = path.to_string_lossy();
        let in_the_abstract = format!("@{path}");
        let Ok(table) = std::fs::read_to_string("/proc/net/unix") else {
            return Vec::new();
        };
        table
            .lines()
            .skip(1)
            .filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let name = *fields.get(7)?;
                (name == path || name == in_the_abstract).then(|| fields[6].to_owned())
            })
            .collect()
    }

    /// Whether another server has display `number`: it has a lock file,
    /// or a socket without one, as Xwayland and `Xvfb -displayfd` take.
    fn taken(&self, number: u32) -> bool {
        std::fs::symlink_metadata(self.locks.join(format!(".X{number}-lock"))).is_ok()
            || !self.socket_inodes(number).is_empty()
    }

    /// Whether process `pid` itself listens as display `number`. A server
    /// that lost the number to another one can still run for a moment
    /// while the winner listens, so only the server's own socket counts.
    fn listening(&self, pid: u32, number: u32) -> bool {
        let inodes = self.socket_inodes(number);
        if inodes.is_empty() {
            return false;
        }
        let Ok(descriptors) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            return false;
        };
        descriptors.flatten().any(|descriptor| {
            std::fs::read_link(descriptor.path()).is_ok_and(|link| {
                inodes
                    .iter()
                    .any(|inode| link.as_os_str() == format!("socket:[{inode}]").as_str())
            })
        })
    }
}

/// Makes a new directory of the user alone in the temporary directory.
fn private_dir(prefix: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut template = std::env::temp_dir()
        .join(format!("{prefix}XXXXXX"))
        .into_os_string()
        .into_vec();
    template.push(0);
    // SAFETY: the template ends with a NUL, and `mkdtemp` only replaces
    // the six X before it.
    if unsafe { libc::mkdtemp(template.as_mut_ptr().cast()) }.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    template.pop();
    Ok(PathBuf::from(std::ffi::OsString::from_vec(template)))
}

/// An X authority file entry that gives `cookie` for any display of any
/// host. The server reads every cookie of its file, whatever it names, so
/// one file serves the server and its clients.
fn authority_entry(cookie: &[u8]) -> Vec<u8> {
    // FamilyWild (any address), then an empty address and display number.
    let mut entry = vec![0xff, 0xff];
    for field in [&b""[..], b"", b"MIT-MAGIC-COOKIE-1", cookie] {
        let length = u16::try_from(field.len()).expect("a short field");
        entry.extend(length.to_be_bytes());
        entry.extend(field);
    }
    entry
}

/// Writes a new random cookie to `path`, readable by the user alone.
fn write_authority(path: &Path) -> std::io::Result<()> {
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    let mut cookie = [0; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut cookie)?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(&authority_entry(&cookie))
}

/// The last line an X server wrote, to say why it did not start.
fn last_line(log: &Path) -> String {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(|line| format!(" {line}"))
        .unwrap_or_default()
}

/// Starts `program` as an X server on a free display number and returns
/// it with the display's name, such as `:99`.
///
/// The numbers are tried from `:99` up. A number with a lock file or a
/// listening socket is skipped, and the server's own lock file, which it
/// takes atomically, decides between browsers that start at the same
/// moment: the one that loses exits, and the next number is tried. The
/// server accepts only clients with a new cookie of its own.
/// `-displayfd` is not used: it turns the lock file off, and the server
/// then takes the first number without an abstract socket, such as a
/// desktop's Xwayland on `:0`, replacing that display's socket and
/// deleting it at exit.
pub fn start(program: &str, scale: u32) -> Result<(Display, String), StartError> {
    start_on(program, scale, &XDirs::system())
}

fn start_on(program: &str, scale: u32, dirs: &XDirs) -> Result<(Display, String), StartError> {
    let private = private_dir("bitter-browser-x11-").map_err(|error| {
        StartError::Failed(format!(
            "No private directory for the display could be made: {error}"
        ))
    })?;
    let result = start_in(program, scale, dirs, &private);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&private);
    }
    result
}

fn start_in(
    program: &str,
    scale: u32,
    dirs: &XDirs,
    private: &Path,
) -> Result<(Display, String), StartError> {
    let authority = private.join("Xauthority");
    write_authority(&authority).map_err(|error| {
        StartError::Failed(format!(
            "The display's cookie could not be written to {}: {error}",
            authority.display()
        ))
    })?;
    let log = private.join("xvfb.log");
    for number in DISPLAYS {
        if dirs.taken(number) {
            continue;
        }
        let output = std::fs::File::create(&log).map_err(|error| {
            StartError::Failed(format!("{} cannot be made: {error}", log.display()))
        })?;
        let mut command = Command::new(program);
        command
            .arg(format!(":{number}"))
            .args(["-screen", "0", &screen(scale), "-nolisten", "tcp", "-auth"])
            .arg(&authority)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(output);
        stop_with_the_browser(&mut command);
        let mut child = spawn(&mut command).map_err(|error| {
            let message = format!(
                "Headless mode needs the Xvfb display server, and {program} could not be \
                 started: {error}. Install the package xorg-server-xvfb (Arch), xvfb (Debian, \
                 Ubuntu) or xorg-x11-server-Xvfb (Fedora)."
            );
            if error.kind() == std::io::ErrorKind::NotFound {
                StartError::Missing(message)
            } else {
                StartError::Failed(message)
            }
        })?;
        let started = Instant::now();
        let exited = loop {
            match child.try_wait() {
                Ok(None) => {}
                Ok(Some(status)) => break Some(status),
                Err(_) => break None,
            }
            if dirs.listening(child.id(), number) {
                let written = std::fs::read_to_string(&log).unwrap_or_default();
                if written.contains("Failed to establish all listening sockets") {
                    stop(&mut child);
                    break None;
                }
                let display = Display {
                    child,
                    leftovers: vec![private.to_owned()],
                    authority: Some(authority),
                };
                return Ok((display, format!(":{number}")));
            }
            if started.elapsed() >= XVFB_WAIT {
                stop(&mut child);
                return Err(StartError::Failed(format!(
                    "The display server {program} did not start: it did not listen as :{number} \
                     within {} seconds.",
                    XVFB_WAIT.as_secs()
                )));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let written = std::fs::read_to_string(&log).unwrap_or_default();
        // Another server took the number first: try the next one.
        if written.contains("already active") || written.contains("listening sockets") {
            continue;
        }
        let status = exited
            .map(|status| format!(" ({status})"))
            .unwrap_or_default();
        return Err(StartError::Failed(format!(
            "The display server {program} did not start{status}.{}",
            last_line(&log)
        )));
    }
    Err(StartError::Failed(format!(
        "No X display between :{} and :{} is free.",
        DISPLAYS.start(),
        DISPLAYS.end()
    )))
}

/// The directory in which GTK and the Broadway daemon meet: the runtime
/// directory, or without one the cache directory, as GLib chooses.
fn broadway_dir() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute("XDG_RUNTIME_DIR")
        .or_else(|| absolute("XDG_CACHE_HOME"))
        .or_else(|| absolute("HOME").map(|home| home.join(".cache")))
}

/// How long the Broadway daemon may take to open its socket.
const BROADWAY_WAIT: Duration = Duration::from_secs(10);

/// Starts a program. A program that another process still holds open for
/// writing cannot run (`ETXTBSY`), for example a file written just before
/// while another thread starts a process that inherited the open file: the
/// start is tried again for a moment.
fn spawn(command: &mut Command) -> std::io::Result<std::process::Child> {
    let mut tries = 0;
    loop {
        match command.spawn() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            result => return result,
        }
    }
}

/// Starts `program` as a Broadway display daemon on a free display
/// number of `directory` and returns it with the display's name.
///
/// The daemon also serves web clients, which could see and use the
/// browser. That side is given a Unix socket in a directory of the user
/// alone instead of the TCP port it would otherwise open.
pub fn start_broadway(program: &str, directory: &Path) -> Result<(Display, String), StartError> {
    // The daemon of display N listens on `broadway<N + 1>.socket`.
    let socket = |number: u32| directory.join(format!("broadway{}.socket", number + 1));
    let number = (1..200)
        .find(|number| !socket(*number).exists())
        .ok_or_else(|| {
            StartError::Failed(format!(
                "No Broadway display is free in {}.",
                directory.display()
            ))
        })?;
    let private = directory.join(format!("bitter-browser-broadway-{}", std::process::id()));
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&private)
        .map_err(|error| {
            StartError::Failed(format!("{} cannot be made: {error}", private.display()))
        })?;
    let mut command = Command::new(program);
    command
        .arg("--unixsocket")
        .arg(private.join("web.sock"))
        .arg(format!(":{number}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    stop_with_the_browser(&mut command);
    let child = spawn(&mut command).map_err(|error| {
        let _ = std::fs::remove_dir_all(&private);
        let message = format!("{program} could not be started: {error}.");
        if error.kind() == std::io::ErrorKind::NotFound {
            StartError::Missing(message)
        } else {
            StartError::Failed(message)
        }
    })?;
    let mut display = Display {
        child,
        leftovers: vec![private, socket(number)],
        authority: None,
    };
    let started = Instant::now();
    while !socket(number).exists() {
        let exited = display.child.try_wait().ok().flatten();
        if exited.is_some() || started.elapsed() >= BROADWAY_WAIT {
            let status = exited
                .map(|status| format!(" ({status})"))
                .unwrap_or_default();
            return Err(StartError::Failed(format!(
                "The display daemon {program} did not start{status}."
            )));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok((display, format!(":{number}")))
}

/// Puts this process on a private display, drawn at `scale` device pixels
/// for each CSS pixel. Call it before GTK starts.
pub fn enter(scale: u32) -> Result<Display, String> {
    enter_with("Xvfb", "gtk4-broadwayd", scale)
}

fn enter_with(xvfb: &str, broadway: &str, scale: u32) -> Result<Display, String> {
    let scale = scale.clamp(1, MAX_SCALE);
    let display = match start(xvfb, scale) {
        Ok((display, name)) => {
            // SAFETY: the process has one thread here: nothing else reads
            // or writes the environment.
            unsafe {
                std::env::set_var("DISPLAY", name);
                if let Some(authority) = &display.authority {
                    std::env::set_var("XAUTHORITY", authority);
                }
                std::env::set_var("GDK_BACKEND", "x11");
                if scale > 1 {
                    // GTK draws the window, and the engine its pages, at
                    // this many device pixels for each CSS pixel.
                    std::env::set_var("GDK_SCALE", scale.to_string());
                }
                // No graphics card is behind this display.
                if std::env::var_os("GSK_RENDERER").is_none() {
                    std::env::set_var("GSK_RENDERER", "cairo");
                }
            }
            display
        }
        Err(StartError::Failed(reason)) => return Err(reason),
        Err(StartError::Missing(no_xvfb)) => {
            let started = broadway_dir()
                .ok_or(StartError::Failed(
                    "There is no runtime or cache directory for a display.".to_owned(),
                ))
                .and_then(|directory| start_broadway(broadway, &directory));
            match started {
                Ok((display, name)) => {
                    tracing::info!(
                        "Xvfb is not installed: headless mode uses GTK's Broadway display, \
                         without real input and with a window size of its own."
                    );
                    // SAFETY: as above.
                    unsafe {
                        std::env::set_var("BROADWAY_DISPLAY", name);
                        std::env::set_var("GDK_BACKEND", "broadway");
                        std::env::remove_var("DISPLAY");
                    }
                    display
                }
                // Xvfb is the one to install: say that.
                Err(StartError::Missing(_)) => return Err(no_xvfb),
                Err(StartError::Failed(reason)) => {
                    return Err(format!(
                        "{no_xvfb} Without it, GTK's Broadway display was tried: {reason}"
                    ));
                }
            }
        }
    };
    // SAFETY: as above.
    unsafe {
        std::env::remove_var("WAYLAND_DISPLAY");
        // No assistive technology listens here.
        if std::env::var_os("GTK_A11Y").is_none() {
            std::env::set_var("GTK_A11Y", "none");
        }
    }
    Ok(display)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(directory: &std::path::Path, body: &str) -> String {
        let path = directory.join("fake-xvfb");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// Lock and socket directories of a test's own, as `/tmp` and
    /// `/tmp/.X11-unix` are for real X servers.
    fn test_dirs(folder: &Path) -> XDirs {
        let dirs = XDirs {
            locks: folder.join("locks"),
            sockets: folder.join("sockets"),
        };
        std::fs::create_dir(&dirs.locks).unwrap();
        std::fs::create_dir(&dirs.sockets).unwrap();
        dirs
    }

    /// A stand-in X server that records how it was started and listens on
    /// the socket of its display, as Xvfb does. `special` is shell code
    /// run first, with the display number in `$n`.
    fn fake_x_server(folder: &Path, dirs: &XDirs, marker: &Path, special: &str) -> String {
        script(
            folder,
            &format!(
                "echo \"$@\" >> {marker}\nn=${{1#:}}\n{special}\nexec python3 -c \
                 'import socket, sys, time\ns = socket.socket(socket.AF_UNIX)\n\
                 s.bind(sys.argv[1])\ns.listen()\ntime.sleep(30)' {sockets}/X$n",
                marker = marker.display(),
                sockets = dirs.sockets.display(),
            ),
        )
    }

    #[test]
    fn the_x_server_gets_a_number_its_lock_file_decides_and_a_cookie_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let dirs = test_dirs(folder.path());
        // :99 has a lock file, and :100 a server without one, as a
        // desktop's Xwayland on :0 has: neither is tried.
        std::fs::write(dirs.locks.join(".X99-lock"), "1\n").unwrap();
        let xwayland = std::os::unix::net::UnixListener::bind(dirs.sockets.join("X100")).unwrap();
        // Another server takes :101 first, and :102 cannot open all its
        // sockets: the next number is tried each time.
        let marker = folder.path().join("arguments");
        let server = fake_x_server(
            folder.path(),
            &dirs,
            &marker,
            "if [ $n = 101 ]; then echo 'Server is already active for display 101' >&2; exit 1; fi\n\
             if [ $n = 102 ]; then echo 'Failed to establish all listening sockets' >&2; fi",
        );
        let (display, name) = start_on(&server, 1, &dirs).unwrap();
        assert_eq!(name, ":103");
        let authority = display.authority.clone().unwrap();
        let arguments = std::fs::read_to_string(&marker).unwrap();
        assert!(!arguments.contains("displayfd"), "{arguments}");
        let starts: Vec<&str> = arguments.lines().collect();
        let expected = |number: u32| {
            format!(
                ":{number} -screen 0 1440x900x24 -nolisten tcp -auth {}",
                authority.display()
            )
        };
        assert_eq!(starts, [expected(101), expected(102), expected(103)]);
        assert_eq!(screen(2), "2880x1800x24");
        // The server listens as :103; the other server's socket is not its.
        let pid = display.child.id();
        assert!(dirs.listening(pid, 103));
        assert!(!dirs.listening(pid, 100));
        assert!(dirs.listening(std::process::id(), 100));
        // A new cookie, readable by the user alone, for any display.
        let entry = std::fs::read(&authority).unwrap();
        assert_eq!(entry.len(), 44);
        assert_eq!(entry[..8], [0xff, 0xff, 0, 0, 0, 0, 0, 18]);
        assert_eq!(&entry[8..26], b"MIT-MAGIC-COOKIE-1");
        assert_eq!(entry[26..28], [0, 16]);
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&authority), 0o600);
        let private = authority.parent().unwrap().to_owned();
        assert_eq!(mode(&private), 0o700);
        // Another start gets the next number and another cookie.
        let (other, other_name) = start_on(&server, 2, &dirs).unwrap();
        assert_eq!(other_name, ":104");
        let other_entry = std::fs::read(other.authority.as_ref().unwrap()).unwrap();
        assert_ne!(entry[28..], other_entry[28..]);
        drop(other);

        drop(display);
        assert!(!Path::new(&format!("/proc/{pid}/stat")).exists());
        assert!(!private.exists());
        // What others have stays.
        assert!(dirs.locks.join(".X99-lock").exists());
        assert!(dirs.listening(std::process::id(), 100));
        drop(xwayland);
    }

    #[test]
    fn a_real_xvfb_takes_its_lock_file_and_removes_it_when_it_stops() {
        let (display, name) = match start("Xvfb", 1) {
            Ok(started) => started,
            Err(StartError::Missing(_)) => {
                eprintln!("Xvfb is not installed: skipped");
                return;
            }
            Err(StartError::Failed(reason)) => panic!("{reason}"),
        };
        let number: u32 = name.trim_start_matches(':').parse().unwrap();
        assert!(DISPLAYS.contains(&number), "{name}");
        let lock = PathBuf::from(format!("/tmp/.X{number}-lock"));
        let pid = display.child.id();
        assert_eq!(
            std::fs::read_to_string(&lock).unwrap().trim(),
            pid.to_string()
        );
        assert!(XDirs::system().listening(pid, number));
        drop(display);
        // Stopped with SIGTERM, the server removed its lock file. Another
        // session may hold the number again by now, under another process.
        let holder = std::fs::read_to_string(&lock).unwrap_or_default();
        assert_ne!(holder.trim(), pid.to_string());
    }

    #[test]
    fn a_missing_or_failing_display_server_is_explained() {
        let error = start("/nonexistent/Xvfb", 1).err().unwrap();
        assert!(matches!(&error, StartError::Missing(_)), "{error:?}");
        let error = error.into_message();
        assert!(error.contains("xorg-server-xvfb"), "{error}");
        let folder = tempfile::tempdir().unwrap();
        let dirs = test_dirs(folder.path());
        for body in ["exit 1", "echo nonsense >&2\nexit 1"] {
            let error = start_on(&script(folder.path(), body), 1, &dirs)
                .err()
                .unwrap();
            assert!(matches!(&error, StartError::Failed(_)), "{error:?}");
            let message = error.into_message();
            assert!(
                message.contains("did not start (exit status: 1)."),
                "{message}"
            );
            if body.contains("nonsense") {
                assert!(message.ends_with(" nonsense"), "{message}");
            }
        }
    }

    #[test]
    fn the_broadway_daemon_gets_a_free_display_and_a_private_socket_for_web_clients() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = folder.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        // Display 1 is taken by someone else.
        std::fs::write(runtime.join("broadway2.socket"), "").unwrap();
        // The stand-in records how it was started and opens its socket,
        // as the daemon does: display N listens on socket N + 1.
        let marker = folder.path().join("arguments");
        let daemon = script(
            folder.path(),
            &format!(
                "echo \"$@\" > {}\nn=${{3#:}}\n: > {}/broadway$((n + 1)).socket\nexec sleep 30",
                marker.display(),
                runtime.display()
            ),
        );
        let (display, name) = start_broadway(&daemon, &runtime).unwrap();
        assert_eq!(name, ":2");
        let private = runtime.join(format!("bitter-browser-broadway-{}", std::process::id()));
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap().trim(),
            format!("--unixsocket {} :2", private.join("web.sock").display())
        );
        assert_eq!(
            std::fs::metadata(&private).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let pid = display.child.id();
        drop(display);
        assert!(!Path::new(&format!("/proc/{pid}/stat")).exists());
        // What the daemon left is removed; what others have stays.
        assert!(!private.exists());
        assert!(!runtime.join("broadway3.socket").exists());
        assert!(runtime.join("broadway2.socket").exists());

        assert!(matches!(
            start_broadway("/nonexistent/gtk4-broadwayd", &runtime),
            Err(StartError::Missing(_))
        ));
        assert!(!private.exists());
        let failing = script(folder.path(), "exit 3");
        let error = start_broadway(&failing, &runtime).err().unwrap();
        assert!(matches!(&error, StartError::Failed(_)), "{error:?}");
        let message = error.into_message();
        assert!(
            message.contains("did not start (exit status: 3)"),
            "{message}"
        );
        assert!(!private.exists());
    }

    #[test]
    fn without_any_display_server_the_one_to_install_is_named() {
        let error = enter_with("/nonexistent/Xvfb", "/nonexistent/gtk4-broadwayd", 1)
            .err()
            .unwrap();
        assert!(error.contains("xorg-server-xvfb"), "{error}");
        assert!(!error.contains("Broadway"), "{error}");
        // An Xvfb that is installed and fails is not replaced: its
        // failure is the thing to correct.
        let folder = tempfile::tempdir().unwrap();
        let failing = script(folder.path(), "exit 1");
        let error = enter_with(&failing, "/nonexistent/gtk4-broadwayd", 1)
            .err()
            .unwrap();
        assert!(error.contains("did not start"), "{error}");
    }
}
