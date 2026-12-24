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
