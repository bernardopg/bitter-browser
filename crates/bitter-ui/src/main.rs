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
