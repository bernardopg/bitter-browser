//! The About dialog. The Keyboard Shortcuts dialog is `shortcut_editor`.

use libadwaita as adw;

pub const WEBSITE: &str = "https://browser.bebitterbebetter.com.br";
pub const ISSUES: &str = "https://github.com/bernardopg/bitter-browser/issues";

pub fn about() -> adw::AboutDialog {
    adw::AboutDialog::builder()
        .application_name("Bitter Browser")
        .application_icon("br.com.bebitterbebetter.browser.Bitter")
        .version(env!("CARGO_PKG_VERSION"))
        .developer_name("Bitter Browser contributors")
        .comments("A calm web browser for Linux, with tabs in a sidebar and two workspaces.")
        .website(WEBSITE)
        .issue_url(ISSUES)
        .license_type(license())
        .debug_info(debug_info())
        .debug_info_filename("bitter-browser-debug.txt")
        .build()
}

/// The versions of the browser and of the libraries it runs with, as the
/// About dialog and `bitter-ui --debug-info` show them.
pub fn debug_info() -> String {
    format!(
        "Bitter Browser {}\nWebKitGTK {}.{}.{}\nGTK {}.{}.{}\nlibadwaita {}.{}.{}\n",
        env!("CARGO_PKG_VERSION"),
        webkit6::functions::major_version(),
        webkit6::functions::minor_version(),
        webkit6::functions::micro_version(),
        gtk4::major_version(),
        gtk4::minor_version(),
        gtk4::micro_version(),
        // SAFETY: a plain getter; it needs no initialized library.
        unsafe { adw::ffi::adw_get_major_version() },
        // SAFETY: a plain getter; it needs no initialized library.
        unsafe { adw::ffi::adw_get_minor_version() },
        // SAFETY: a plain getter; it needs no initialized library.
        unsafe { adw::ffi::adw_get_micro_version() },
    )
}

fn license() -> gtk4::License {
    match env!("CARGO_PKG_LICENSE") {
        "MIT" => gtk4::License::MitX11,
        "GPL-3.0-or-later" => gtk4::License::Gpl30,
        "GPL-3.0-only" => gtk4::License::Gpl30Only,
        "Apache-2.0" => gtk4::License::Apache20,
        "MPL-2.0" => gtk4::License::Mpl20,
        _ => gtk4::License::Custom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::gtk_lock;

    #[gtk4::test]
    fn dialogs_describe_the_browser() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        let about = about();
        assert_eq!(about.application_name(), "Bitter Browser");
        assert_eq!(about.version(), env!("CARGO_PKG_VERSION"));
        assert_eq!(about.website(), WEBSITE);
        assert_eq!(about.debug_info(), debug_info());
        let info = about.debug_info();
        let lines: Vec<&str> = info.lines().collect();
        let names: Vec<&str> = lines
            .iter()
            .map(|line| line.rsplit_once(' ').unwrap().0)
            .collect();
        assert_eq!(names, ["Bitter Browser", "WebKitGTK", "GTK", "libadwaita"]);
        for line in lines {
            let version = line.rsplit_once(' ').unwrap().1;
            assert_eq!(version.split('.').count(), 3, "{line}");
            assert!(
                version.split('.').all(|part| part.parse::<u32>().is_ok()),
                "{line}"
            );
        }
        assert_ne!(about.license_type(), gtk4::License::Unknown);
    }
}
