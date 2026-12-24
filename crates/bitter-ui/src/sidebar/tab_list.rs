use crate::sidebar::tab_item::{TabEvent, TabItem};
use bitter_core::session::{FolderColor, SavedFolder, WorkspaceId};
use gtk4::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// One row of a workspace's list, top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// A folder header.
    Folder {
        folder: SavedFolder,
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

struct Pair {
    list: gtk4::ListBox,
    wrapper: gtk4::ListBoxRow,
    cells: [(gtk4::ListBox, gtk4::ListBoxRow, i32); 2],
}

pub struct TabList {
    pair: RefCell<Option<Pair>>,
    stack: gtk4::Stack,
    lists: [gtk4::ListBox; 5],
    items: RefCell<HashMap<String, TabItem>>,
    folders: [FolderNames; 5],
}

/// The menu of a folder header. Each item targets the folder by its id.
fn folder_menu(id: &str, pinned: bool) -> gtk4::gio::Menu {
    use gtk4::gio::{Menu, MenuItem};
    let menu = Menu::new();
    for items in [
        &[
            ("New Tab in Folder", "folder_new_tab"),
            ("Open All Tabs", "folder_open_all"),
            ("Customize Folder…", "folder_customize"),
            (
                if pinned { "Unpin Folder" } else { "Pin Folder" },
                "folder_pin",
            ),
        ][..],
        &[("Delete Folder", "folder_delete")],
    ] {
        let section = Menu::new();
        for (label, action) in items {
            let item = MenuItem::new(Some(crate::i18n::tr(label)), None);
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

/// The header row of a folder: an arrow, the name and the number of tabs.
fn folder_row(folder: &SavedFolder, count: usize) -> gtk4::ListBoxRow {
    let (id, name, collapsed, pinned) = (&folder.id, &folder.name, folder.collapsed, folder.pinned);
    let row = gtk4::ListBoxRow::builder()
        .name(format!("{FOLDER_PREFIX}{id}"))
        .selectable(false)
        .activatable(true)
        .css_classes(["tab-folder"])
        .build();
    row.add_css_class(match folder.color {
        FolderColor::Neutral => "folder-neutral",
        FolderColor::Blue => "folder-blue",
        FolderColor::Green => "folder-green",
        FolderColor::Amber => "folder-amber",
        FolderColor::Rose => "folder-rose",
        FolderColor::Violet => "folder-violet",
    });
    let content = gtk4::Box::builder()
        .spacing(5)
        .margin_start(7)
        .margin_end(7)
        .build();
    content.append(&gtk4::Image::from_icon_name(if collapsed {
        "pan-end-symbolic"
    } else {
        "pan-down-symbolic"
    }));
    if let Some(icon) = &folder.icon {
        content.append(
            &gtk4::Label::builder()
                .label(icon)
                .width_chars(2)
                .max_width_chars(2)
                .ellipsize(gtk4::pango::EllipsizeMode::End)
                .css_classes(["folder-icon"])
                .build(),
        );
    } else {
        let icon = gtk4::Image::from_icon_name(if collapsed {
            "folder-symbolic"
        } else {
            "folder-open-symbolic"
        });
        icon.add_css_class("folder-icon");
        content.append(&icon);
    }
    content.append(
        &gtk4::Label::builder()
            .label(name)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["tab-folder-name"])
            .build(),
    );
    if pinned {
        let pin = gtk4::Image::from_icon_name("view-pin-symbolic");
        pin.set_pixel_size(12);
        pin.set_tooltip_text(Some(crate::i18n::tr("Pinned folder")));
        content.append(&pin);
    }
    content.append(
        &gtk4::Label::builder()
            .label(count.to_string())
            .css_classes(["secondary-text", "numeric", "caption"])
            .build(),
    );
    let options = gtk4::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(crate::i18n::tr("Folder Options"))
        .menu_model(&folder_menu(id, pinned))
        .css_classes(["flat", "folder-options"])
        .valign(gtk4::Align::Center)
        .build();
    crate::a11y::name_menu_of(&options);
    content.append(&options);
    row.set_child(Some(&content));
    let state = crate::i18n::tr(if collapsed { "collapsed" } else { "expanded" });
    let tabs = if count == 1 {
        crate::i18n::tr("1 tab").to_owned()
    } else {
        crate::i18n::tr("{count} tabs").replace("{count}", &count.to_string())
    };
    let kind = crate::i18n::tr(if pinned { "Pinned folder" } else { "Folder" });
    let label = format!("{kind} {name}, {tabs}, {state}");
    row.set_tooltip_text(Some(&format!("{name} · {tabs}")));
    row.update_property(&[gtk4::accessible::Property::Label(&label)]);
    row.update_state(&[gtk4::accessible::State::Expanded(Some(!collapsed))]);

    let secondary = gtk4::GestureClick::builder()
        .button(gtk4::gdk::BUTTON_SECONDARY)
        .build();
    let weak = options.downgrade();
    secondary.connect_pressed(move |gesture, _, _, _| {
        if let Some(options) = weak.upgrade() {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            options.popup();
        }
    });
    row.add_controller(secondary);
    let keys = gtk4::EventControllerKey::new();
    let weak = options.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let menu_key = key == gtk4::gdk::Key::Menu
            || (key == gtk4::gdk::Key::F10
                && modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK));
        if menu_key && let Some(options) = weak.upgrade() {
            options.popup();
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
            crate::a11y::name(&list, crate::i18n::tr("Tabs"));
            stack.add_named(&list, Some(Self::name(workspace)));
            list
        });
        Self {
            pair: RefCell::default(),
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
            WorkspaceId::Third => "third",
            WorkspaceId::Fourth => "fourth",
            WorkspaceId::Fifth => "fifth",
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
        if self
            .pair
            .borrow()
            .as_ref()
            .is_some_and(|pair| pair.list == *list)
        {
            self.unpair();
        }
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
                Row::Folder { folder, count } => {
                    names.push((folder.id.clone(), folder.name.clone()));
                    list.append(&folder_row(folder, *count));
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

    // Keep the real tab rows, including their menus, audio and close controls.
    // Their original positions matter when a pair spans two folders.
    pub fn unpair(&self) {
        let Some(mut pair) = self.pair.take() else {
            return;
        };
        pair.list.remove(&pair.wrapper);
        pair.cells.sort_by_key(|cell| cell.2);
        for (cell, row, index) in pair.cells {
            let selected = row.is_selected();
            cell.unselect_all();
            cell.remove(&row);
            pair.list.insert(&row, index);
            if selected {
                pair.list.select_row(Some(&row));
            }
        }
    }

    pub fn pair(&self, left: &str, right: &str) {
        self.unpair();
        let items = self.items.borrow();
        let (Some(a), Some(b)) = (items.get(left), items.get(right)) else {
            return;
        };
        let (a, b) = (a.row(), b.row());
        if a == b || !a.get_visible() || !b.get_visible() || a.parent() != b.parent() {
            return;
        }
        let Some(list) = a.parent().and_downcast::<gtk4::ListBox>() else {
            return;
        };
        let indices = [a.index(), b.index()];
        let content = gtk4::Box::builder()
            .homogeneous(true)
            .spacing(2)
            .css_classes(["split-row"])
            .build();
        let wrapper = gtk4::ListBoxRow::builder()
            .activatable(false)
            .selectable(false)
            .child(&content)
            .build();
        crate::a11y::name(&wrapper, crate::i18n::tr("Split view"));
        let cells = [(a, indices[0]), (b, indices[1])].map(|(row, index)| {
            let selected = row.is_selected();
            if selected {
                list.unselect_all();
            }
            list.remove(row);
            let cell = gtk4::ListBox::builder().css_classes(["tab-list"]).build();
            crate::a11y::name(&cell, crate::i18n::tr("Split view"));
            cell.append(row);
            if selected {
                cell.select_row(Some(row));
            }
            let weak = list.downgrade();
            cell.connect_row_selected(move |_, row| {
                if let (Some(list), Some(row)) = (weak.upgrade(), row) {
                    list.emit_by_name::<()>("row-selected", &[row]);
                }
            });
            content.append(&cell);
            (cell, row.clone(), index)
        });
        list.insert(&wrapper, indices[0].min(indices[1]));
        self.pair.replace(Some(Pair {
            list,
            wrapper,
            cells,
        }));
    }

    pub fn show(&self, workspace: WorkspaceId, id: &str) {
        let row = self.items.borrow().get(id).map(|item| item.row().clone());
        self.stack.set_visible_child_name(Self::name(workspace));
        if let Some(row) = row {
            let list = &self.lists[workspace.index()];
            if let Some(pair) = self
                .pair
                .borrow()
                .as_ref()
                .filter(|pair| pair.list == *list)
            {
                for (cell, child, _) in &pair.cells {
                    if child != &row {
                        cell.unselect_all();
                    }
                }
            }
            if let Some(parent) = row.parent().and_downcast::<gtk4::ListBox>() {
                if parent != *list {
                    list.unselect_all();
                }
                parent.select_row(Some(&row));
            }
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

    pub fn set_unloaded(&self, id: &str, unloaded: bool) {
        if let Some(item) = self.items.borrow().get(id) {
            item.set_unloaded(unloaded);
        }
    }

    pub fn set_split(&self, id: &str, split: bool) {
        if let Some(item) = self.items.borrow().get(id) {
            item.set_split(split);
        }
    }

    pub fn set_audio(&self, id: &str, playing: bool, muted: bool) {
        if let Some(item) = self.items.borrow().get(id) {
            item.set_audio(playing, muted);
        }
    }

    /// Reports a tab selected in the list. The callback may move the
    /// keyboard to the tab's page; when an arrow key selected the tab, the
    /// keyboard comes back to its row, for the next arrow key.
    pub fn connect_selected(&self, callback: impl Fn(&str) + 'static) {
        let callback = Rc::new(callback);
        for list in &self.lists {
            let callback = callback.clone();
            list.connect_row_selected(move |_, row| {
                if let Some(row) = row {
                    let walking = row.has_focus();
                    callback(&row.widget_name());
                    if walking {
                        row.grab_focus();
                    }
                }
            });
        }
    }

    /// Reports a click or Enter on a tab.
    pub fn connect_activated(&self, callback: impl Fn(&str) + 'static) {
        let callback = Rc::new(callback);
        for list in &self.lists {
            let callback = callback.clone();
            list.connect_row_activated(move |_, row| {
                let name = row.widget_name();
                if !name.starts_with(FOLDER_PREFIX) {
                    callback(&name);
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

    #[cfg(test)]
    pub fn row(&self, id: &str) -> Option<gtk4::ListBoxRow> {
        self.items.borrow().get(id).map(|item| item.row().clone())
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
    fn split_before_mapping_uses_one_row_and_keeps_selection() {
        let _guard = crate::test_support::gtk_lock();
        libadwaita::init().unwrap();
        let list = TabList::new();
        let ws = WorkspaceId::Main;
        for id in ["a", "b", "c"] {
            list.insert(id, id, ws, false, |_, _| {});
        }
        list.pair("c", "a");
        assert!(list.lists[0].row_at_index(2).is_none());
        list.show(ws, "a");
        assert!(list.items.borrow()["a"].row().is_selected());
        list.show(ws, "c");
        assert!(!list.items.borrow()["a"].row().is_selected());
        list.unpair();
        assert_eq!(list.lists[0].selected_row().unwrap().widget_name(), "c");
        assert_eq!(list.lists[0].row_at_index(0).unwrap().widget_name(), "a");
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
    fn the_tab_count_of_a_folder_is_readable_in_every_color() {
        let _guard = crate::test_support::gtk_lock();
        // Colors do not depend on the display; popovers do not map on a
        // headless Weston without a seat, so the measure runs on X11.
        if crate::test_support::skipped_on_wayland("contrast is measured on X11") {
            return;
        }
        libadwaita::init().unwrap();
        let list = TabList::new();
        let rows: Vec<Row> = [
            FolderColor::Neutral,
            FolderColor::Blue,
            FolderColor::Green,
            FolderColor::Amber,
            FolderColor::Rose,
            FolderColor::Violet,
        ]
        .into_iter()
        .enumerate()
        .map(|(index, color)| {
            let mut folder = SavedFolder::new(&format!("f-{index}"), "Folder", false).unwrap();
            folder.color = color;
            Row::Folder {
                folder,
                count: index + 1,
            }
        })
        .collect();
        list.arrange(WorkspaceId::Main, &rows);
        // The sidebar as the window shows it.
        let sidebar = gtk4::Box::builder().css_classes(["sidebar"]).build();
        sidebar.append(list.widget());
        let window = crate::contrast::in_window(&sidebar);
        window.add_css_class("browser-chrome");
        crate::contrast::assert_secondary_text_readable("sidebar folders", &sidebar);
        window.destroy();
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
            folder: SavedFolder::new("f-work", "Work", collapsed).unwrap(),
            count: 2,
        };
        let nested = |id: &str, visible| Row::Tab {
            id: id.into(),
            nested: true,
            visible,
        };
        let empty = Row::Folder {
            folder: SavedFolder::new("f-later", "Later", false).unwrap(),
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
        let menu = folder_menu("f-work", true);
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
                "win.folder_open_all",
                "win.folder_customize",
                "win.folder_pin",
                "win.folder_delete"
            ]
        );
    }
}
