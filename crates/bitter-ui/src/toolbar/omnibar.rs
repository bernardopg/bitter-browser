use gtk4::prelude::*;
use std::{cell::Cell, rc::Rc};

/// What the address bar says about the current page's connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// A web page loaded over HTTPS without certificate errors.
    Secure,
    /// Plain HTTP, or HTTPS whose certificate failed.
    Insecure,
    /// Internal pages and local files.
    Local,
}

impl Security {
    pub fn for_address(uri: &str, certificate_failed: bool) -> Self {
        match uri
            .split_once(':')
            .map(|(scheme, _)| scheme.to_ascii_lowercase())
        {
            Some(scheme) if scheme == "https" && !certificate_failed => Self::Secure,
            Some(scheme) if scheme == "https" || scheme == "http" => Self::Insecure,
            _ => Self::Local,
        }
    }

    fn icon(self) -> (&'static str, &'static str) {
        match self {
            Self::Secure => (
                "channel-secure-symbolic",
                crate::i18n::tr("Secure connection"),
            ),
            Self::Insecure => (
                "channel-insecure-symbolic",
                crate::i18n::tr("Connection is not secure"),
            ),
            Self::Local => ("system-search-symbolic", "Search or enter address"),
        }
    }
}

#[derive(Clone)]
pub struct Omnibar {
    entry: gtk4::Entry,
    updating: Rc<Cell<bool>>,
    editing: Rc<Cell<bool>>,
}

impl Omnibar {
    pub fn new() -> Self {
        let entry = gtk4::Entry::builder()
            .placeholder_text(crate::i18n::tr("Search or enter address"))
            .width_chars(24)
            .max_width_chars(45)
            .hexpand(true)
            .css_classes(vec!["omnibar"])
            .primary_icon_name("system-search-symbolic")
            .primary_icon_activatable(false)
            .build();

        entry.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Address and search",
        ))]);
        Self {
            entry,
            updating: Rc::new(Cell::new(false)),
            editing: Rc::new(Cell::new(false)),
        }
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.entry.upcast_ref()
    }

    pub fn set_text(&self, text: &str) {
        self.editing.set(false);
        if self.entry.text() != text {
            self.updating.set(true);
            self.entry.set_text(text);
            self.updating.set(false);
        }
    }

    pub fn set_security(&self, security: Security) {
        let (icon, tooltip) = security.icon();
        self.entry.set_primary_icon_name(Some(icon));
        self.entry
            .set_primary_icon_tooltip_text(Some(crate::i18n::tr(tooltip)));
        for (class, active) in [
            ("secure", security == Security::Secure),
            ("insecure", security == Security::Insecure),
        ] {
            if active {
                self.entry.add_css_class(class);
            } else {
                self.entry.remove_css_class(class);
            }
        }
    }

    /// Shows a star at the end of the bar: filled when the page is a saved
    /// bookmark, hollow when it can be saved, and absent (`None`) for pages
    /// that cannot be bookmarked.
    pub fn set_bookmark(&self, bookmarked: Option<bool>) {
        let (icon, tooltip) = match bookmarked {
            Some(true) => (
                Some("starred-symbolic"),
                Some(crate::commands::tooltip("Remove bookmark", "bookmark_page")),
            ),
            Some(false) => (
                Some("non-starred-symbolic"),
                Some(crate::commands::tooltip(
                    crate::i18n::tr("Bookmark this page"),
                    "bookmark_page",
                )),
            ),
            None => (None, None),
        };
        self.entry.set_secondary_icon_name(icon);
        self.entry
            .set_secondary_icon_tooltip_text(tooltip.as_deref());
        self.entry.set_secondary_icon_activatable(icon.is_some());
        if bookmarked == Some(true) {
            self.entry.add_css_class("bookmarked");
        } else {
            self.entry.remove_css_class("bookmarked");
        }
    }

    /// Tints the bar while a private tab is shown.
    pub fn set_private(&self, private: bool) {
        if private {
            self.entry.add_css_class("private");
            self.entry
                .set_placeholder_text(Some(crate::i18n::tr("Search or enter address privately")));
        } else {
            self.entry.remove_css_class("private");
            self.entry
                .set_placeholder_text(Some(crate::i18n::tr("Search or enter address")));
        }
    }

    #[cfg(test)]
    pub fn is_private(&self) -> bool {
        self.entry.has_css_class("private")
    }

    pub fn bookmark_state(&self) -> Option<bool> {
        self.entry
            .secondary_icon_name()
            .map(|_| self.entry.has_css_class("bookmarked"))
    }

    pub fn editing(&self) -> bool {
        self.editing.get()
    }

    pub fn text(&self) -> gtk4::glib::GString {
        self.entry.text()
    }

    pub fn grab_focus(&self) {
        self.entry.grab_focus();
    }

    pub fn select_all(&self) {
        self.entry.select_region(0, -1);
    }

    pub fn connect_activate<F: Fn(String) + 'static>(&self, f: F) {
        self.entry.connect_activate(move |entry| {
            f(entry.text().to_string());
        });
    }

    pub fn connect_changed<F: Fn(String) + 'static>(&self, f: F) {
        let updating = self.updating.clone();
        let editing = self.editing.clone();
        self.entry.connect_changed(move |entry| {
            if !updating.get() {
                editing.set(true);
                entry.set_primary_icon_name(Some("system-search-symbolic"));
                entry.remove_css_class("secure");
                entry.remove_css_class("insecure");
                f(entry.text().to_string());
            }
        });
    }

    pub fn connect_focus_out<F: Fn() + 'static>(&self, f: F) {
        let focus_controller = gtk4::EventControllerFocus::new();
        focus_controller.connect_leave(move |_| {
            f();
        });
        self.entry.add_controller(focus_controller);
    }

    /// Clicks on the connection icon at the start of the bar. The star at
    /// the end runs the bookmark action.
    pub fn connect_icon_pressed<F: Fn(&gtk4::Entry) + 'static>(&self, f: F) {
        self.entry.set_primary_icon_activatable(true);
        self.entry.connect_icon_press(move |entry, position| {
            if position == gtk4::EntryIconPosition::Primary {
                f(entry);
            } else if let Err(error) =
                gtk4::prelude::WidgetExt::activate_action(entry, "win.bookmark_page", None)
            {
                tracing::warn!("Could not run the bookmark action: {error}");
            }
        });
    }

    pub fn connect_key_pressed<
        F: Fn(gtk4::gdk::Key, gtk4::gdk::ModifierType) -> gtk4::glib::Propagation + 'static,
    >(
        &self,
        f: F,
    ) {
        let key_controller = gtk4::EventControllerKey::new();
        key_controller.connect_key_pressed(move |_, keyval, _, state| f(keyval, state));
        key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        self.entry.add_controller(key_controller);
    }
}

#[cfg(test)]
mod tests {
    use super::Security;

    #[test]
    fn security_follows_the_scheme_and_certificate_state() {
        assert_eq!(
            Security::for_address("https://a.test/", false),
            Security::Secure
        );
        assert_eq!(
            Security::for_address("HTTPS://a.test/", false),
            Security::Secure
        );
        assert_eq!(
            Security::for_address("https://a.test/", true),
            Security::Insecure
        );
        assert_eq!(
            Security::for_address("http://a.test/", false),
            Security::Insecure
        );
        assert_eq!(
            Security::for_address("bitter://history", false),
            Security::Local
        );
        assert_eq!(
            Security::for_address("file:///tmp/a", false),
            Security::Local
        );
        assert_eq!(Security::for_address("", false), Security::Local);
    }

    #[test]
    fn connection_icons_match_the_security_state() {
        assert_eq!(
            Security::Secure.icon(),
            ("channel-secure-symbolic", "Secure connection")
        );
        assert_eq!(
            Security::Insecure.icon(),
            ("channel-insecure-symbolic", "Connection is not secure")
        );
        assert_eq!(
            Security::Local.icon(),
            ("system-search-symbolic", "Search or enter address")
        );
    }

    #[gtk4::test]
    fn edits_are_reported_but_programmatic_text_is_not() {
        use super::Omnibar;
        use gtk4::prelude::*;
        use std::cell::RefCell;
        use std::rc::Rc;

        let _guard = crate::test_support::gtk_lock();
        let omnibar = Omnibar::new();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let seen = changes.clone();
        omnibar.connect_changed(move |text| seen.borrow_mut().push(text));
        let committed = Rc::new(RefCell::new(Vec::new()));
        let seen = committed.clone();
        omnibar.connect_activate(move |text| seen.borrow_mut().push(text));
        let pressed = Rc::new(RefCell::new(0));
        let seen = pressed.clone();
        omnibar.connect_icon_pressed(move |_| *seen.borrow_mut() += 1);
        omnibar.connect_focus_out(|| {});
        omnibar.connect_key_pressed(|_, _| gtk4::glib::Propagation::Proceed);

        omnibar.set_text("https://example.test/");
        omnibar.set_security(Security::Secure);
        assert!(changes.borrow().is_empty());
        assert!(!omnibar.editing());
        assert_eq!(omnibar.text(), "https://example.test/");
        assert!(omnibar.entry.has_css_class("secure"));
        assert_eq!(
            omnibar.entry.primary_icon_name().as_deref(),
            Some("channel-secure-symbolic")
        );
        omnibar.set_security(Security::Insecure);
        assert!(omnibar.entry.has_css_class("insecure"));
        assert!(!omnibar.entry.has_css_class("secure"));

        // A draft is not the page's address: the connection state is hidden.
        omnibar.entry.set_text("exam");
        // Replacing the text is a deletion followed by an insertion.
        assert_eq!(changes.borrow().last().map(String::as_str), Some("exam"));
        assert!(omnibar.editing());
        assert!(!omnibar.entry.has_css_class("insecure"));
        assert_eq!(
            omnibar.entry.primary_icon_name().as_deref(),
            Some("system-search-symbolic")
        );
        omnibar.entry.emit_activate();
        assert_eq!(*committed.borrow(), ["exam"]);

        // Showing the page's address again ends the edit, even unchanged.
        omnibar.set_text("exam");
        assert!(!omnibar.editing());
        omnibar.set_security(Security::Local);
        assert!(!omnibar.entry.has_css_class("secure"));
        assert!(!omnibar.entry.has_css_class("insecure"));

        // The star is absent until a page can be bookmarked.
        assert_eq!(omnibar.bookmark_state(), None);
        omnibar.set_bookmark(Some(false));
        assert_eq!(omnibar.bookmark_state(), Some(false));
        assert_eq!(
            omnibar.entry.secondary_icon_name().as_deref(),
            Some("non-starred-symbolic")
        );
        omnibar.set_bookmark(Some(true));
        assert_eq!(omnibar.bookmark_state(), Some(true));
        assert_eq!(
            omnibar.entry.secondary_icon_tooltip_text().as_deref(),
            Some("Remove bookmark (Ctrl+D)")
        );
        // Outside a window the star has no action to run; it only logs.
        omnibar
            .entry
            .emit_by_name::<()>("icon-press", &[&gtk4::EntryIconPosition::Secondary]);
        assert_eq!(*pressed.borrow(), 0);
        omnibar.set_bookmark(None);
        assert_eq!(omnibar.bookmark_state(), None);
        assert!(!omnibar.entry.has_css_class("bookmarked"));
        omnibar
            .entry
            .emit_by_name::<()>("icon-press", &[&gtk4::EntryIconPosition::Primary]);
        assert_eq!(*pressed.borrow(), 1);
        assert!(!omnibar.is_private());
        omnibar.set_private(true);
        assert!(omnibar.is_private());
        assert_eq!(
            omnibar.entry.placeholder_text().as_deref(),
            Some("Search or enter address privately")
        );
        omnibar.set_private(false);
        assert!(!omnibar.is_private());
        assert_eq!(
            omnibar.entry.placeholder_text().as_deref(),
            Some("Search or enter address")
        );
        omnibar.grab_focus();
        omnibar.select_all();
        assert!(omnibar.widget().is::<gtk4::Entry>());
    }
}
