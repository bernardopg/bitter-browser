mod app;
mod automation;
mod chrome;
mod command_palette;
mod commands;
mod content_blocking;
mod default_browser;
mod dialogs;
mod downloads;
mod find_bar;
mod headless;
mod https_only;
mod inspect;
mod internal_pages;
mod keyring;
mod navigation;
mod preferences;
mod profile_gate;
mod profile_session;
mod profiles_dialog;
mod session_writer;
mod sidebar;
mod style;
mod suggestion_worker;
#[cfg(test)]
mod test_support;
mod toolbar;
mod webview;
mod window;

use app::BitterApp;

fn main() -> gtk4::glib::ExitCode {
    tracing_subscriber::fmt::init();

    // The time zone of an automated browser, before anything reads the
    // clock: the web processes take it from the environment.
    if let Some(zone) = automation_time_zone(std::env::args()) {
        // SAFETY: the process has one thread here.
        unsafe { std::env::set_var("TZ", zone) };
    }

    // Before GTK looks for a display.
    let _display = if std::env::args().any(|argument| argument == "--headless") {
        match headless::enter() {
            Ok(display) => Some(display),
            Err(reason) => {
                eprintln!("bitter-ui: {reason}");
                return gtk4::glib::ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    let app = BitterApp::new();
    app.run()
}

/// The time zone asked for with `--automation-timezone`, when the browser
/// is automated and the name is one the system can take.
fn automation_time_zone(args: impl Iterator<Item = String>) -> Option<String> {
    let args: Vec<String> = args.collect();
    if !args.iter().any(|argument| argument == "--automation") {
        return None;
    }
    let zone = args.iter().enumerate().find_map(|(index, argument)| {
        match argument.strip_prefix("--automation-timezone") {
            Some("") => args.get(index + 1).cloned(),
            Some(rest) => rest.strip_prefix('=').map(str::to_owned),
            None => None,
        }
    })?;
    bitter_agent::protocol::valid_time_zone(&zone).then_some(zone)
}

#[cfg(test)]
mod tests {
    use super::automation_time_zone;

    #[test]
    fn the_time_zone_option_is_read_for_an_automated_browser_only() {
        let zone = |line: &str| automation_time_zone(line.split(' ').map(str::to_owned));
        assert_eq!(
            zone("bitter-ui --automation --automation-timezone America/Sao_Paulo").as_deref(),
            Some("America/Sao_Paulo")
        );
        assert_eq!(
            zone("bitter-ui --automation-timezone=UTC --automation").as_deref(),
            Some("UTC")
        );
        assert_eq!(zone("bitter-ui --automation-timezone UTC"), None);
        assert_eq!(
            zone("bitter-ui --automation --automation-timezone /etc/passwd"),
            None
        );
        assert_eq!(zone("bitter-ui --automation --automation-timezone"), None);
        assert_eq!(zone("bitter-ui --automation"), None);
    }
}
