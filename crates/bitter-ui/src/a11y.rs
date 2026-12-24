//! The names that a screen reader says.

use gtk4::prelude::*;
use libadwaita as adw;

/// Names a widget that shows no text of its own. `name` is already
/// translated.
pub fn name(widget: &impl IsA<gtk4::Widget>, name: &str) {
    widget
        .upcast_ref::<gtk4::Widget>()
        .update_property(&[gtk4::accessible::Property::Label(name)]);
}

/// Names the items of a menu by the text they show. GTK 4.22 (Ubuntu 26.04)
/// refers to the label in the item, which gives no text because it is only
/// there for the eye, and that reference comes before a name.
pub fn name_menu(menu: &impl IsA<gtk4::Popover>) {
    fn name_items(widget: &gtk4::Widget) {
        let mut child = widget.first_child();
        while let Some(current) = child {
            // The type is private to GTK.
            if current.type_().name() == "GtkModelButton"
                && let Some(text) = current.property::<Option<String>>("text")
            {
                current.reset_relation(gtk4::AccessibleRelation::LabelledBy);
                name(&current, &text);
            }
            name_items(&current);
            child = current.next_sibling();
        }
    }
    menu.upcast_ref::<gtk4::Popover>()
        .connect_map(|menu| name_items(menu.upcast_ref()));
}

/// Names the items of the menu that a button opens.
pub fn name_menu_of(button: &gtk4::MenuButton) {
    if let Some(menu) = button.popover() {
        name_menu(&menu);
    }
}

/// Names the list in a group of rows that has no title on the screen. The
/// name of the group itself does not reach a screen reader there.
pub fn name_rows(group: &adw::PreferencesGroup, value: &str) {
    fn list_in(widget: &gtk4::Widget) -> Option<gtk4::ListBox> {
        if let Some(list) = widget.downcast_ref::<gtk4::ListBox>() {
            return Some(list.clone());
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            if let Some(list) = list_in(&current) {
                return Some(list);
            }
            child = current.next_sibling();
        }
        None
    }
    if let Some(list) = list_in(group.upcast_ref()) {
        name(&list, value);
    }
}
