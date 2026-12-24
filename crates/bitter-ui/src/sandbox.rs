//! What the browser does itself for the sandbox of its web processes.
//!
//! WebKitGTK confines every web process with bubblewrap; the browser never
//! turns that off (`docs/sandbox.md`). Three things are left to it:
//!
//! - WebKit reads variables of the environment that turn the sandbox off
//!   or loosen it. The browser drops them before WebKit starts, so a
//!   desktop file, a wrapper script or a leftover of a debugging session
//!   cannot make it run pages unconfined without anyone noticing.
//! - WebKit gives a web process the directory that holds GStreamer's
//!   registry, to write to. By default that is the whole cache directory
//!   of the account (`~/.cache`). The browser names a registry file in a
//!   directory of its own instead.
//! - Where bubblewrap cannot make a sandbox (no unprivileged user
//!   namespaces, a container that forbids them), WebKit ends the whole
//!   browser with a trap at its first page. The browser tries bubblewrap
//!   first and says why it cannot start.

use std::ffi::OsStr;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Variables WebKitGTK reads to turn its sandbox off or to give the web
/// processes more of the system. None of them is for a browser in use.
const LOOSENING: [&str; 2] = [
    "WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS",
    "WEBKIT_ENABLE_DEBUG_PERMISSIONS_IN_SANDBOX",
];

/// Makes the environment safe for the web processes, which inherit it.
/// Returns the variables that were set and are now gone, to be logged once
/// the log is ready.
///
/// # Safety
///
/// Changes the environment: call it at the start of `main`, while the
/// process has one thread.
pub unsafe fn prepare_environment() -> Vec<&'static str> {
    let dropped: Vec<&'static str> = LOOSENING
        .into_iter()
        .filter(|name| std::env::var_os(name).is_some())
        .collect();
    for name in &dropped {
        // SAFETY: the caller's promise.
        unsafe { std::env::remove_var(name) };
    }
    if std::env::var_os("GST_REGISTRY").is_none()
        && let Some(registry) = registry_file(&gtk4::glib::user_cache_dir())
    {
        // SAFETY: the caller's promise.
        unsafe { std::env::set_var("GST_REGISTRY", registry) };
    }
    dropped
}

/// GStreamer's registry file in a directory of the browser's own, made if
/// it is missing. WebKit lets the web processes write to the directory of
/// this file and to nothing else of the cache.
fn registry_file(cache: &Path) -> Option<PathBuf> {
    if !cache.is_absolute() {
        return None;
    }
    let directory = cache.join("bitter-browser").join("gstreamer-1.0");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)
        .ok()?;
    Some(directory.join(format!("registry.{}.bin", std::env::consts::ARCH)))
}

/// Whether bubblewrap can make a sandbox here, asked once per process.
/// `Err` holds what bubblewrap said.
pub fn preflight() -> Result<(), String> {
    static RESULT: OnceLock<Result<(), String>> = OnceLock::new();
    RESULT
        .get_or_init(|| {
            // Inside Flatpak WebKit asks the portal for a sandbox instead.
            if Path::new("/.flatpak-info").exists() {
                return Ok(());
            }
            // WebKit starts bubblewrap from a path fixed when it was
            // built. Where none is on the search path the browser cannot
            // know that path, and leaves the answer to WebKit.
            match find(
                "bwrap",
                std::env::var_os("PATH").as_deref().unwrap_or_default(),
            ) {
                Some(bubblewrap) => check(&bubblewrap),
                None => Ok(()),
            }
        })
        .clone()
}

/// The first executable called `name` in the directories of `path`.
fn find(name: &str, path: &OsStr) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(name))
        .find(|candidate| {
            candidate
                .metadata()
                .is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
        })
}

/// Asks bubblewrap for less than WebKit does for a web process: the
/// namespaces, a new `/proc` and a new `/dev`. If this fails, so does every
/// web process.
fn check(bubblewrap: &Path) -> Result<(), String> {
    let output = Command::new(bubblewrap)
        .args(["--unshare-uts", "--unshare-pid", "--unshare-net"])
        .args(["--ro-bind", "/", "/", "--proc", "/proc", "--dev", "/dev"])
        .arg("--")
        .arg(bubblewrap)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| {
            crate::i18n::tr("{program} could not be started: {error}")
                .replace("{program}", &bubblewrap.to_string_lossy())
                .replace("{error}", &error.to_string())
        })?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let said = said.trim();
    Err(if said.is_empty() {
        crate::i18n::tr("{program} ended with {status}")
            .replace("{program}", &bubblewrap.to_string_lossy())
            .replace("{status}", &output.status.to_string())
    } else {
        said.to_owned()
    })
}

/// What a person reads when `preflight` failed: the heading and the text.
pub fn explanation(reason: &str) -> (&'static str, String) {
    (
        crate::i18n::tr("Web pages cannot be confined on this system"),
        crate::i18n::tr("Bitter Browser runs every page in a sandbox made with bubblewrap, and does not run pages without it. bubblewrap could not make one:\n\n{reason}\n\nThis usually means that unprivileged user namespaces are turned off on this system, or that the browser runs in a container that forbids them.").replace("{reason}",reason),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// An executable script in `directory`.
    fn script(directory: &Path, name: &str, body: &str) -> PathBuf {
        let path = directory.join(name);
        crate::test_support::write_program(&path, &format!("#!/bin/sh\n{body}\n"));
        path
    }

    #[test]
    fn a_bubblewrap_that_refuses_is_reported_with_its_own_words() {
        let directory = tempfile::tempdir().unwrap();
        let refusing = script(
            directory.path(),
            "bwrap",
            "echo 'bwrap: No permissions to create a new namespace' >&2; exit 1",
        );
        assert_eq!(
            check(&refusing),
            Err("bwrap: No permissions to create a new namespace".to_owned())
        );
        let silent = script(directory.path(), "silent", "exit 3");
        let reason = check(&silent).unwrap_err();
        assert!(reason.contains("silent ended with"), "{reason}");
        let missing = check(&directory.path().join("nothing")).unwrap_err();
        assert!(missing.contains("could not be started"), "{missing}");

        let (heading, text) = explanation("bwrap: No permissions");
        assert_eq!(heading, "Web pages cannot be confined on this system");
        assert!(text.contains("bwrap: No permissions") && text.contains("user namespaces"));
    }

    #[test]
    fn a_bubblewrap_that_works_passes_and_gets_the_arguments_of_a_sandbox() {
        let directory = tempfile::tempdir().unwrap();
        let record = directory.path().join("arguments");
        let working = script(
            directory.path(),
            "bwrap",
            &format!("echo \"$@\" > '{}'", record.display()),
        );
        assert_eq!(check(&working), Ok(()));
        let arguments = std::fs::read_to_string(&record).unwrap();
        assert_eq!(
            arguments.trim(),
            format!(
                "--unshare-uts --unshare-pid --unshare-net --ro-bind / / --proc /proc --dev /dev -- {} --version",
                working.display()
            )
        );
    }

    #[test]
    fn bubblewrap_is_looked_for_in_absolute_directories_of_the_search_path() {
        let directory = tempfile::tempdir().unwrap();
        let empty = tempfile::tempdir().unwrap();
        let found = script(directory.path(), "bwrap", "exit 0");
        // Not executable, so not a program.
        std::fs::write(empty.path().join("bwrap"), "").unwrap();
        let path =
            std::env::join_paths([Path::new("relative"), empty.path(), directory.path()]).unwrap();
        assert_eq!(find("bwrap", &path), Some(found));
        assert_eq!(find("bwrap", OsStr::new("")), None);
        assert_eq!(find("bwrap", empty.path().as_os_str()), None);
    }

    #[test]
    fn the_registry_file_is_in_a_private_directory_of_the_browser() {
        let cache = tempfile::tempdir().unwrap();
        let file = registry_file(cache.path()).unwrap();
        let directory = cache.path().join("bitter-browser").join("gstreamer-1.0");
        assert_eq!(file.parent(), Some(directory.as_path()));
        assert!(
            file.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("registry.")
        );
        let mode = directory.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        // Again, with the directory there.
        assert_eq!(registry_file(cache.path()), Some(file));
        assert_eq!(registry_file(Path::new("relative/cache")), None);
    }
}
