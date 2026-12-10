//! The About and Keyboard Shortcuts dialogs.

use crate::commands::{COMMANDS, Group};
use libadwaita as adw;
use libadwaita::prelude::*;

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

/// Shortcuts that are not window actions, listed after each group's commands.
const EXTRA: &[(Group, &str, &str)] = &[
    (Group::Tabs, "Switch to tab 1 to 8", "Ctrl+1 … Ctrl+8"),
    (Group::Tabs, "Switch to the last tab", "Ctrl+9"),
    (Group::Tabs, "Close a tab from the sidebar", "Middle click"),
    (Group::Tabs, "Open a tab's menu", "Menu or Shift+F10"),
    (
        Group::Navigation,
        "Open a link in a background tab",
        "Ctrl+click",
    ),
    (
        Group::Navigation,
        "Discard an address draft or stop loading",
        "Escape",
    ),
    (Group::Page, "Leave full screen", "F11 or Escape"),
    (Group::Browser, "Main menu", "F10"),
    (Group::Browser, "Quit", "Ctrl+Q"),
];

/// Every shortcut by group: `(action, keys)` rows in display order.
pub fn shortcut_rows(group: Group) -> Vec<(&'static str, String)> {
    let mut rows: Vec<(&'static str, String)> = Vec::new();
    for command in COMMANDS.iter().filter(|command| command.group == group) {
        let keys = command
            .accelerators
            .iter()
            .map(|accelerator| crate::commands::shortcut_label(accelerator))
            // Keypad variants repeat the main key.
            .filter(|label| !label.is_empty())
            .fold(Vec::<String>::new(), |mut labels, label| {
                if !labels.contains(&label) && labels.len() < 2 {
                    labels.push(label);
                }
                labels
            });
        let keys = if command.id == "fullscreen" {
            "F11".to_owned()
        } else {
            keys.join(" or ")
        };
        if keys.is_empty() {
            continue;
        }
        // Commands kept twice for their accelerators share one row.
        if let Some(row) = rows.iter_mut().find(|(title, _)| *title == command.title) {
            row.1 = format!("{} or {keys}", row.1);
        } else {
            rows.push((command.title, keys));
        }
    }
    rows.extend(
        EXTRA
            .iter()
            .filter(|(extra, _, _)| *extra == group)
            .map(|(_, title, keys)| (*title, (*keys).to_owned())),
    );
    rows
}

pub fn shortcuts() -> adw::Dialog {
    let page = adw::PreferencesPage::new();
    for group in Group::ALL {
        let section = adw::PreferencesGroup::builder()
            .title(group.title())
            .build();
        for (title, keys) in shortcut_rows(group) {
            let row = adw::ActionRow::builder().title(title).build();
            let label = gtk4::Label::builder()
                .label(&keys)
                .css_classes(["shortcut-keys"])
                .valign(gtk4::Align::Center)
                .build();
            row.add_suffix(&label);
            section.add(&row);
        }
        page.add(&section);
    }
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    adw::Dialog::builder()
        .title("Keyboard Shortcuts")
        .content_width(560)
        .content_height(640)
        .child(&view)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::gtk_lock;

    #[test]
    fn shortcut_rows_merge_duplicates_and_skip_unbound_commands() {
        let navigation = shortcut_rows(Group::Navigation);
        let reload = navigation
            .iter()
            .find(|(title, _)| *title == "Reload Page")
            .unwrap();
        assert_eq!(reload.1, "Ctrl+R or F5");
        assert_eq!(
            navigation
                .iter()
                .filter(|(title, _)| *title == "Reload Page")
                .count(),
            1
        );
        let page = shortcut_rows(Group::Page);
        assert!(page.contains(&("Toggle Full Screen", "F11".to_owned())));
        assert!(page.contains(&("Zoom In", "Ctrl++ or Ctrl+=".to_owned())));
        assert!(page.contains(&("Reset Zoom", "Ctrl+0".to_owned())));
        let tabs = shortcut_rows(Group::Tabs);
        assert!(!tabs.iter().any(|(title, _)| *title == "Duplicate Tab"));
        assert!(tabs.contains(&("Switch to the last tab", "Ctrl+9".to_owned())));
        let browser = shortcut_rows(Group::Browser);
        assert!(browser.contains(&("Command Palette", "Ctrl+K".to_owned())));
        assert!(browser.contains(&("Quit", "Ctrl+Q".to_owned())));
        for group in Group::ALL {
            assert!(!shortcut_rows(group).is_empty());
        }
    }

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

        let shortcuts = shortcuts();
        assert_eq!(shortcuts.title(), "Keyboard Shortcuts");
        assert!(shortcuts.child().is_some());
    }
}
