use crate::sidebar::tab_list::FolderNames;
use gtk4::prelude::*;

const FALLBACK_ICON: &[u8] = include_bytes!("../../data/icons/ui/tab-fallback.svg");
const PRIVATE_ICON: &[u8] = include_bytes!("../../data/icons/ui/tab-private.svg");

/// A neutral globe that reads well in light and dark schemes; icon themes'
/// generic web icons vary too much to stand in for a site.
fn fallback_icon() -> gtk4::gio::BytesIcon {
    gtk4::gio::BytesIcon::new(&gtk4::glib::Bytes::from_static(FALLBACK_ICON))
}

/// What a tab row asks the browser to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabEvent {
    Close,
    ToggleMute,
}

/// The mask shown on private tabs instead of the generic page icon.
fn private_icon() -> gtk4::gio::BytesIcon {
    gtk4::gio::BytesIcon::new(&gtk4::glib::Bytes::from_static(PRIVATE_ICON))
}

pub struct TabItem {
    row: gtk4::ListBoxRow,
    id: String,
    private: bool,
    icon: gtk4::Image,
    spinner: libadwaita::Spinner,
    audio_button: gtk4::Button,
    close_button: gtk4::Button,
    label: gtk4::Label,
    /// The name the row reads out, without the unloaded note.
    name: std::cell::RefCell<String>,
    unloaded: std::cell::Cell<bool>,
    split: std::cell::Cell<bool>,
}

/// The menu opened with the secondary button or the Menu key on a tab.
/// Each item targets the tab by its id. `folders` are the folders of the
/// tab's workspace, `nested` says whether the tab is in one, and `split`
/// whether it is in the split view.
fn context_menu(
    id: &str,
    folders: &[(String, String)],
    nested: bool,
    split: bool,
) -> gtk4::gio::Menu {
    use gtk4::gio::{Menu, MenuItem};
    let menu = Menu::new();
    let item = |label: &str, action: &str, target: &str| {
        let item = MenuItem::new(
            Some(if action == "tab_to_folder" {
                label
            } else {
                crate::i18n::tr(label)
            }),
            None,
        );
        item.set_action_and_target_value(
            Some(&format!("win.{action}")),
            Some(&target.to_variant()),
        );
        item
    };
    for items in [
        &[
            ("Reload", "tab_reload"),
            ("Duplicate", "tab_duplicate"),
            ("Mute or Unmute", "tab_toggle_mute"),
            ("Unload Tab", "tab_unload"),
            (
                if split {
                    "Close Split View"
                } else {
                    "Open in Split View"
                },
                "tab_split",
            ),
        ][..],
        &[
            ("Copy Address", "tab_copy_address"),
            ("Pin to Quick Access", "tab_pin"),
            ("Move to Other Workspace", "tab_move_workspace"),
        ],
    ] {
        let section = Menu::new();
        for (label, action) in items {
            section.append_item(&item(label, action, id));
        }
        menu.append_section(None, &section);
    }
    let destinations = Menu::new();
    for number in 1..=5 {
        destinations.append_item(&item(
            &number.to_string(),
            &format!("tab_move_{number}"),
            id,
        ));
    }
    menu.append_submenu(Some(crate::i18n::tr("Move to Workspace")), &destinations);
    // Folders: the existing ones, a new one, and the way out.
    let organize = Menu::new();
    let move_to = Menu::new();
    for (folder, name) in folders {
        move_to.append_item(&item(name, "tab_to_folder", &format!("{id}\n{folder}")));
    }
    move_to.append_item(&item("New Folder…", "tab_new_folder", id));
    organize.append_submenu(Some(crate::i18n::tr("Move to Folder")), &move_to);
    if nested {
        organize.append_item(&item("Remove from Folder", "tab_leave_folder", id));
    }
    menu.append_section(None, &organize);
    let closing = Menu::new();
    closing.append_item(&item("Close", "tab_close", id));
    closing.append_item(&item("Close Other Tabs", "tab_close_others", id));
    menu.append_section(None, &closing);
    menu
}

fn show_context_menu(row: &gtk4::ListBoxRow, folders: &FolderNames, at: Option<(f64, f64)>) {
    let nested = row.has_css_class("nested");
    let split = row.has_css_class("split");
    let model = context_menu(&row.widget_name(), &folders.borrow(), nested, split);
    let popover = gtk4::PopoverMenu::from_model(Some(&model));
    crate::a11y::name_menu(&popover);
    popover.set_parent(row);
    popover.set_has_arrow(false);
    popover.set_halign(gtk4::Align::Start);
    if let Some((x, y)) = at {
        popover.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    popover.connect_closed(|popover| {
        // Unparent after the activated action has run.
        let popover = popover.clone();
        gtk4::glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
}

impl TabItem {
    #[cfg(test)]
    pub fn new(id: &str, title: &str) -> Self {
        Self::with_privacy(id, title, false, FolderNames::default())
    }

    pub fn with_privacy(id: &str, title: &str, private: bool, folders: FolderNames) -> Self {
        let row = gtk4::ListBoxRow::builder()
            .name(id)
            .css_classes(vec!["tab-item"])
            .build();
        if private {
            row.add_css_class("private-tab");
        }

        let box_container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(10)
            .margin_start(10)
            .margin_end(4)
            .build();

        let favicon = gtk4::Image::builder()
            .gicon(&fallback_icon())
            .pixel_size(16)
            .css_classes(["tab-icon"])
            .build();

        let label = gtk4::Label::builder()
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .xalign(0.0)
            .max_width_chars(20)
            .hexpand(true)
            .css_classes(["tab-title"])
            .build();

        let close_button = gtk4::Button::builder()
            .icon_name("window-close-symbolic")
            .css_classes(vec!["flat", "circular", "tab-close"])
            .valign(gtk4::Align::Center)
            .build();

        let audio_button = gtk4::Button::builder()
            .css_classes(vec!["flat", "circular", "tab-audio"])
            .valign(gtk4::Align::Center)
            .visible(false)
            .build();

        let spinner = libadwaita::Spinner::builder()
            .width_request(16)
            .height_request(16)
            .visible(false)
            .build();
        box_container.append(&favicon);
        box_container.append(&spinner);
        box_container.append(&label);
        box_container.append(&audio_button);
        box_container.append(&close_button);
        row.set_child(Some(&box_container));

        let secondary = gtk4::GestureClick::builder()
            .button(gtk4::gdk::BUTTON_SECONDARY)
            .build();
        let (weak, names) = (row.downgrade(), folders.clone());
        secondary.connect_pressed(move |gesture, _, x, y| {
            if let Some(row) = weak.upgrade() {
                gesture.set_state(gtk4::EventSequenceState::Claimed);
                show_context_menu(&row, &names, Some((x, y)));
            }
        });
        row.add_controller(secondary);
        let keys = gtk4::EventControllerKey::new();
        let weak = row.downgrade();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let menu_key = key == gtk4::gdk::Key::Menu
                || (key == gtk4::gdk::Key::F10
                    && modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK));
            if menu_key && let Some(row) = weak.upgrade() {
                show_context_menu(&row, &folders, None);
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        row.add_controller(keys);

        let item = Self {
            row,
            id: id.to_string(),
            private,
            icon: favicon,
            spinner,
            audio_button,
            close_button,
            label,
            name: Default::default(),
            unloaded: Default::default(),
            split: Default::default(),
        };
        item.update(title, false);
        item.set_audio(false, false);
        item.set_favicon(None);
        item
    }

    pub fn row(&self) -> &gtk4::ListBoxRow {
        &self.row
    }

    pub fn update(&self, title: &str, loading: bool) {
        let accessible_title = if title.trim().is_empty() {
            crate::i18n::tr("Untitled tab")
        } else {
            title
        };
        let close_label = crate::i18n::tr("Close {accessible_title}")
            .replace("{accessible_title}", accessible_title);
        // A private tab says so to people who cannot see its icon.
        let row_label = if self.private {
            crate::i18n::tr("{accessible_title} (private tab)")
                .replace("{accessible_title}", accessible_title)
        } else {
            accessible_title.to_owned()
        };
        self.label.set_label(title);
        *self.name.borrow_mut() = row_label;
        self.show_name();
        self.row
            .update_state(&[gtk4::accessible::State::Busy(loading)]);
        self.close_button.set_tooltip_text(Some(&close_label));
        self.close_button
            .update_property(&[gtk4::accessible::Property::Label(&close_label)]);
        self.icon.set_visible(!loading);
        self.spinner.set_visible(loading);
    }

    /// Fades the row of a tab whose page was unloaded to save memory, and
    /// says so in its tooltip and accessible name.
    pub fn set_unloaded(&self, unloaded: bool) {
        self.unloaded.set(unloaded);
        if unloaded {
            self.row.add_css_class("unloaded");
        } else {
            self.row.remove_css_class("unloaded");
        }
        self.show_name();
    }

    /// Marks the row of a tab that is in the split view, and says so in
    /// its tooltip and accessible name.
    pub fn set_split(&self, split: bool) {
        self.split.set(split);
        if split {
            self.row.add_css_class("split");
        } else {
            self.row.remove_css_class("split");
        }
        self.show_name();
    }

    fn show_name(&self) {
        let name = self.name.borrow();
        let mut label = name.clone();
        if self.split.get() {
            label.push_str(crate::i18n::tr(" (in split view)"));
        }
        if self.unloaded.get() {
            label.push_str(crate::i18n::tr(" (unloaded, loads when shown)"));
        }
        self.row.set_tooltip_text(Some(&label));
        self.row
            .update_property(&[gtk4::accessible::Property::Label(&label)]);
    }

    /// Indents the row of a tab that is inside a folder.
    pub fn set_nested(&self, nested: bool) {
        if nested {
            self.row.add_css_class("nested");
        } else {
            self.row.remove_css_class("nested");
        }
    }

    /// Shows the site icon, or the generic page icon when there is none.
    pub fn set_favicon(&self, favicon: Option<&gtk4::gdk::Texture>) {
        match favicon {
            Some(texture) => self.icon.set_paintable(Some(texture)),
            None if self.private => self.icon.set_from_gicon(&private_icon()),
            None => self.icon.set_from_gicon(&fallback_icon()),
        }
    }

    /// Shows a speaker button while the page plays sound or is muted.
    pub fn set_audio(&self, playing: bool, muted: bool) {
        let (icon, label) = if muted {
            ("audio-volume-muted-symbolic", "Unmute tab")
        } else {
            ("audio-volume-high-symbolic", "Mute tab")
        };
        self.audio_button.set_icon_name(icon);
        self.audio_button.set_tooltip_text(Some(label));
        self.audio_button
            .update_property(&[gtk4::accessible::Property::Label(label)]);
        self.audio_button.set_visible(playing || muted);
    }

    /// Reports the close and mute buttons, and a middle click as a close.
    pub fn connect_event<F: Fn(&str, TabEvent) + 'static>(&self, f: F) {
        let f = std::rc::Rc::new(f);
        for (button, event) in [
            (&self.close_button, TabEvent::Close),
            (&self.audio_button, TabEvent::ToggleMute),
        ] {
            let id = self.id.clone();
            let f = f.clone();
            button.connect_clicked(move |_| f(&id, event));
        }
        let middle = gtk4::GestureClick::builder()
            .button(gtk4::gdk::BUTTON_MIDDLE)
            .build();
        let id = self.id.clone();
        middle.connect_released(move |gesture, _, _, _| {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            f(&id, TabEvent::Close);
        });
        self.row.add_controller(middle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_names_and_loading_state_follow_the_page() {
        gtk4::test_synced(|| {
            let _guard = crate::test_support::gtk_lock();
            libadwaita::init().unwrap();
            let item = TabItem::new("tab-id", "");
            assert_eq!(item.row.tooltip_text().as_deref(), Some("Untitled tab"));
            assert_eq!(
                item.close_button.tooltip_text().as_deref(),
                Some("Close Untitled tab")
            );
            // The workspace coverage job disables the accessibility backend.
            // The native accessibility CI step runs these checks with GTK_A11Y=test.
            let accessibility = std::env::var("GTK_A11Y").as_deref() != Ok("none");
            if accessibility {
                assert!(gtk4::test_accessible_has_property(
                    &item.row,
                    gtk4::AccessibleProperty::Label
                ));
                assert!(gtk4::test_accessible_has_property(
                    &item.close_button,
                    gtk4::AccessibleProperty::Label
                ));
            }

            item.update("New title", true);
            assert_eq!(
                item.close_button.tooltip_text().as_deref(),
                Some("Close New title")
            );
            if accessibility {
                assert!(gtk4::test_accessible_has_state(
                    &item.row,
                    gtk4::AccessibleState::Busy
                ));
            }
            assert!(item.spinner.is_visible());
            assert!(!item.icon.is_visible());

            item.update("Loaded title", false);
            assert_eq!(item.row.tooltip_text().as_deref(), Some("Loaded title"));

            // An unloaded tab is faded and says why; a new title keeps the note.
            item.set_unloaded(true);
            assert!(item.row.has_css_class("unloaded"));
            item.update("Renamed", false);
            assert_eq!(
                item.row.tooltip_text().as_deref(),
                Some("Renamed (unloaded, loads when shown)")
            );
            item.set_unloaded(false);
            assert!(!item.row.has_css_class("unloaded"));
            assert_eq!(item.row.tooltip_text().as_deref(), Some("Renamed"));

            // A tab in the split view is marked and says so, also unloaded.
            item.set_split(true);
            assert!(item.row.has_css_class("split"));
            assert_eq!(
                item.row.tooltip_text().as_deref(),
                Some("Renamed (in split view)")
            );
            item.set_unloaded(true);
            assert_eq!(
                item.row.tooltip_text().as_deref(),
                Some("Renamed (in split view) (unloaded, loads when shown)")
            );
            item.set_unloaded(false);
            item.set_split(false);
            assert!(!item.row.has_css_class("split"));
            assert_eq!(item.row.tooltip_text().as_deref(), Some("Renamed"));
            item.update("Loaded title", false);
            assert!(!item.spinner.is_visible());
            assert!(item.icon.is_visible());
        });
    }

    #[gtk4::test]
    fn buttons_report_events_and_the_speaker_follows_audio() {
        let _guard = crate::test_support::gtk_lock();
        libadwaita::init().unwrap();
        let item = TabItem::new("tab-7", "Radio");
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = events.clone();
        item.connect_event(move |id, event| seen.borrow_mut().push((id.to_owned(), event)));

        assert!(!item.audio_button.is_visible());
        item.set_audio(true, false);
        assert!(item.audio_button.is_visible());
        assert_eq!(
            item.audio_button.tooltip_text().as_deref(),
            Some("Mute tab")
        );
        item.set_audio(false, true);
        assert!(item.audio_button.is_visible());
        assert_eq!(
            item.audio_button.icon_name().as_deref(),
            Some("audio-volume-muted-symbolic")
        );
        assert_eq!(
            item.audio_button.tooltip_text().as_deref(),
            Some("Unmute tab")
        );
        item.set_audio(false, false);
        assert!(!item.audio_button.is_visible());

        item.audio_button.emit_clicked();
        item.close_button.emit_clicked();
        assert_eq!(
            *events.borrow(),
            [
                ("tab-7".to_owned(), TabEvent::ToggleMute),
                ("tab-7".to_owned(), TabEvent::Close)
            ]
        );
    }

    #[gtk4::test]
    fn context_menu_targets_the_tab_with_known_actions() {
        let _guard = crate::test_support::gtk_lock();
        use gtk4::gio::prelude::*;
        fn collect(model: &gtk4::gio::MenuModel, found: &mut Vec<(String, String, String)>) {
            for index in 0..model.n_items() {
                let text = |name: &str| {
                    model
                        .item_attribute_value(index, name, None)
                        .and_then(|value| value.str().map(str::to_owned))
                };
                if let (Some(action), Some(target)) = (text("action"), text("target")) {
                    found.push((text("label").unwrap_or_default(), action, target));
                }
                for link in ["section", "submenu"] {
                    if let Some(linked) = model.item_link(index, link) {
                        collect(&linked, found);
                    }
                }
            }
        }
        let folders = vec![
            ("f-work".to_owned(), "Work".to_owned()),
            ("f-read".to_owned(), "Reading".to_owned()),
        ];
        let mut items = Vec::new();
        collect(
            context_menu("tab-9", &folders, true, false).upcast_ref(),
            &mut items,
        );
        let actions: Vec<&str> = items.iter().map(|(_, action, _)| action.as_str()).collect();
        assert_eq!(
            actions,
            [
                "win.tab_reload",
                "win.tab_duplicate",
                "win.tab_toggle_mute",
                "win.tab_unload",
                "win.tab_split",
                "win.tab_copy_address",
                "win.tab_pin",
                "win.tab_move_workspace",
                "win.tab_move_1",
                "win.tab_move_2",
                "win.tab_move_3",
                "win.tab_move_4",
                "win.tab_move_5",
                "win.tab_to_folder",
                "win.tab_to_folder",
                "win.tab_new_folder",
                "win.tab_leave_folder",
                "win.tab_close",
                "win.tab_close_others",
            ]
        );
        // A folder item names the tab and the folder; the others the tab.
        assert_eq!(
            items[13],
            (
                "Work".to_owned(),
                "win.tab_to_folder".to_owned(),
                "tab-9\nf-work".to_owned()
            )
        );
        assert_eq!(items[14].2, "tab-9\nf-read");
        for (index, (_, _, target)) in items.iter().enumerate() {
            if index != 13 && index != 14 {
                assert_eq!(target, "tab-9");
            }
        }
        // A tab outside a folder has no way out of one.
        let mut loose = Vec::new();
        collect(
            context_menu("tab-9", &[], false, true).upcast_ref(),
            &mut loose,
        );
        // A tab in the split view offers to close it.
        assert!(
            loose
                .iter()
                .any(|(label, action, _)| label == "Close Split View" && action == "win.tab_split")
        );
        assert!(
            items.iter().any(
                |(label, action, _)| label == "Open in Split View" && action == "win.tab_split"
            )
        );
        assert!(
            !loose
                .iter()
                .any(|(_, action, _)| action == "win.tab_leave_folder")
        );
        assert_eq!(
            loose
                .iter()
                .filter(|(_, action, _)| action == "win.tab_to_folder")
                .count(),
            0
        );
        assert!(
            loose
                .iter()
                .any(|(_, action, _)| action == "win.tab_new_folder")
        );
        let item = TabItem::new("tab-n", "Nested");
        item.set_nested(true);
        assert!(item.row.has_css_class("nested"));
        item.set_nested(false);
        assert!(!item.row.has_css_class("nested"));
    }

    #[gtk4::test]
    fn private_tabs_are_marked_for_the_eye_and_for_assistive_technology() {
        let _guard = crate::test_support::gtk_lock();
        libadwaita::init().unwrap();
        let item = TabItem::with_privacy("tab-p", "Bank", true, FolderNames::default());
        assert!(item.row.has_css_class("private-tab"));
        assert_eq!(
            item.row.tooltip_text().as_deref(),
            Some("Bank (private tab)")
        );
        assert_eq!(
            item.close_button.tooltip_text().as_deref(),
            Some("Close Bank")
        );
        item.update("", true);
        assert_eq!(
            item.row.tooltip_text().as_deref(),
            Some("Untitled tab (private tab)")
        );
        item.set_favicon(None);
        let ordinary = TabItem::new("tab-o", "Bank");
        assert!(!ordinary.row.has_css_class("private-tab"));
        assert_eq!(ordinary.row.tooltip_text().as_deref(), Some("Bank"));
    }
}
