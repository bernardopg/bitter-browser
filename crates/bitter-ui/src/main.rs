mod a11y;
mod app;
mod automation;
mod chrome;
mod command_palette;
mod commands;
mod content_blocking;
#[cfg(test)]
mod contrast;
mod default_browser;
mod dialogs;
mod downloads;
mod find_bar;
mod headless;
mod https_only;
mod i18n;
mod inspect;
mod internal_pages;
mod keyring;
mod legacy_cpu;
mod local_inspector;
mod navigation;
mod preferences;
mod profile_gate;
mod profile_session;
mod profiles_dialog;
mod renderer;
mod sandbox;
mod session_writer;
mod shortcut_editor;
mod sidebar;
mod style;
mod suggestion_worker;
#[cfg(test)]
mod test_support;
mod toolbar;
mod webview;
mod window;

use app::BitterApp;

/// When the process started, for the startup times in the log.
static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// Notes in the log how long after the start of the process a step of
/// the startup was done, so a slow first call of an automation client
/// can be traced to its step (`RUST_LOG=bitter_ui=debug`).
pub(crate) fn startup_step(step: &str) {
    let elapsed = STARTED.get_or_init(std::time::Instant::now).elapsed();
    tracing::debug!("Startup: {step} after {} ms", elapsed.as_millis());
}

/// The application ID: the desktop file, the icon and the window class.
pub const APP_ID: &str = "br.com.bebitterbebetter.browser.Bitter";

fn main() -> gtk4::glib::ExitCode {
    STARTED.get_or_init(std::time::Instant::now);
    // Before anything else: the web processes inherit the environment, and
    // it may only be changed while the process has one thread.
    // SAFETY: nothing has started a thread yet.
    let dropped = unsafe { sandbox::prepare_environment() };
    // SAFETY: no threads have started or read the WebKit options.
    unsafe { legacy_cpu::prepare() };
    if let Some(renderer) =
        renderer::default_for(std::path::Path::new("/sys"), |key| std::env::var_os(key))
    {
        // SAFETY: still single-threaded, before GTK chooses a renderer.
        unsafe { std::env::set_var("GSK_RENDERER", renderer) };
    }
    i18n::start();
    // SAFETY: still single threaded, before WebKit initializes.
    let _inspector_resources = unsafe { local_inspector::prepare() };
    // SAFETY: still single-threaded, before GTK or WebKit reads LANGUAGE.
    unsafe {
        std::env::set_var("LANGUAGE", ["en_US:en", "pt_BR:pt"][i18n::selected()]);
    }
    // Every window, also the ones WebKit makes (the Web Inspector's), gets
    // the application ID as its X11 class and Wayland app ID, so the
    // desktop shows them with the browser's name and icon; the desktop file
    // names this class (StartupWMClass).
    gtk4::glib::set_prgname(Some(APP_ID));
    gtk4::glib::set_application_name("Bitter Browser");
    // Restrict verbose output to audited browser events. Dependency traces
    // can include complete requests. Never let them enter a support log.
    use tracing_subscriber::prelude::*;
    let level = std::env::var("RUST_LOG")
        .ok()
        .and_then(|value| {
            value
                .strip_prefix("bitter_ui=")
                .unwrap_or(&value)
                .parse()
                .ok()
        })
        .unwrap_or(tracing::level_filters::LevelFilter::INFO);
    // stdout carries machine-readable replies, including --inspect-profile.
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(std::io::stderr)
                .with_filter(
                    tracing_subscriber::filter::Targets::new().with_target("bitter_ui", level),
                ),
        )
        .init();
    for name in dropped {
        tracing::warn!("{name} was set and is ignored: pages always run in the sandbox");
    }

    // The time zone of an automated browser, before anything reads the
    // clock: the web processes take it from the environment.
    if let Some(zone) = automation_time_zone(std::env::args()) {
        // SAFETY: the process has one thread here.
        unsafe { std::env::set_var("TZ", zone) };
    }

    // Before GTK looks for a display.
    let _display = if std::env::args().any(|argument| argument == "--headless") {
        match headless::enter(automation_scale(std::env::args())) {
            Ok(display) => {
                startup_step("private display ready");
                Some(display)
            }
            Err(reason) => {
                eprintln!("bitter-ui: {reason}");
                return gtk4::glib::ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    let app = BitterApp::new();
    startup_step("application made");
    app.run()
}

/// The device scale asked for with `--automation-scale`: device pixels for
/// each CSS pixel, from 1 to 3; 1 when none is asked for.
fn automation_scale(args: impl Iterator<Item = String>) -> u32 {
    let args: Vec<String> = args.collect();
    args.iter()
        .enumerate()
        .find_map(
            |(index, argument)| match argument.strip_prefix("--automation-scale") {
                Some("") => args.get(index + 1).cloned(),
                Some(rest) => rest.strip_prefix('=').map(str::to_owned),
                None => None,
            },
        )
        .and_then(|scale| scale.parse::<u32>().ok())
        .filter(|scale| (1..=headless::MAX_SCALE).contains(scale))
        .unwrap_or(1)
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
    use super::{automation_scale, automation_time_zone};

    #[test]
    fn the_device_scale_is_read_from_the_arguments() {
        let scale = |line: &str| automation_scale(line.split(' ').map(str::to_owned));
        assert_eq!(scale("bitter-ui --headless --automation-scale 2"), 2);
        assert_eq!(scale("bitter-ui --headless --automation-scale=3"), 3);
        assert_eq!(scale("bitter-ui --headless"), 1);
        assert_eq!(scale("bitter-ui --headless --automation-scale 9"), 1);
        assert_eq!(scale("bitter-ui --headless --automation-scale big"), 1);
    }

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
