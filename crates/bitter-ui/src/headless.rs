//! Headless mode: the browser on a display of its own that nobody sees.
//!
//! GTK and WebKitGTK need a display server. In headless mode the browser
//! starts a private X server without a screen (Xvfb) and connects to it,
//! so it also runs where there is no display at all: a container, a CI
//! runner, a remote shell.

use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

/// The size of the screen the pages are drawn on.
const SCREEN: &str = "1440x900x24";

/// The private display server. Dropping it stops the server.
pub struct Display {
    child: Child,
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts `program` as an X server on a free display number and returns
/// it with the display's name, such as `:42`.
pub fn start(program: &str) -> Result<(Display, String), String> {
    let mut command = Command::new(program);
    command
        // The server writes its display number to this descriptor when it
        // is ready.
        .args([
            "-displayfd",
            "1",
            "-screen",
            "0",
            SCREEN,
            "-nolisten",
            "tcp",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // SAFETY: `prctl` is async-signal-safe and touches no memory of this
    // process. It makes the kernel stop the server when the browser dies,
    // also when the browser is killed and cannot clean up.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(|error| {
        format!(
            "Headless mode needs the Xvfb display server, and {program} could not be started: \
             {error}. Install the package xorg-server-xvfb (Arch), xvfb (Debian, Ubuntu) or \
             xorg-x11-server-Xvfb (Fedora)."
        )
    })?;
    let output = child.stdout.take().expect("the output is piped");
    let mut line = String::new();
    let read = BufReader::new(output).read_line(&mut line);
    let mut display = Display { child };
    let number = line.trim();
    if read.is_err() || number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        let status = display
            .child
            .try_wait()
            .ok()
            .flatten()
            .map(|status| format!(" ({status})"))
            .unwrap_or_default();
        return Err(format!(
            "The display server {program} did not start{status}."
        ));
    }
    Ok((display, format!(":{number}")))
}

/// Puts this process on a private display. Call it before GTK starts.
pub fn enter() -> Result<Display, String> {
    let (display, name) = start("Xvfb")?;
    // SAFETY: the process has one thread here: nothing else reads or
    // writes the environment.
    unsafe {
        std::env::set_var("DISPLAY", name);
        std::env::set_var("GDK_BACKEND", "x11");
        std::env::remove_var("WAYLAND_DISPLAY");
        // No graphics card is behind this display.
        if std::env::var_os("GSK_RENDERER").is_none() {
            std::env::set_var("GSK_RENDERER", "cairo");
        }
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
        let (display, name) = start(&server).unwrap();
        assert_eq!(name, ":42");
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap().trim(),
            "-displayfd 1 -screen 0 1440x900x24 -nolisten tcp"
        );
        let pid = display.child.id();
        drop(display);
        assert!(!std::path::Path::new(&format!("/proc/{pid}/stat")).exists());
    }

    #[test]
    fn a_missing_or_failing_display_server_is_explained() {
        let error = start("/nonexistent/Xvfb").err().unwrap();
        assert!(error.contains("xorg-server-xvfb"), "{error}");
        let folder = tempfile::tempdir().unwrap();
        for body in ["exit 1", "echo nonsense\nexit 1"] {
            let error = start(&script(folder.path(), body)).err().unwrap();
            assert!(error.contains("did not start"), "{error}");
        }
    }
}
