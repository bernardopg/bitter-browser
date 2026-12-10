//! Starts a browser with automation on when none is running.

use crate::client::{Client, ClientError};
use crate::paths::{self, DIRECTORY_ENV, LOG_NAME};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How to reach or start the browser.
#[derive(Clone, Debug)]
pub struct Launch<'a> {
    /// The `bitter-ui` binary.
    pub browser: &'a Path,
    /// The control directory.
    pub directory: &'a Path,
    /// Start without a window.
    pub headless: bool,
    /// The hosts the session is limited to, as the person wrote them.
    pub hosts: Option<&'a str>,
    /// The hosts no page of the session loads from, as the person wrote
    /// them.
    pub block_hosts: Option<&'a str>,
    /// The folder whose files a client may give to pages.
    pub uploads: Option<&'a str>,
    /// What the person grants the client, as they wrote it.
    pub allow: Option<&'a str>,
    /// The profile to drive, when the person granted that.
    pub profile: Option<&'a str>,
    /// The time zone pages are told, such as `America/Sao_Paulo`.
    pub timezone: Option<&'a str>,
    /// With `headless`: device pixels for each CSS pixel.
    pub scale: Option<u32>,
    /// The name of the session: it has its own profile and control
    /// directory.
    pub session: Option<&'a str>,
    /// Use a profile that is removed when the browser ends.
    pub temporary: bool,
    /// The process the browser ends with.
    pub owner: Option<u32>,
    /// Be the browser's only client while connected.
    pub exclusive: bool,
    /// The client context to work in ([`crate::scope`]); none for the
    /// whole browser.
    pub context: Option<&'a str>,
    /// How long a started browser may take to answer.
    pub wait: Duration,
    /// The name this client gives itself.
    pub client: &'a str,
}

/// What a browser says when another one has its profile open
/// (`bitter_core::paths::ProfileError::InUse`).
const PROFILE_IN_USE: &str = "This profile is already open.";

/// Connects to the running browser, or starts one and connects to it.
/// Returns the connection and whether a browser was started.
pub fn connect_or_start(launch: &Launch) -> Result<(Client, bool), ClientError> {
    match Client::connect_in(
        launch.directory,
        launch.client,
        launch.exclusive,
        launch.context,
    ) {
        Ok(client) => return Ok((client, false)),
        Err(ClientError::NotRunning(_)) => {}
        Err(other) => return Err(other),
    }
    let failed = |reason: String| ClientError::NotRunning(reason);
    paths::prepare_dir(launch.directory).map_err(|error| {
        failed(format!(
            "The control directory {} cannot be used: {error}",
            launch.directory.display()
        ))
    })?;
    let log_path = launch.directory.join(LOG_NAME);
    let mut command = Command::new(launch.browser);
    command.arg("--automation");
    if launch.headless {
        command.arg("--headless");
    }
    if let Some(hosts) = launch.hosts {
        command.arg("--automation-hosts").arg(hosts);
    }
    if let Some(hosts) = launch.block_hosts {
        command.arg("--automation-block-hosts").arg(hosts);
    }
    if let Some(uploads) = launch.uploads {
        command.arg("--automation-uploads").arg(uploads);
    }
    if let Some(allow) = launch.allow {
        command.arg("--automation-allow").arg(allow);
    }
    if let Some(profile) = launch.profile {
        command.arg("--profile").arg(profile);
    }
    if let Some(scale) = launch.scale.filter(|_| launch.headless) {
        command.arg("--automation-scale").arg(scale.to_string());
    }
    if let Some(timezone) = launch.timezone {
        command.arg("--automation-timezone").arg(timezone);
    }
    if let Some(session) = launch.session {
        command.arg("--automation-session").arg(session);
    }
    if launch.temporary {
        command.arg("--automation-temporary");
    }
    if let Some(owner) = launch.owner {
        command.arg("--automation-owner").arg(owner.to_string());
    }
    command
        .env(DIRECTORY_ENV, launch.directory)
        .stdin(Stdio::null())
        // Its own process group: Ctrl+C in the terminal that started it
        // stops this command, not the browser.
        .process_group(0);
    let spawn = |command: &mut Command| {
        let log = std::fs::File::create(&log_path).map_err(|error| {
            failed(format!("{} cannot be written: {error}", log_path.display()))
        })?;
        let output = log.try_clone().map_err(|error| {
            failed(format!("{} cannot be written: {error}", log_path.display()))
        })?;
        command.stdout(output).stderr(log).spawn().map_err(|error| {
            failed(format!(
                "The browser {} could not be started: {error}",
                launch.browser.display()
            ))
        })
    };
    let mut child = spawn(&mut command)?;

    let started = Instant::now();
    loop {
        match Client::connect_in(
            launch.directory,
            launch.client,
            launch.exclusive,
            launch.context,
        ) {
            Ok(client) => {
                // Collect the exit status when the browser ends, so it
                // does not stay as a defunct process of a long-lived
                // client such as the MCP server.
                std::thread::spawn(move || child.wait());
                return Ok((client, true));
            }
            Err(ClientError::NotRunning(_)) => {}
            Err(other) => return Err(other),
        }
        let exited = child.try_wait().ok().flatten();
        // A browser that was just told to quit may still hold the
        // profile: the new one finds it open and ends. Try again while
        // there is time for another start.
        if exited.is_some_and(|status| !status.success())
            && started.elapsed() + Duration::from_secs(1) < launch.wait
            && std::fs::read_to_string(&log_path).is_ok_and(|said| said.contains(PROFILE_IN_USE))
        {
            std::thread::sleep(Duration::from_millis(200));
            child = spawn(&mut command)?;
            continue;
        }
        if exited.is_some() || started.elapsed() >= launch.wait {
            let said = std::fs::read_to_string(&log_path).unwrap_or_default();
            let said = last_lines(&said, 5);
            let what = match exited {
                Some(status) => format!("The browser stopped while starting ({status})."),
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    format!(
                        "The browser did not accept automation within {} seconds.",
                        launch.wait.as_secs()
                    )
                }
            };
            return Err(failed(if said.is_empty() {
                what
            } else {
                format!("{what} It said:\n{said}")
            }));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::testing::FakeBrowser;
    use serde_json::Value;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn script(directory: &Path, body: &str) -> PathBuf {
        let path = directory.join("fake-browser");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn launch<'a>(browser: &'a Path, directory: &'a Path, wait: u64) -> Launch<'a> {
        Launch {
            browser,
            directory,
            headless: true,
            hosts: Some("example.org"),
            block_hosts: Some("ads.example.org"),
            uploads: Some("/srv/files"),
            allow: Some("all"),
            profile: Some("Work"),
            timezone: Some("UTC"),
            scale: Some(2),
            session: Some("shop"),
            temporary: true,
            owner: Some(42),
            exclusive: false,
            context: None,
            wait: Duration::from_millis(wait),
            client: "test",
        }
    }

    #[test]
    fn a_running_browser_is_used_as_it_is() {
        let browser = FakeBrowser::start(|_, _| Ok(Value::Null));
        let (_client, started) =
            connect_or_start(&launch(Path::new("/nonexistent"), browser.path(), 100)).unwrap();
        assert!(!started);
    }

    #[test]
    fn a_browser_is_started_with_automation_and_waited_for() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        // The stand-in records how it was started, then stays alive.
        let binary = script(
            root.path(),
            "echo \"$@ $BITTER_AGENT_DIR\" > \"$BITTER_AGENT_DIR/started\"\nexec sleep 5",
        );
        let marker = directory.join("started");
        let control = directory.clone();
        let fake = std::thread::spawn(move || {
            while !marker.exists() {
                std::thread::sleep(Duration::from_millis(10));
            }
            FakeBrowser::start_in(&control, |_, _| Ok(Value::Null))
        });
        let (mut client, started) = connect_or_start(&launch(&binary, &directory, 10_000)).unwrap();
        assert!(started);
        assert!(client.call("tabs.list", Value::Null).is_ok());
        assert_eq!(
            std::fs::read_to_string(directory.join("started"))
                .unwrap()
                .trim(),
            format!(
                "--automation --headless --automation-hosts example.org --automation-block-hosts ads.example.org --automation-uploads /srv/files --automation-allow all --profile Work --automation-scale 2 --automation-timezone UTC --automation-session shop --automation-temporary --automation-owner 42 {}",
                directory.display()
            )
        );
        drop(fake.join().unwrap());
    }

    #[test]
    fn a_browser_that_does_not_come_up_is_explained() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        let failing = script(
            root.path(),
            "echo 'one' >&2\necho 'No display.' >&2\nexit 3",
        );
        let error = connect_or_start(&launch(&failing, &directory, 5_000)).unwrap_err();
        let text = error.to_string();
        assert!(matches!(error, ClientError::NotRunning(_)));
        assert!(text.contains("stopped while starting"), "{text}");
        assert!(text.ends_with("one\nNo display."), "{text}");

        let silent = script(root.path(), "exec sleep 30");
        let text = connect_or_start(&launch(&silent, &directory, 300))
            .unwrap_err()
            .to_string();
        assert_eq!(
            text,
            "The browser did not accept automation within 0 seconds."
        );

        let text = connect_or_start(&launch(
            Path::new("/nonexistent/bitter-ui"),
            &directory,
            300,
        ))
        .unwrap_err()
        .to_string();
        assert!(text.contains("could not be started"), "{text}");

        // A control directory that cannot be made.
        let file = root.path().join("file");
        std::fs::write(&file, "").unwrap();
        let text = connect_or_start(&launch(&silent, &file.join("control"), 300))
            .unwrap_err()
            .to_string();
        assert!(text.contains("cannot be used"), "{text}");
    }

    #[test]
    fn a_profile_still_held_by_a_closing_browser_is_waited_for() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        // The first start finds the profile open, as when the browser
        // before is still closing; the second one comes up.
        let binary = script(
            root.path(),
            "if [ ! -e \"$BITTER_AGENT_DIR/tried\" ]; then : > \"$BITTER_AGENT_DIR/tried\"; \
             echo 'bitter-ui: Browser profile unavailable: This profile is already open. Close \
             the other Bitter Browser instance and try again.' >&2; exit 1; fi\n\
             : > \"$BITTER_AGENT_DIR/started\"\nexec sleep 5",
        );
        let marker = directory.join("started");
        let control = directory.clone();
        let fake = std::thread::spawn(move || {
            while !marker.exists() {
                std::thread::sleep(Duration::from_millis(10));
            }
            FakeBrowser::start_in(&control, |_, _| Ok(Value::Null))
        });
        let (_, started) = connect_or_start(&launch(&binary, &directory, 10_000)).unwrap();
        assert!(started);
        drop(fake.join().unwrap());

        // Without time left, the reason is told.
        let held = script(
            root.path(),
            "echo 'bitter-ui: This profile is already open.' >&2; exit 1",
        );
        let text = connect_or_start(&launch(&held, &root.path().join("other"), 300))
            .unwrap_err()
            .to_string();
        assert!(text.contains("already open"), "{text}");
    }

    #[test]
    fn the_last_lines_skip_blank_ones() {
        assert_eq!(last_lines("a\n\nb\nc\n", 2), "b\nc");
        assert_eq!(last_lines("", 2), "");
    }
}
