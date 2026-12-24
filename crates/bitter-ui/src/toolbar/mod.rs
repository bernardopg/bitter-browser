pub mod actions;
pub mod omnibar;

use bitter_core::config::ToolbarButtons;
use gtk4::prelude::*;
use libadwaita as adw;
use std::cell::Cell;

pub struct Toolbar {
    container: gtk4::Box,
    header: adw::HeaderBar,
    omnibar: omnibar::Omnibar,
    actions: actions::Actions,
    sidebar: gtk4::Button,
    progress: gtk4::ProgressBar,
    navigation: Cell<Option<(bool, bool, bool)>>,
}

impl Toolbar {
    pub fn new() -> Self {
        let header = adw::HeaderBar::builder()
            .decoration_layout(":minimize,maximize,close")
            .build();
        let container = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let actions = actions::Actions::new();
        let omnibar = omnibar::Omnibar::new();

        let sidebar = gtk4::Button::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text(crate::commands::tooltip("Toggle sidebar", "toggle_sidebar"))
            .action_name("win.toggle_sidebar")
            .build();
        sidebar.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Toggle sidebar",
        ))]);
        header.pack_start(&sidebar);
        header.pack_start(actions.widget());
        let menu = gtk4::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text(crate::i18n::tr("Main menu (F10)"))
            .menu_model(&main_menu())
            .primary(true)
            .build();
        menu.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Main menu",
        ))]);
        crate::a11y::name_menu_of(&menu);
        header.pack_end(&menu);
        header.set_title_widget(Some(omnibar.widget()));
        let progress = gtk4::ProgressBar::builder()
            .css_classes(["navigation-progress"])
            .build();
        progress.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Page loading progress",
        ))]);
        progress.update_state(&[gtk4::accessible::State::Hidden(true)]);
        container.append(&header);

        Self {
            container,
            header,
            omnibar,
            actions,
            sidebar,
            progress,
            navigation: Cell::new(None),
        }
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.container.upcast_ref()
    }

    /// The thin loading line. The window places it under the toolbar, where
    /// it stays visible when the toolbar hides.
    pub fn progress(&self) -> &gtk4::Widget {
        self.progress.upcast_ref()
    }

    /// Shows only the optional buttons the user kept.
    pub fn set_buttons(&self, buttons: ToolbarButtons) {
        self.actions.set_buttons(buttons.navigation, buttons.reload);
        self.sidebar.set_visible(buttons.sidebar);
    }

    /// Adds a widget to the end of the header bar, left of earlier ones.
    pub fn pack_end(&self, widget: &impl IsA<gtk4::Widget>) {
        self.header.pack_end(widget);
    }

    /// Shows the current shortcuts in the tooltips.
    pub fn refresh_tooltips(&self) {
        self.actions.refresh_tooltips();
        self.sidebar
            .set_tooltip_text(Some(&crate::commands::tooltip(
                "Toggle sidebar",
                "toggle_sidebar",
            )));
        self.omnibar.set_bookmark(self.omnibar.bookmark_state());
    }

    pub fn omnibar(&self) -> &omnibar::Omnibar {
        &self.omnibar
    }

    pub fn refresh(&self, back: bool, forward: bool, loading: bool, fraction: f64) {
        let state = (back, forward, loading);
        if self.navigation.replace(Some(state)) != Some(state) {
            self.actions.refresh(back, forward, loading);
            if loading {
                self.progress.add_css_class("loading");
            } else {
                self.progress.remove_css_class("loading");
            }
            self.progress
                .update_state(&[gtk4::accessible::State::Hidden(!loading)]);
        }
        if loading {
            self.progress.set_fraction(fraction);
        }
    }
}

/// The main menu. Items show the accelerators registered for their actions.
fn main_menu() -> gtk4::gio::Menu {
    use gtk4::gio::{Menu, MenuItem};
    let menu = Menu::new();
    let section = |items: &[(&str, &str)]| {
        let section = Menu::new();
        for (label, action) in items {
            section.append(Some(crate::i18n::tr(label)), Some(&format!("win.{action}")));
        }
        section
    };
    menu.append_section(
        None,
        &section(&[
            ("New Tab", "new_tab"),
            ("New Private Tab", "new_private_tab"),
            ("Reopen Closed Tab", "reopen_tab"),
        ]),
    );
    let zoom = Menu::new();
    for (label, icon, action) in [
        ("Zoom Out", "zoom-out-symbolic", "zoom_out"),
        ("Reset Zoom", "zoom-original-symbolic", "zoom_reset"),
        ("Zoom In", "zoom-in-symbolic", "zoom_in"),
    ] {
        let item = MenuItem::new(Some(crate::i18n::tr(label)), Some(&format!("win.{action}")));
        item.set_attribute_value("verb-icon", Some(&icon.to_variant()));
        zoom.append_item(&item);
    }
    let zoom_section = MenuItem::new_section(Some(crate::i18n::tr("Zoom")), &zoom);
    zoom_section.set_attribute_value("display-hint", Some(&"inline-buttons".to_variant()));
    menu.append_item(&zoom_section);
    menu.append_section(
        None,
        &section(&[
            ("History", "history"),
            ("Bookmarks", "bookmarks"),
            ("Downloads", "downloads"),
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            ("Find in Page…", "find"),
            ("Print…", "print"),
            ("Full Screen", "fullscreen"),
            ("Command Palette…", "palette"),
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            ("Profiles…", "profiles"),
            ("Clear Browsing Data…", "clear_data"),
            ("Preferences", "preferences"),
            ("Keyboard Shortcuts", "shortcuts"),
            ("About Bitter Browser", "about"),
        ]),
    );
    menu
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::gtk_lock;

    fn actions_in(model: &gtk4::gio::MenuModel, found: &mut Vec<String>) {
        for index in 0..model.n_items() {
            if let Some(action) = model
                .item_attribute_value(index, "action", None)
                .and_then(|value| value.str().map(str::to_owned))
            {
                found.push(action);
            }
            if let Some(section) = model.item_link(index, "section") {
                actions_in(&section, found);
            }
        }
    }

    #[gtk4::test]
    fn main_menu_only_names_known_commands() {
        let _guard = gtk_lock();
        let mut actions = Vec::new();
        actions_in(main_menu().upcast_ref(), &mut actions);
        assert!(actions.len() >= 14, "{actions:?}");
        for action in actions {
            let id = action.strip_prefix("win.").expect("window action");
            assert!(crate::commands::find(id).is_some(), "unknown command {id}");
        }
    }

    #[gtk4::test]
    fn toolbar_reflects_navigation_and_loading_state() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        let toolbar = Toolbar::new();
        toolbar.refresh(true, false, true, 0.4);
        assert!(toolbar.progress.has_css_class("loading"));
        assert!((toolbar.progress.fraction() - 0.4).abs() < 1e-9);
        // The same state only moves the progress bar.
        toolbar.refresh(true, false, true, 0.7);
        assert!((toolbar.progress.fraction() - 0.7).abs() < 1e-9);
        toolbar.refresh(false, true, false, 1.0);
        assert!(!toolbar.progress.has_css_class("loading"));
        // A finished load keeps the last fraction while the bar fades out.
        assert!((toolbar.progress.fraction() - 0.7).abs() < 1e-9);

        let extra = gtk4::Button::new();
        toolbar.pack_end(&extra);
        assert!(extra.is_ancestor(toolbar.widget()));
        assert!(toolbar.omnibar().widget().is_ancestor(toolbar.widget()));
        // The loading line is placed by the window, outside the toolbar.
        assert!(!toolbar.progress().is_ancestor(toolbar.widget()));
    }

    #[gtk4::test]
    fn optional_buttons_follow_the_preferences() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        let toolbar = Toolbar::new();
        assert!(toolbar.sidebar.is_visible());
        toolbar.set_buttons(ToolbarButtons {
            navigation: false,
            reload: true,
            sidebar: false,
        });
        assert!(!toolbar.sidebar.is_visible());
        assert_eq!(toolbar.actions.visible_buttons(), ["win.reload"]);
        toolbar.set_buttons(ToolbarButtons {
            navigation: true,
            reload: false,
            sidebar: true,
        });
        assert!(toolbar.sidebar.is_visible());
        assert_eq!(
            toolbar.actions.visible_buttons(),
            ["win.back", "win.forward"]
        );
        toolbar.set_buttons(ToolbarButtons::default());
        assert_eq!(toolbar.actions.visible_buttons().len(), 3);
    }
}
