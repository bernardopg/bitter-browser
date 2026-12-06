//! Registers Bitter Browser as the desktop's default web browser.
//!
//! Desktop environments read the default browser from the freedesktop.org
//! `mimeapps.list` file (GNOME, Cinnamon, MATE, Budgie and others), and
//! some keep their own copy as well (`kdeglobals` on KDE Plasma, the exo
//! helpers on Xfce). GIO writes `mimeapps.list`. Existing per-desktop MIME
//! defaults take precedence, and `xdg-settings` updates desktop settings.

use gtk4::gio;
use gtk4::gio::prelude::*;
use gtk4::glib;
use std::path::Path;

pub const DESKTOP_ID: &str = "br.com.bebitterbebetter.browser.Bitter.desktop";

/// Content types a default web browser opens.
pub const HANDLED_TYPES: [&str; 4] = [
    "x-scheme-handler/http",
    "x-scheme-handler/https",
    "text/html",
    "application/xhtml+xml",
];

/// How the browser can become the default one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// The browser can register itself.
    Available,
    /// A sandbox (Flatpak) cannot change host settings; the desktop's own
    /// settings must be used.
    SystemSettings,
}

pub fn support() -> Support {
    support_for(Path::new("/.flatpak-info").exists())
}

fn support_for(sandboxed: bool) -> Support {
    if sandboxed {
        Support::SystemSettings
    } else {
        Support::Available
    }
}

/// What the Default browser row in Preferences shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    /// Points to the desktop's settings (Flatpak).
    SystemSettings,
    /// This browser already opens web links.
    IsDefault,
    /// Offers the Make Default button.
    CanMakeDefault,
}

/// Decides the row. A sandbox is checked first: inside it GIO only sees the
/// application's own desktop file, so it would always report this browser
/// as the default.
pub fn row_state(support: Support, is_default: impl FnOnce() -> bool) -> RowState {
    match support {
        Support::SystemSettings => RowState::SystemSettings,
        Support::Available if is_default() => RowState::IsDefault,
        Support::Available => RowState::CanMakeDefault,
    }
}

/// Whether the desktop opens web links with this browser.
pub fn is_default() -> bool {
    gio::AppInfo::default_for_type(HANDLED_TYPES[1], true)
        .and_then(|app| app.id())
        .is_some_and(|id| is_own_id(&id))
}

fn is_own_id(id: &str) -> bool {
    id == DESKTOP_ID
}

fn update_desktop_mime_defaults(config_dir: &Path, current_desktop: &str) -> Result<(), String> {
    const GROUP: &str = "Default Applications";
    for desktop in current_desktop.split(':') {
        if desktop.is_empty()
            || !desktop
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        {
            continue;
        }
        let name = format!("{}-mimeapps.list", desktop.to_ascii_lowercase());
        let path = config_dir.join(name);
        let file = glib::KeyFile::new();
        if let Err(error) = file.load_from_file(
            &path,
            glib::KeyFileFlags::KEEP_COMMENTS | glib::KeyFileFlags::KEEP_TRANSLATIONS,
        ) {
            if error.matches(glib::FileError::Noent) {
                continue;
            }
            return Err(error.to_string());
        }
        let mut changed = false;
        for content_type in HANDLED_TYPES {
            // The generic default covers types absent from this file.
            if let Ok(previous) = file.value(GROUP, content_type)
                && previous.split(';').next() != Some(DESKTOP_ID)
            {
                // Move this browser to the front without listing it twice.
                let mut value = format!("{DESKTOP_ID};");
                for id in previous
                    .split(';')
                    .filter(|id| !id.is_empty() && *id != DESKTOP_ID)
                {
                    value.push_str(id);
                    value.push(';');
                }
                file.set_value(GROUP, content_type, &value);
                changed = true;
            }
        }
        if changed {
            file.save_to_file(&path)
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

/// Makes this browser the default for web links and HTML files.
pub fn make_default() -> Result<(), String> {
    let app = gio::AppInfo::all()
        .into_iter()
        .find(|app| app.id().is_some_and(|id| is_own_id(&id)))
        .ok_or_else(|| format!("{DESKTOP_ID} is not installed"))?;
    for content_type in HANDLED_TYPES {
        app.set_as_default_for_type(content_type)
            .map_err(|error| error.to_string())?;
    }
    if let Ok(desktop) = std::env::var("XDG_CURRENT_DESKTOP") {
        update_desktop_mime_defaults(&glib::user_config_dir(), &desktop)?;
    }
    // Updates the desktop-specific settings as well; mimeapps.list above
    // already covers desktops without them, so a failure is not an error.
    if let Ok(process) = gio::Subprocess::newv(
        &[
            "xdg-settings".as_ref(),
            "set".as_ref(),
            "default-web-browser".as_ref(),
            DESKTOP_ID.as_ref(),
        ],
        gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE,
    ) {
        process.wait_async(gio::Cancellable::NONE, |_| {});
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_web_links_and_html_files() {
        for content_type in [
            "x-scheme-handler/http",
            "x-scheme-handler/https",
            "text/html",
        ] {
            assert!(HANDLED_TYPES.contains(&content_type), "{content_type}");
        }
    }

    #[test]
    fn desktop_file_declares_every_handled_type() {
        let desktop = include_str!("../data/br.com.bebitterbebetter.browser.Bitter.desktop");
        let mime = desktop
            .lines()
            .find_map(|line| line.strip_prefix("MimeType="))
            .expect("MimeType line");
        for content_type in HANDLED_TYPES {
            assert!(
                mime.split(';').any(|item| item == content_type),
                "{content_type}"
            );
        }
    }

    #[test]
    fn registers_all_defaults_through_gio() {
        const CHILD: &str = "BITTER_TEST_REGISTER_DEFAULT";
        if std::env::var_os(CHILD).is_some() {
            assert!(!is_default());
            make_default().expect("register the installed browser");
            assert!(is_default());
            for content_type in HANDLED_TYPES {
                let app = gio::AppInfo::default_for_type(content_type, false)
                    .unwrap_or_else(|| panic!("no default for {content_type}"));
                assert_eq!(app.id().as_deref(), Some(DESKTOP_ID), "{content_type}");
            }
            return;
        }

        // GLib caches XDG paths in each process. A separate process also keeps
        // GIO and xdg-settings away from the developer's desktop associations.
        let home = tempfile::tempdir().expect("temporary home");
        let config = home.path().join("config");
        let data = home.path().join("data");
        let apps = data.join("applications");
        std::fs::create_dir_all(&config).expect("configuration directory");
        std::fs::create_dir_all(&apps).expect("application directory");
        let desktop = include_str!("../data/br.com.bebitterbebetter.browser.Bitter.desktop")
            .replace("Exec=bitter-ui", "Exec=/bin/true");
        std::fs::write(apps.join(DESKTOP_ID), &desktop).expect("desktop entry");
        std::fs::write(
            apps.join("other-browser.desktop"),
            desktop.replace("Name=Bitter Browser", "Name=Other Browser"),
        )
        .expect("other browser desktop entry");
        let mut defaults = String::from("[Default Applications]\ntext/plain=editor.desktop;\n");
        for content_type in HANDLED_TYPES {
            defaults.push_str(&format!("{content_type}=other-browser.desktop;\n"));
        }
        std::fs::write(config.join("mimeapps.list"), defaults).expect("existing default");
        let desktop_defaults = config.join("gnome-mimeapps.list");
        std::fs::write(
            &desktop_defaults,
            "# Preserved comment\n[Default Applications]\nx-scheme-handler/https=other-browser.desktop;\ntext/html=other-browser.desktop;br.com.bebitterbebetter.browser.Bitter.desktop;\ntext/plain=editor.desktop;\n",
        )
        .expect("desktop-specific defaults");
        let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
            .args([
                "--exact",
                "default_browser::tests::registers_all_defaults_through_gio",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_CONFIG_DIRS", &config)
            .env("XDG_DATA_HOME", &data)
            .env("XDG_DATA_DIRS", &data)
            .env("XDG_CURRENT_DESKTOP", "GNOME:GNOME-Classic")
            .output()
            .expect("isolated GIO test");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let defaults = std::fs::read_to_string(config.join("mimeapps.list")).unwrap();
        assert!(
            defaults.contains("text/plain=editor.desktop;"),
            "{defaults}"
        );
        let desktop_defaults = std::fs::read_to_string(desktop_defaults).unwrap();
        assert!(desktop_defaults.contains("# Preserved comment"));
        assert!(desktop_defaults.contains("text/plain=editor.desktop;"));
        assert!(desktop_defaults.contains(&format!(
            "x-scheme-handler/https={DESKTOP_ID};other-browser.desktop;\n"
        )));
        assert!(
            desktop_defaults.contains(&format!("text/html={DESKTOP_ID};other-browser.desktop;\n"))
        );
    }

    #[test]
    fn only_the_own_desktop_id_counts_as_default() {
        assert!(is_own_id(DESKTOP_ID));
        assert!(!is_own_id("firefox.desktop"));
        assert!(!is_own_id("com.bitterbrowser.Browser.desktop"));
    }

    #[test]
    fn a_sandbox_never_claims_to_be_the_default() {
        let state = row_state(Support::SystemSettings, || panic!("not asked in a sandbox"));
        assert_eq!(state, RowState::SystemSettings);
        assert_eq!(row_state(Support::Available, || true), RowState::IsDefault);
        assert_eq!(
            row_state(Support::Available, || false),
            RowState::CanMakeDefault
        );
    }

    #[test]
    fn a_sandbox_defers_to_the_system_settings() {
        assert_eq!(support_for(true), Support::SystemSettings);
        assert_eq!(support_for(false), Support::Available);
    }
}
