//! The Web Inspector: opening and closing it, the element picker shortcut
//! and the window it uses when it is not docked.
//!
//! WebKit's public API can show and close the inspector but cannot start
//! its element picker. The inspector starts it on its own shortcut,
//! Ctrl+Shift+C, so the browser hands that key press to the inspector:
//! people press it on the page, as in other browsers.

use super::*;

/// The command whose shortcut starts the element picker. Its key presses
/// are handed to the inspector, so it is not an application accelerator.
pub(super) const PICK: &str = "inspect_element";

impl Browser {
    /// Shows the inspector of the active tab, or closes it when it shows.
    pub(super) fn toggle_inspector(&self) {
        let Some(inspector) = self.active_inspector() else {
            return;
        };
        if inspector_shown(&inspector) {
            inspector.close();
        } else {
            inspector.show();
        }
    }

    /// The inspector of the active tab, when developer tools are on. Says
    /// how to turn them on otherwise.
    fn active_inspector(&self) -> Option<webkit6::WebInspector> {
        if !preferences::current(&self.preferences).developer_tools {
            self.feedback.add_toast(
                adw::Toast::builder()
                    .title("Developer tools are off")
                    .button_label("Settings")
                    .action_name("win.preferences")
                    .build(),
            );
            return None;
        }
        self.active()?.view()?.web.inspector()
    }

    /// From the command palette: shows the inspector, whose crosshair
    /// button (or the shortcut, pressed again) starts the picker.
    pub(super) fn inspect_element(&self) {
        if let Some(inspector) = self.active_inspector() {
            inspector.show();
        }
    }

    /// Hands the picker shortcut to the inspector when it is pressed on the
    /// page. With the inspector closed, the first press opens it: its page
    /// loads after the key press is gone, so the next press starts the
    /// picker.
    pub(super) fn install_inspector_keys(self: &Rc<Self>, window: &adw::ApplicationWindow) {
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |controller, key, _, modifiers| {
            let Some(browser) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if !is_pick_shortcut(key, modifiers) {
                return glib::Propagation::Proceed;
            }
            // In the inspector the key is its own.
            let window = controller.widget();
            let focus = window.and_then(|window| window.root()?.focus());
            let Some(inspector) = browser.active_inspector() else {
                return glib::Propagation::Stop;
            };
            let Some(view) = inspector.web_view().filter(|_| inspector_shown(&inspector)) else {
                inspector.show();
                return glib::Propagation::Stop;
            };
            let view_widget = view.clone().upcast::<gtk4::Widget>();
            if focus.is_some_and(|focus| focus == view_widget || focus.is_ancestor(&view_widget)) {
                return glib::Propagation::Proceed;
            }
            controller.forward(&view);
            glib::Propagation::Stop
        });
        window.add_controller(keys);
    }

    /// Names the inspector's own window after the page it inspects, so the
    /// window list does not show the program name.
    pub(super) fn connect_inspector(&self, view: &TabView) {
        let Some(inspector) = view.web.inspector() else {
            return;
        };
        let page = view.web.downgrade();
        inspector.connect_open_window(move |inspector| {
            name_window_later(inspector, &page);
            false
        });
        let page = view.web.downgrade();
        inspector.connect_detach(move |inspector| {
            name_window_later(inspector, &page);
            false
        });
        // The window follows the page to other sites.
        let weak = inspector.downgrade();
        view.web.connect_uri_notify(move |page| {
            if let Some(inspector) = weak.upgrade() {
                name_window_later(&inspector, &page.downgrade());
            }
        });
    }
}

/// Whether the inspector shows, docked or in its own window.
fn inspector_shown(inspector: &webkit6::WebInspector) -> bool {
    inspector.web_view().is_some_and(|view| view.is_visible())
}

fn is_pick_shortcut(key: gtk4::gdk::Key, modifiers: gtk4::gdk::ModifierType) -> bool {
    let modifiers = modifiers & gtk4::accelerator_get_default_mod_mask();
    let pressed = gtk4::accelerator_name(key.to_lower(), modifiers).to_string();
    commands::find(PICK).is_some_and(|command| {
        command
            .accels()
            .iter()
            .any(|accel| commands::normalize(accel).as_deref() == Some(pressed.as_str()))
    })
}

/// WebKit makes the window after the signal; name it once it exists.
fn name_window_later(inspector: &webkit6::WebInspector, page: &glib::WeakRef<webkit6::WebView>) {
    let inspector = inspector.clone();
    let page = page.clone();
    glib::idle_add_local_once(move || {
        if inspector.is_attached() {
            return;
        }
        let Some(window) = inspector
            .web_view()
            .and_then(|view| view.root())
            .and_then(|root| root.downcast::<gtk4::Window>().ok())
            .filter(|window| !window.is::<adw::ApplicationWindow>())
        else {
            return;
        };
        let uri = page.upgrade().and_then(|page| page.uri());
        window.set_title(Some(&inspector_title(uri.as_deref())));
        window.set_icon_name(Some(crate::APP_ID));
    });
}

/// "Web Inspector — example.com" for the inspector's own window.
fn inspector_title(uri: Option<&str>) -> String {
    let host = uri
        .and_then(|uri| url::Url::parse(uri).ok())
        .and_then(|url| url.host_str().map(str::to_owned));
    match host {
        Some(host) => format!("Web Inspector — {host}"),
        None => "Web Inspector".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inspector_window_is_named_after_the_page() {
        assert_eq!(
            inspector_title(Some("https://docs.example.org/a?b")),
            "Web Inspector — docs.example.org"
        );
        assert_eq!(
            inspector_title(Some("bitter://newtab")),
            "Web Inspector — newtab"
        );
        assert_eq!(inspector_title(None), "Web Inspector");
    }

    #[gtk4::test]
    fn the_picker_shortcut_follows_the_shortcuts() {
        let _guard = crate::test_support::gtk_lock();
        use gtk4::gdk::{Key, ModifierType};
        commands::set_changed(Default::default());
        let ctrl_shift = ModifierType::CONTROL_MASK | ModifierType::SHIFT_MASK;
        assert!(is_pick_shortcut(Key::C, ctrl_shift));
        assert!(is_pick_shortcut(Key::c, ctrl_shift));
        assert!(!is_pick_shortcut(Key::c, ModifierType::CONTROL_MASK));
        let mut changed = std::collections::BTreeMap::new();
        changed.insert(PICK.to_owned(), vec!["<Alt>i".to_owned()]);
        commands::set_changed(changed);
        assert!(is_pick_shortcut(Key::i, ModifierType::ALT_MASK));
        assert!(!is_pick_shortcut(Key::c, ctrl_shift));
        commands::set_changed(Default::default());
    }
}
