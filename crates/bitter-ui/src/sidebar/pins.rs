//! Quick-access pins: a grid of site icons at the top of the sidebar.

use bitter_core::session::SavedPin;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type Activated = Rc<RefCell<Option<Box<dyn Fn(usize, bool)>>>>;

pub struct Pins {
    container: gtk4::Box,
    grid: gtk4::FlowBox,
    icons: RefCell<Vec<gtk4::Stack>>,
    activated: Activated,
}

/// The letter shown for a pin until its site icon is known.
pub fn initial(uri: &str, title: &str) -> String {
    let host = url::Url::parse(uri)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let display = gtk4::glib::hostname_to_unicode(host);
    display
        .as_deref()
        .unwrap_or(host)
        .chars()
        .chain(title.chars())
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().collect())
        .unwrap_or_else(|| "•".to_owned())
}

fn pin_menu(index: usize) -> gtk4::gio::Menu {
    use gtk4::gio::{Menu, MenuItem};
    let menu = Menu::new();
    for (label, action) in [
        ("Open in New Tab", "pin_open_new_tab"),
        ("Customize Pin…", "pin_customize"),
        ("Move Earlier", "pin_move_earlier"),
        ("Move Later", "pin_move_later"),
        ("Remove Pin", "pin_remove"),
    ] {
        let item = MenuItem::new(Some(crate::i18n::tr(label)), None);
        item.set_action_and_target_value(
            Some(&format!("win.{action}")),
            Some(&(index as i32).to_variant()),
        );
        menu.append_item(&item);
    }
    menu
}

fn show_pin_menu(container: &gtk4::Box, button: &gtk4::Button, index: usize) {
    let Some(bounds) = button.compute_bounds(container) else {
        return;
    };
    let popover = gtk4::PopoverMenu::from_model(Some(&pin_menu(index)));
    crate::a11y::name_menu(&popover);
    // Reordering or removing a pin rebuilds the grid. Anchor the menu to
    // the enclosing widget, which stays alive while the action runs.
    popover.set_parent(container);
    popover.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(
        bounds.x() as i32,
        bounds.y() as i32,
        bounds.width() as i32,
        bounds.height() as i32,
    )));
    popover.set_has_arrow(false);
    let host = container.downgrade();
    popover.connect_closed(move |popover| {
        let popover = popover.clone();
        if let Some(host) = host.upgrade() {
            gtk4::glib::idle_add_local_once(move || {
                if popover.parent().as_ref() == Some(host.upcast_ref()) {
                    popover.unparent();
                }
            });
        }
    });
    popover.popup();
}

impl Pins {
    pub fn new() -> Self {
        let grid = gtk4::FlowBox::builder()
            .hexpand(true)
            .selection_mode(gtk4::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(4)
            .max_children_per_line(4)
            .row_spacing(4)
            .column_spacing(4)
            .css_classes(["pins"])
            .build();
        grid.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Quick access",
        ))]);
        let container = gtk4::Box::builder().visible(false).build();
        container.append(&grid);
        Self {
            container,
            grid,
            icons: RefCell::default(),
            activated: Rc::default(),
        }
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.container.upcast_ref()
    }

    /// Reports a pin's position and whether a new tab was asked for
    /// (middle click or Ctrl+click).
    pub fn connect_activated(&self, f: impl Fn(usize, bool) + 'static) {
        self.activated.replace(Some(Box::new(f)));
    }

    /// Shows the pins, including any custom icon. The grid hides when empty.
    pub fn set(&self, pins: &[SavedPin]) {
        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }
        let mut icons = Vec::new();
        for (index, pin) in pins.iter().enumerate() {
            let (uri, title) = (&pin.uri, &pin.title);
            let icon = gtk4::Stack::new();
            if let Some(custom) = &pin.icon {
                icon.add_named(
                    &gtk4::Label::builder()
                        .label(custom)
                        .max_width_chars(3)
                        .ellipsize(gtk4::pango::EllipsizeMode::End)
                        .css_classes(["pin-custom"])
                        .build(),
                    Some("custom"),
                );
            }
            icon.add_named(
                &gtk4::Label::builder()
                    .label(initial(uri, title))
                    .css_classes(["pin-initial"])
                    .build(),
                Some("initial"),
            );
            icon.add_named(&gtk4::Image::builder().pixel_size(18).build(), Some("icon"));
            let button = gtk4::Button::builder()
                .child(&icon)
                .tooltip_text(format!("{title}\n{uri}"))
                .css_classes(["flat", "pin"])
                .build();
            button.update_property(&[gtk4::accessible::Property::Label(
                &crate::i18n::tr("Pin: {title}").replace("{title}", &title.to_string()),
            )]);
            let activated = self.activated.clone();
            button.connect_clicked(move |button| {
                // Ctrl+click asks for a new tab, like a link.
                let control = button
                    .display()
                    .default_seat()
                    .and_then(|seat| seat.keyboard())
                    .is_some_and(|keyboard| {
                        keyboard
                            .modifier_state()
                            .contains(gtk4::gdk::ModifierType::CONTROL_MASK)
                    });
                if let Some(activated) = activated.borrow().as_ref() {
                    activated(index, control);
                }
            });
            let middle = gtk4::GestureClick::builder()
                .button(gtk4::gdk::BUTTON_MIDDLE)
                .build();
            let activated = self.activated.clone();
            middle.connect_released(move |gesture, _, _, _| {
                gesture.set_state(gtk4::EventSequenceState::Claimed);
                if let Some(activated) = activated.borrow().as_ref() {
                    activated(index, true);
                }
            });
            button.add_controller(middle);
            let secondary = gtk4::GestureClick::builder()
                .button(gtk4::gdk::BUTTON_SECONDARY)
                .build();
            let weak = button.downgrade();
            let host = self.container.downgrade();
            secondary.connect_pressed(move |gesture, _, _, _| {
                if let (Some(button), Some(host)) = (weak.upgrade(), host.upgrade()) {
                    gesture.set_state(gtk4::EventSequenceState::Claimed);
                    show_pin_menu(&host, &button, index);
                }
            });
            button.add_controller(secondary);
            let keys = gtk4::EventControllerKey::new();
            let weak = button.downgrade();
            let host = self.container.downgrade();
            keys.connect_key_pressed(move |_, key, _, modifiers| {
                let menu_key = key == gtk4::gdk::Key::Menu
                    || (key == gtk4::gdk::Key::F10
                        && modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK));
                if menu_key && let (Some(button), Some(host)) = (weak.upgrade(), host.upgrade()) {
                    show_pin_menu(&host, &button, index);
                    return gtk4::glib::Propagation::Stop;
                }
                gtk4::glib::Propagation::Proceed
            });
            button.add_controller(keys);
            self.grid.insert(&button, -1);
            icons.push(icon);
        }
        self.icons.replace(icons);
        self.container.set_visible(!pins.is_empty());
    }

    /// Shows a site icon on the pin at `index`.
    pub fn set_icon(&self, index: usize, texture: &gtk4::gdk::Texture) {
        if let Some(stack) = self.icons.borrow().get(index)
            && stack.child_by_name("custom").is_none()
            && let Some(image) = stack
                .child_by_name("icon")
                .and_then(|child| child.downcast::<gtk4::Image>().ok())
        {
            image.set_paintable(Some(texture));
            stack.set_visible_child_name("icon");
        }
    }

    #[cfg(test)]
    pub fn tooltips(&self) -> Vec<String> {
        let mut tooltips = Vec::new();
        let mut child = self.grid.first_child();
        while let Some(widget) = child {
            if let Some(button) = widget.first_child() {
                tooltips.push(button.tooltip_text().unwrap_or_default().to_string());
            }
            child = widget.next_sibling();
        }
        tooltips
    }

    #[cfg(test)]
    fn button(&self, index: usize) -> gtk4::Button {
        let mut child = self.grid.first_child();
        for _ in 0..index {
            child = child.and_then(|widget| widget.next_sibling());
        }
        child
            .and_then(|widget| widget.first_child())
            .and_then(|button| button.downcast::<gtk4::Button>().ok())
            .expect("a pin at this position")
    }

    #[cfg(test)]
    pub fn click(&self, index: usize) {
        self.button(index).emit_clicked();
    }

    /// Opens the menu of the pin at `index` the way a right click does.
    #[cfg(test)]
    pub fn open_menu(&self, index: usize) {
        // A real right click cannot precede the first frame of the grid.
        // Draining pending events alone does not wait for the compositor.
        let button = self.button(index);
        assert!(
            crate::test_support::wait_until(std::time::Duration::from_secs(5), || {
                button.is_mapped() && button.width() > 0 && button.height() > 0
            }),
            "pin {index} was not laid out"
        );
        let controllers = button.observe_controllers();
        let secondary = (0..controllers.n_items())
            .filter_map(|position| controllers.item(position))
            .filter_map(|item| item.downcast::<gtk4::GestureClick>().ok())
            .find(|gesture| gesture.button() == gtk4::gdk::BUTTON_SECONDARY)
            .expect("a right click handler on the pin");
        secondary.emit_by_name::<()>("pressed", &[&1i32, &0f64, &0f64]);
    }

    /// The pin menus inside the quick access area, shown or not.
    #[cfg(test)]
    pub fn open_menus(&self) -> Vec<gtk4::PopoverMenu> {
        fn walk(widget: &gtk4::Widget, found: &mut Vec<gtk4::PopoverMenu>) {
            let mut child = widget.first_child();
            while let Some(current) = child {
                if let Some(menu) = current.downcast_ref::<gtk4::PopoverMenu>() {
                    found.push(menu.clone());
                }
                walk(&current, found);
                child = current.next_sibling();
            }
        }
        let mut found = Vec::new();
        walk(self.container.upcast_ref(), &mut found);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_come_from_the_site_name() {
        assert_eq!(initial("https://www.example.org/", "Example"), "E");
        assert_eq!(initial("https://mail.example.org/", ""), "M");
        assert_eq!(initial("https://ônibus.example/", ""), "Ô");
        assert_eq!(initial("not an address", "título"), "T");
        assert_eq!(initial("https://127.0.0.1:8080/", ""), "1");
        assert_eq!(initial("", ""), "•");
    }

    #[gtk4::test]
    fn the_grid_lists_pins_reports_clicks_and_hides_when_empty() {
        let _guard = crate::test_support::gtk_lock();
        let pins = Pins::new();
        assert!(!pins.widget().is_visible());
        let clicks = Rc::new(RefCell::new(Vec::new()));
        let seen = clicks.clone();
        pins.connect_activated(move |index, new_tab| seen.borrow_mut().push((index, new_tab)));

        pins.set(&[
            SavedPin::new("https://mail.example.test/", "Mail").unwrap(),
            SavedPin::new("https://chat.example.test/", "Chat").unwrap(),
        ]);
        assert!(pins.widget().is_visible());
        assert_eq!(
            pins.tooltips(),
            [
                "Mail\nhttps://mail.example.test/",
                "Chat\nhttps://chat.example.test/"
            ]
        );
        pins.click(1);
        pins.click(0);
        assert_eq!(*clicks.borrow(), [(1, false), (0, false)]);

        // An icon replaces the letter; a position without a pin is ignored.
        let texture = gtk4::gdk::MemoryTexture::new(
            1,
            1,
            gtk4::gdk::MemoryFormat::R8g8b8a8,
            &gtk4::glib::Bytes::from_static(&[0, 0, 0, 255]),
            4,
        );
        pins.set_icon(0, texture.upcast_ref());
        pins.set_icon(9, texture.upcast_ref());
        assert_eq!(
            pins.icons.borrow()[0].visible_child_name().as_deref(),
            Some("icon")
        );
        assert_eq!(
            pins.icons.borrow()[1].visible_child_name().as_deref(),
            Some("initial")
        );

        let mut customized = SavedPin::new("https://www.example.test/", "Example").unwrap();
        customized.icon = Some("🧭".into());
        pins.set(&[customized]);
        pins.set_icon(0, texture.upcast_ref());
        assert_eq!(
            pins.icons.borrow()[0].visible_child_name().as_deref(),
            Some("custom")
        );

        pins.set(&[]);
        assert!(!pins.widget().is_visible());
        assert!(pins.tooltips().is_empty());

        use gtk4::gio::prelude::*;
        let menu = pin_menu(3);
        let actions: Vec<String> = (0..menu.n_items())
            .map(|index| {
                assert_eq!(
                    menu.item_attribute_value(index, "target", None)
                        .and_then(|value| value.get::<i32>()),
                    Some(3)
                );
                menu.item_attribute_value(index, "action", None)
                    .and_then(|value| value.str().map(str::to_owned))
                    .unwrap()
            })
            .collect();
        assert_eq!(
            actions,
            [
                "win.pin_open_new_tab",
                "win.pin_customize",
                "win.pin_move_earlier",
                "win.pin_move_later",
                "win.pin_remove"
            ]
        );
    }
}
