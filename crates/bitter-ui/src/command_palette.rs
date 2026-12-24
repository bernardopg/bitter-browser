use crate::commands::{self, Command};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub struct CommandPalette {
    window: adw::Dialog,
    parent: gtk4::glib::WeakRef<gtk4::Window>,
    search_entry: gtk4::SearchEntry,
    list_box: gtk4::ListBox,
    visible_commands: Rc<RefCell<Vec<&'static Command>>>,
}

impl CommandPalette {
    pub fn new(parent: &impl IsA<gtk4::Window>) -> Self {
        let window = adw::Dialog::builder()
            .title(crate::i18n::tr("Command Palette"))
            .content_width(640)
            .content_height(420)
            .css_classes(vec!["command-palette"])
            .build();

        let box_container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(8)
            .margin_start(12)
            .margin_end(12)
            .margin_top(12)
            .margin_bottom(12)
            .build();

        let search_entry = gtk4::SearchEntry::builder()
            .placeholder_text(crate::i18n::tr("Search browser commands"))
            .hexpand(true)
            .build();
        crate::a11y::name(&search_entry, crate::i18n::tr("Search browser commands"));

        let list_box = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::Single)
            .css_classes(vec!["boxed-list"])
            // The card ends at its last row instead of filling the window.
            .valign(gtk4::Align::Start)
            .build();
        list_box.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Commands",
        ))]);
        let empty = gtk4::Label::builder()
            .label(crate::i18n::tr("No commands match"))
            .css_classes(["secondary-text", "command-palette-empty"])
            .build();
        list_box.set_placeholder(Some(&empty));

        let scrolled_window = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .vexpand(true)
            .child(&list_box)
            .build();

        box_container.append(&search_entry);
        box_container.append(&scrolled_window);
        window.set_child(Some(&box_container));

        let visible_commands = Rc::new(RefCell::new(Vec::new()));
        rebuild_command_rows(&list_box, &visible_commands, "");

        let key_controller = gtk4::EventControllerKey::new();
        key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let window_clone = window.downgrade();
        key_controller.connect_key_pressed(move |_, keyval, _, _| {
            if keyval == gtk4::gdk::Key::Escape
                && let Some(window) = window_clone.upgrade()
            {
                window.force_close();
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        window.add_controller(key_controller);

        let visible_commands_clone = visible_commands.clone();
        let list_box_clone = list_box.clone();
        search_entry.connect_search_changed(move |entry| {
            rebuild_command_rows(
                &list_box_clone,
                &visible_commands_clone,
                entry.text().as_str(),
            );
        });

        let key_controller_entry = gtk4::EventControllerKey::new();
        let list_box_clone = list_box.clone();
        key_controller_entry.connect_key_pressed(move |_, keyval, _, _| {
            if keyval == gtk4::gdk::Key::Down || keyval == gtk4::gdk::Key::Up {
                list_box_clone.grab_focus();
                return gtk4::glib::Propagation::Proceed;
            }

            if (keyval == gtk4::gdk::Key::Return || keyval == gtk4::gdk::Key::KP_Enter)
                && let Some(row) = list_box_clone.selected_row()
            {
                row.activate();
                return gtk4::glib::Propagation::Stop;
            }

            gtk4::glib::Propagation::Proceed
        });
        search_entry.add_controller(key_controller_entry);
        // The entry handles Enter itself, so the key controller never sees it.
        let list_box_clone = list_box.clone();
        search_entry.connect_activate(move |_| {
            let row = list_box_clone
                .selected_row()
                .or_else(|| list_box_clone.row_at_index(0));
            if let Some(row) = row {
                row.activate();
            }
        });

        Self {
            window,
            parent: parent.as_ref().downgrade(),
            search_entry,
            list_box,
            visible_commands,
        }
    }

    pub fn show(&self) {
        self.search_entry.set_text("");
        rebuild_command_rows(&self.list_box, &self.visible_commands, "");
        let Some(parent) = self.parent.upgrade() else {
            return;
        };
        self.window.present(Some(&parent));
        self.search_entry.grab_focus();
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.window.root().is_some()
    }

    /// Opens the palette, types `query` and presses Enter, as a person
    /// does: the first command that matches runs. Returns its id.
    #[cfg(test)]
    pub fn run(&self, query: &str) -> Option<&'static str> {
        self.show();
        self.search_entry.set_text(query);
        // `search-changed` is delayed; rebuild the way its handler does.
        rebuild_command_rows(&self.list_box, &self.visible_commands, query);
        let first = self.visible_commands.borrow().first().map(|c| c.id);
        self.search_entry.emit_activate();
        first
    }

    pub fn connect_command_activated<F: Fn(&str) + 'static>(&self, f: F) {
        let visible_commands = self.visible_commands.clone();
        let window = self.window.downgrade();
        self.list_box.connect_row_activated(move |_, row| {
            let index = row.index() as usize;
            let id = visible_commands
                .borrow()
                .get(index)
                .map(|command| command.id);
            if let Some(id) = id {
                if let Some(window) = window.upgrade() {
                    window.force_close();
                }
                f(id);
            }
        });
    }
}

fn rebuild_command_rows(
    list_box: &gtk4::ListBox,
    visible_commands: &Rc<RefCell<Vec<&'static Command>>>,
    query: &str,
) {
    while let Some(row) = list_box.row_at_index(0) {
        list_box.remove(&row);
    }
    let matches = commands::search(query);
    for command in &matches {
        list_box.append(&build_command_row(command));
    }
    *visible_commands.borrow_mut() = matches;
    if let Some(row) = list_box.row_at_index(0) {
        list_box.select_row(Some(&row));
    }
}

fn build_command_row(command: &Command) -> gtk4::ListBoxRow {
    let row = adw::ActionRow::builder()
        .title(crate::i18n::tr(command.title))
        .activatable(true)
        .build();
    let icon = gtk4::Image::builder()
        .icon_name(command.icon)
        .pixel_size(16)
        .build();
    row.add_prefix(&icon);
    let shortcut = command.shortcut();
    if !shortcut.is_empty() {
        let shortcut = gtk4::Label::builder()
            .label(shortcut)
            .css_classes(vec!["secondary-text", "caption"])
            .build();
        row.add_suffix(&shortcut);
    }
    row.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::gtk_lock;

    #[gtk4::test]
    fn shortcuts_and_the_empty_list_are_readable() {
        let _guard = gtk_lock();
        // Colors do not depend on the display; popovers do not map on a
        // headless Weston without a seat, so the measure runs on X11.
        if crate::test_support::skipped_on_wayland("contrast is measured on X11") {
            return;
        }
        adw::init().unwrap();
        let parent = adw::Window::new();
        parent.present();
        let palette = CommandPalette::new(&parent);
        palette.show();
        let shown = palette.window.clone();
        assert!(crate::test_support::wait_until(
            std::time::Duration::from_secs(5),
            || shown.is_mapped()
        ));
        // The palette's window draws `@window_bg_color`, as `.background`
        // does; the measure sees only what the window's children draw.
        palette.window.child().unwrap().add_css_class("background");
        rebuild_command_rows(&palette.list_box, &palette.visible_commands, "zoom");
        crate::contrast::assert_secondary_text_readable("command palette", &palette.list_box);
        rebuild_command_rows(&palette.list_box, &palette.visible_commands, "nothing");
        crate::contrast::assert_secondary_text_readable(
            "command palette, empty",
            &palette.list_box,
        );
        palette.window.force_close();
        parent.destroy();
    }

    /// A palette left open when its window goes is destroyed with it:
    /// modal, it would keep the keys of every other window.
    #[gtk4::test]
    fn the_palette_closes_with_its_window() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        let parent = adw::Window::new();
        parent.present();
        let palette = CommandPalette::new(&parent);
        palette.show();
        assert!(palette.is_open());
        let shown = palette.window.downgrade();
        drop(palette);
        // The window's last reference goes, as the browser's does.
        parent.destroy();
        drop(parent);
        assert!(crate::test_support::wait_until(
            std::time::Duration::from_secs(5),
            || shown.upgrade().is_none_or(|window| !window.is_visible())
        ));
        assert!(
            !gtk4::Window::list_toplevels()
                .iter()
                .any(|window| window.is_visible() && window.has_css_class("command-palette"))
        );
    }

    #[gtk4::test]
    fn palette_filters_selects_and_runs_commands() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        let parent = adw::Window::new();
        parent.present();
        let palette = CommandPalette::new(&parent);
        let ran = Rc::new(RefCell::new(Vec::new()));
        let seen = ran.clone();
        palette.connect_command_activated(move |id| seen.borrow_mut().push(id.to_owned()));

        palette.show();
        assert!(palette.is_open());
        assert_eq!(palette.window.root(), parent.root());
        let all = palette.visible_commands.borrow().len();
        assert_eq!(all, commands::search("").len());
        assert_eq!(palette.list_box.selected_row().unwrap().index(), 0);

        // `search-changed` is delayed; rebuild the way its handler does.
        rebuild_command_rows(&palette.list_box, &palette.visible_commands, "zoom");
        let titles: Vec<_> = palette
            .visible_commands
            .borrow()
            .iter()
            .map(|command| command.title)
            .collect();
        assert_eq!(titles, ["Zoom In", "Zoom Out", "Reset Zoom"]);
        assert!(palette.list_box.row_at_index(3).is_none());

        palette.list_box.row_at_index(1).unwrap().activate();
        assert_eq!(*ran.borrow(), ["zoom_out"]);
        assert!(crate::test_support::wait_until(
            std::time::Duration::from_secs(3),
            || !palette.is_open()
        ));

        rebuild_command_rows(&palette.list_box, &palette.visible_commands, "nothing");
        assert!(palette.visible_commands.borrow().is_empty());
        assert!(palette.list_box.selected_row().is_none());
        // Enter with no match runs nothing.
        palette.search_entry.emit_activate();
        assert_eq!(ran.borrow().len(), 1);

        // Showing the palette again starts from the full list.
        palette.show();
        assert_eq!(palette.visible_commands.borrow().len(), all);
        palette.search_entry.emit_activate();
        assert_eq!(ran.borrow().last().map(String::as_str), Some("new_tab"));
        parent.destroy();
    }
}
