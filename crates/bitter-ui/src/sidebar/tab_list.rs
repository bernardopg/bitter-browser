use crate::sidebar::tab_item::{TabEvent, TabItem};
use bitter_core::session::WorkspaceId;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// One row of a workspace's list, top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// A folder header.
    Folder {
        id: String,
        name: String,
        collapsed: bool,
        /// How many tabs the folder holds.
        count: usize,
    },
    Tab {
        id: String,
        /// Inside a folder: shown indented.
        nested: bool,
        /// False for a tab hidden by its collapsed folder.
        visible: bool,
    },
}

/// The folders of a workspace as `(id, name)`, for the tab menus.
pub type FolderNames = Rc<RefCell<Vec<(String, String)>>>;

const FOLDER_PREFIX: &str = "folder:";

pub struct TabList {
    stack: gtk4::Stack,
    lists: [gtk4::ListBox; 2],
    items: RefCell<HashMap<String, TabItem>>,
    folders: [FolderNames; 2],
}

/// The menu of a folder header. Each item targets the folder by its id.
fn folder_menu(id: &str) -> gtk4::gio::Menu {
    use gtk4::gio::{Menu, MenuItem};
    let menu = Menu::new();
    for items in [
        &[
            ("New Tab in Folder", "folder_new_tab"),
            ("Rename Folder…", "folder_rename"),
        ][..],
        &[("Delete Folder", "folder_delete")],
    ] {
        let section = Menu::new();
        for (label, action) in items {
            let item = MenuItem::new(Some(label), None);
            item.set_action_and_target_value(
                Some(&format!("win.{action}")),
                Some(&id.to_variant()),
            );
            section.append_item(&item);
        }
        menu.append_section(None, &section);
    }
    menu
}

fn show_folder_menu(row: &gtk4::ListBoxRow, id: &str, at: Option<(f64, f64)>) {
    let popover = gtk4::PopoverMenu::from_model(Some(&folder_menu(id)));
    popover.set_parent(row);
    popover.set_has_arrow(false);
    popover.set_halign(gtk4::Align::Start);
    if let Some((x, y)) = at {
        popover.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        gtk4::glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
}

/// The header row of a folder: an arrow, the name and the number of tabs.
fn folder_row(id: &str, name: &str, collapsed: bool, count: usize) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::builder()
        .name(format!("{FOLDER_PREFIX}{id}"))
        .selectable(false)
        .activatable(true)
        .css_classes(["tab-folder"])
        .build();
    let content = gtk4::Box::builder()
        .spacing(8)
        .margin_start(8)
        .margin_end(10)
        .build();
    content.append(&gtk4::Image::from_icon_name(if collapsed {
        "pan-end-symbolic"
    } else {
        "pan-down-symbolic"
    }));
    content.append(&gtk4::Image::from_icon_name(if collapsed {
        "folder-symbolic"
    } else {
        "folder-open-symbolic"
    }));
    content.append(
        &gtk4::Label::builder()
            .label(name)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["tab-folder-name"])
            .build(),
    );
    content.append(
        &gtk4::Label::builder()
            .label(count.to_string())
            .css_classes(["dim-label", "numeric", "caption"])
            .build(),
    );
    row.set_child(Some(&content));
    let state = if collapsed { "collapsed" } else { "expanded" };
    let tabs = if count == 1 {
        "1 tab".to_owned()
    } else {
        format!("{count} tabs")
    };
    let label = format!("Folder {name}, {tabs}, {state}");
    row.set_tooltip_text(Some(&format!("{name} · {tabs}")));
    row.update_property(&[gtk4::accessible::Property::Label(&label)]);
    row.update_state(&[gtk4::accessible::State::Expanded(Some(!collapsed))]);

    let secondary = gtk4::GestureClick::builder()
        .button(gtk4::gdk::BUTTON_SECONDARY)
        .build();
    let (weak, folder) = (row.downgrade(), id.to_owned());
    secondary.connect_pressed(move |gesture, _, x, y| {
        if let Some(row) = weak.upgrade() {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            show_folder_menu(&row, &folder, Some((x, y)));
        }
    });
    row.add_controller(secondary);
    let keys = gtk4::EventControllerKey::new();
    let (weak, folder) = (row.downgrade(), id.to_owned());
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let menu_key = key == gtk4::gdk::Key::Menu
            || (key == gtk4::gdk::Key::F10
                && modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK));
        if menu_key && let Some(row) = weak.upgrade() {
            show_folder_menu(&row, &folder, None);
            return gtk4::glib::Propagation::Stop;
        }
        gtk4::glib::Propagation::Proceed
    });
    row.add_controller(keys);
    row
}

impl TabList {
    pub fn new() -> Self {
        let stack = gtk4::Stack::builder()
            .transition_type(gtk4::StackTransitionType::SlideLeftRight)
            .transition_duration(220)
            .interpolate_size(true)
            .build();
        let lists = WorkspaceId::ALL.map(|workspace| {
            let list = gtk4::ListBox::builder().css_classes(["tab-list"]).build();
            stack.add_named(&list, Some(Self::name(workspace)));
            list
        });
        Self {
            stack,
            lists,
            items: RefCell::new(HashMap::new()),
            folders: Default::default(),
        }
    }

    fn name(workspace: WorkspaceId) -> &'static str {
        match workspace {
            WorkspaceId::Main => "main",
            WorkspaceId::Second => "second",
        }
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.stack.upcast_ref()
    }

    /// Adds a tab row at the end of the workspace's list. Call
    /// [`TabList::arrange`] to put it in its place.
    pub fn insert(
        &self,
        id: &str,
        title: &str,
        workspace: WorkspaceId,
        private: bool,
        event: impl Fn(&str, TabEvent) + 'static,
    ) {
        let item =
            TabItem::with_privacy(id, title, private, self.folders[workspace.index()].clone());
        item.connect_event(event);
        self.lists[workspace.index()].append(item.row());
        self.items.borrow_mut().insert(id.to_owned(), item);
    }

    pub fn remove(&self, workspace: WorkspaceId, id: &str) {
        let item = self.items.borrow_mut().remove(id);
        if let Some(item) = item {
            self.lists[workspace.index()].remove(item.row());
        }
    }

    /// Puts the rows of a workspace in this order, with its folder headers.
    /// The selected tab stays selected.
    pub fn arrange(&self, workspace: WorkspaceId, rows: &[Row]) {
        let list = &self.lists[workspace.index()];
        let selected = list.selected_row();
        // A row removed while selected keeps its own "selected" mark, and
        // the list then refuses to select it again: clear it first.
        list.unselect_all();
        while let Some(row) = list.row_at_index(0) {
            list.remove(&row);
        }
        let items = self.items.borrow();
        let mut names = Vec::new();
        for row in rows {
            match row {
                Row::Folder {
                    id,
                    name,
                    collapsed,
                    count,
                } => {
                    names.push((id.clone(), name.clone()));
                    list.append(&folder_row(id, name, *collapsed, *count));
                }
                Row::Tab {
                    id,
                    nested,
                    visible,
                } => {
                    if let Some(item) = items.get(id) {
                        item.set_nested(*nested);
                        item.row().set_visible(*visible);
                        list.append(item.row());
                    }
                }
            }
        }
        *self.folders[workspace.index()].borrow_mut() = names;
        if let Some(selected) = selected
            && selected.parent().is_some()
        {
            list.select_row(Some(&selected));
        }
    }

    pub fn show(&self, workspace: WorkspaceId, id: &str) {
        let row = self.items.borrow().get(id).map(|item| item.row().clone());
        self.stack.set_visible_child_name(Self::name(workspace));
        if let Some(row) = row {
            self.lists[workspace.index()].select_row(Some(&row));
        }
    }

    pub fn update(&self, id: &str, title: &str, loading: bool) {
        if let Some(item) = self.items.borrow().get(id) {
            item.update(title, loading);
        }
    }

    pub fn set_favicon(&self, id: &str, favicon: Option<&gtk4::gdk::Texture>) {
        if let Some(item) = self.items.borrow().get(id) {
            item.set_favicon(favicon);
        }
    }

    pub fn set_audio(&self, id: &str, playing: bool, muted: bool) {
        if let Some(item) = self.items.borrow().get(id) {
            item.set_audio(playing, muted);
        }
    }

    pub fn connect_selected(&self, callback: impl Fn(&str) + 'static) {
        let callback = Rc::new(callback);
        for list in &self.lists {
            let callback = callback.clone();
            list.connect_row_selected(move |_, row| {
                if let Some(row) = row {
                    callback(&row.widget_name());
                }
            });
        }
    }

    /// Reports a click or Enter on a folder header, to open or close it.
    pub fn connect_folder_activated(&self, callback: impl Fn(WorkspaceId, &str) + 'static) {
        let callback = Rc::new(callback);
        for workspace in WorkspaceId::ALL {
            let callback = callback.clone();
            self.lists[workspace.index()].connect_row_activated(move |_, row| {
                if let Some(folder) = row.widget_name().strip_prefix(FOLDER_PREFIX) {
                    callback(workspace, folder);
                }
            });
        }
    }

    /// The names of the rows of a workspace, top to bottom; folder headers
    /// as `folder:<id>` and hidden rows left out.
    #[cfg(test)]
    pub fn visible_rows(&self, workspace: WorkspaceId) -> Vec<String> {
        let list = &self.lists[workspace.index()];
        (0..)
            .map_while(|index| list.row_at_index(index))
            .filter(|row| row.is_visible())
            .map(|row| row.widget_name().to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn tab(id: &str) -> Row {
        Row::Tab {
            id: id.into(),
            nested: false,
            visible: true,
        }
    }

    #[gtk4::test]
    fn rows_follow_inserts_arrangement_selection_and_removal() {
        let _guard = crate::test_support::gtk_lock();
        libadwaita::init().unwrap();
        let list = TabList::new();
        let selected = Rc::new(RefCell::new(Vec::new()));
        let seen = selected.clone();
        list.connect_selected(move |id| seen.borrow_mut().push(id.to_owned()));
        let events = Rc::new(RefCell::new(Vec::new()));
        for (id, workspace) in [
            ("a", WorkspaceId::Main),
            ("b", WorkspaceId::Main),
            ("c", WorkspaceId::Main),
            ("x", WorkspaceId::Second),
        ] {
            let seen = events.clone();
            list.insert(id, id, workspace, id == "x", move |id, event| {
                seen.borrow_mut().push((id.to_owned(), event))
            });
        }
        assert_eq!(list.visible_rows(WorkspaceId::Main), ["a", "b", "c"]);
        assert_eq!(list.visible_rows(WorkspaceId::Second), ["x"]);

        list.show(WorkspaceId::Main, "b");
        assert_eq!(list.stack.visible_child_name().as_deref(), Some("main"));
        assert_eq!(selected.borrow().last().map(String::as_str), Some("b"));

        // A new order keeps the selection; unknown tabs are ignored.
        list.arrange(
            WorkspaceId::Main,
            &[tab("c"), tab("missing"), tab("a"), tab("b")],
        );
        assert_eq!(list.visible_rows(WorkspaceId::Main), ["c", "a", "b"]);
        assert_eq!(list.lists[0].selected_row().unwrap().widget_name(), "b");

        list.show(WorkspaceId::Second, "x");
        assert_eq!(list.stack.visible_child_name().as_deref(), Some("second"));
        list.show(WorkspaceId::Main, "missing");
        assert_eq!(list.stack.visible_child_name().as_deref(), Some("main"));

        list.update("a", "Renamed", true);
        list.set_audio("a", true, false);
        list.set_favicon("a", None);
        list.update("missing", "Ignored", false);
        list.set_audio("missing", true, true);
        list.set_favicon("missing", None);
        let row = list.lists[0].row_at_index(1).unwrap();
        assert_eq!(row.tooltip_text().as_deref(), Some("Renamed"));

        list.remove(WorkspaceId::Main, "b");
        list.remove(WorkspaceId::Main, "b");
        assert_eq!(list.visible_rows(WorkspaceId::Main), ["c", "a"]);
        assert!(events.borrow().is_empty());
        assert!(list.widget().is::<gtk4::Stack>());
    }

    #[gtk4::test]
    fn folders_show_headers_nest_their_tabs_and_hide_them_when_collapsed() {
        let _guard = crate::test_support::gtk_lock();
        libadwaita::init().unwrap();
        let list = TabList::new();
        for id in ["a", "b", "c"] {
            list.insert(id, id, WorkspaceId::Main, false, |_, _| {});
        }
        let toggled = Rc::new(RefCell::new(Vec::new()));
        let seen = toggled.clone();
        list.connect_folder_activated(move |workspace, id| {
            seen.borrow_mut().push((workspace, id.to_owned()))
        });
        let folder = |collapsed| Row::Folder {
            id: "f-work".into(),
            name: "Work".into(),
            collapsed,
            count: 2,
        };
        let nested = |id: &str, visible| Row::Tab {
            id: id.into(),
            nested: true,
            visible,
        };
        let empty = Row::Folder {
            id: "f-later".into(),
            name: "Later".into(),
            collapsed: false,
            count: 0,
        };
        list.arrange(
            WorkspaceId::Main,
            &[
                folder(false),
                nested("a", true),
                nested("b", true),
                empty.clone(),
                tab("c"),
            ],
        );
        assert_eq!(
            list.visible_rows(WorkspaceId::Main),
            ["folder:f-work", "a", "b", "folder:f-later", "c"]
        );
        assert_eq!(
            *list.folders[0].borrow(),
            [
                ("f-work".to_owned(), "Work".to_owned()),
                ("f-later".to_owned(), "Later".to_owned())
            ]
        );
        let header = list.lists[0].row_at_index(0).unwrap();
        assert!(!header.is_selectable());
        assert_eq!(header.tooltip_text().as_deref(), Some("Work · 2 tabs"));
        assert!(
            list.lists[0]
                .row_at_index(1)
                .unwrap()
                .has_css_class("nested")
        );
        assert!(
            !list.lists[0]
                .row_at_index(4)
                .unwrap()
                .has_css_class("nested")
        );
        assert_eq!(
            list.lists[0]
                .row_at_index(3)
                .unwrap()
                .tooltip_text()
                .as_deref(),
            Some("Later · 0 tabs")
        );

        // A click on the header reports the folder; a tab row does not.
        header.activate();
        list.lists[0].row_at_index(1).unwrap().activate();
        assert_eq!(
            *toggled.borrow(),
            [(WorkspaceId::Main, "f-work".to_owned())]
        );

        // Collapsed: the header stays, its tabs are hidden.
        list.arrange(
            WorkspaceId::Main,
            &[
                folder(true),
                nested("a", false),
                nested("b", false),
                empty,
                tab("c"),
            ],
        );
        assert_eq!(
            list.visible_rows(WorkspaceId::Main),
            ["folder:f-work", "folder:f-later", "c"]
        );

        // The folder menu targets the folder with known actions.
        use gtk4::gio::prelude::*;
        let menu = folder_menu("f-work");
        let mut actions = Vec::new();
        for section in 0..menu.n_items() {
            let items = menu.item_link(section, "section").unwrap();
            for index in 0..items.n_items() {
                let action = items
                    .item_attribute_value(index, "action", None)
                    .and_then(|value| value.str().map(str::to_owned))
                    .unwrap();
                let target = items.item_attribute_value(index, "target", None).unwrap();
                assert_eq!(target.str(), Some("f-work"));
                actions.push(action);
            }
        }
        assert_eq!(
            actions,
            [
                "win.folder_new_tab",
                "win.folder_rename",
                "win.folder_delete"
            ]
        );
    }
}
