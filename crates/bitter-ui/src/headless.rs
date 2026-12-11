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

use std::io::{BufRead, BufReader};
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
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        for path in &self.leftovers {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(path);
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
    }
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

/// Starts `program` as an X server on a free display number and returns
/// it with the display's name, such as `:42`.
pub fn start(program: &str, scale: u32) -> Result<(Display, String), StartError> {
    let mut command = Command::new(program);
    command
        // The server writes its display number to this descriptor when it
        // is ready.
        .args([
            "-displayfd",
            "1",
            "-screen",
            "0",
            &screen(scale),
            "-nolisten",
            "tcp",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    stop_with_the_browser(&mut command);
    let mut child = spawn(&mut command).map_err(|error| {
        let message = format!(
            "Headless mode needs the Xvfb display server, and {program} could not be started: \
             {error}. Install the package xorg-server-xvfb (Arch), xvfb (Debian, Ubuntu) or \
             xorg-x11-server-Xvfb (Fedora)."
        );
        if error.kind() == std::io::ErrorKind::NotFound {
            StartError::Missing(message)
        } else {
            StartError::Failed(message)
        }
    })?;
    let output = child.stdout.take().expect("the output is piped");
    let mut line = String::new();
    let read = BufReader::new(output).read_line(&mut line);
    let mut display = Display {
        child,
        leftovers: Vec::new(),
    };
    let number = line.trim();
    if read.is_err() || number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        let status = display
            .child
            .try_wait()
            .ok()
            .flatten()
            .map(|status| format!(" ({status})"))
            .unwrap_or_default();
        return Err(StartError::Failed(format!(
            "The display server {program} did not start{status}."
        )));
    }
    Ok((display, format!(":{number}")))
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

    #[test]
    fn the_display_server_reports_its_number_and_stops_with_its_owner() {
        let folder = tempfile::tempdir().unwrap();
        let marker = folder.path().join("arguments");
        let server = script(
            folder.path(),
            &format!("echo \"$@\" > {}\necho 42\nexec sleep 30", marker.display()),
        );
        let (display, name) = start(&server, 1).unwrap();
        assert_eq!(name, ":42");
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap().trim(),
            "-displayfd 1 -screen 0 1440x900x24 -nolisten tcp"
        );
        assert_eq!(screen(2), "2880x1800x24");
        let pid = display.child.id();
        drop(display);
        assert!(!std::path::Path::new(&format!("/proc/{pid}/stat")).exists());
    }

    #[test]
    fn a_missing_or_failing_display_server_is_explained() {
        let error = start("/nonexistent/Xvfb", 1).err().unwrap();
        assert!(matches!(&error, StartError::Missing(_)), "{error:?}");
        let error = error.into_message();
        assert!(error.contains("xorg-server-xvfb"), "{error}");
        let folder = tempfile::tempdir().unwrap();
        for body in ["exit 1", "echo nonsense\nexit 1"] {
            let error = start(&script(folder.path(), body), 1).err().unwrap();
            assert!(matches!(&error, StartError::Failed(_)), "{error:?}");
            let message = error.into_message();
            assert!(message.contains("did not start"), "{message}");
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
