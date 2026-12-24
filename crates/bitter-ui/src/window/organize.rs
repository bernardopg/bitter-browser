//! Organizing the sidebar: folders of tabs in each workspace, quick-access
//! pins shared by the profile, and the profile list.

use super::*;

/// Folder menu actions; each takes the folder id as its parameter.
pub(super) const FOLDER_VERBS: [&str; 5] = [
    "folder_new_tab",
    "folder_open_all",
    "folder_customize",
    "folder_pin",
    "folder_delete",
];
/// Pin menu actions; each takes the pin's position as its parameter.
pub(super) const PIN_VERBS: [&str; 5] = [
    "pin_open_new_tab",
    "pin_customize",
    "pin_move_earlier",
    "pin_move_later",
    "pin_remove",
];

/// The order tabs are kept and shown in: each folder's tabs in folder
/// order, then the tabs outside folders. `folders` holds, for each tab, the
/// id of its folder. Tabs keep their relative order within a group.
pub(super) fn display_order(folders: &[SavedFolder], tabs: &[Option<String>]) -> Vec<usize> {
    let group = |folder: &Option<String>| {
        folder
            .as_ref()
            .and_then(|id| folders.iter().position(|known| known.id == *id))
            .unwrap_or(folders.len())
    };
    let mut order: Vec<usize> = (0..tabs.len()).collect();
    order.sort_by_key(|index| group(&tabs[*index]));
    order
}

/// The sidebar rows for tabs already in display order, as `(id, folder)`.
/// A collapsed folder hides its tabs, except the selected one.
pub(super) fn sidebar_rows(
    folders: &[SavedFolder],
    tabs: &[(String, Option<String>)],
    selected: usize,
) -> Vec<Row> {
    let mut rows = Vec::new();
    for folder in folders {
        let members: Vec<usize> = tabs
            .iter()
            .enumerate()
            .filter(|(_, (_, tab_folder))| tab_folder.as_deref() == Some(folder.id.as_str()))
            .map(|(index, _)| index)
            .collect();
        rows.push(Row::Folder {
            folder: folder.clone(),
            count: members.len(),
        });
        for index in members {
            rows.push(Row::Tab {
                id: tabs[index].0.clone(),
                nested: true,
                visible: !folder.collapsed || index == selected,
            });
        }
    }
    for (id, folder) in tabs {
        if folder.is_none() {
            rows.push(Row::Tab {
                id: id.clone(),
                nested: false,
                visible: true,
            });
        }
    }
    rows
}

/// The host of a web address, without `www.`, for matching a pin to a tab.
fn site_of(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri).ok()?;
    matches!(url.scheme(), "http" | "https")
        .then(|| url.host_str().map(str::to_ascii_lowercase))
        .flatten()
        .map(|host| host.strip_prefix("www.").map(str::to_owned).unwrap_or(host))
}

fn new_folder_id() -> String {
    let id = uuid::Uuid::new_v4().simple().to_string();
    format!("f-{}", &id[..12])
}

impl Browser {
    /// The workspace and position of a folder.
    fn folder_position(&self, id: &str) -> Option<(WorkspaceId, usize)> {
        let all = self.workspaces.borrow();
        WorkspaceId::ALL.into_iter().find_map(|workspace| {
            all[workspace.index()]
                .folders
                .iter()
                .position(|folder| folder.id == id)
                .map(|index| (workspace, index))
        })
    }

    /// Adds a folder to a workspace. Returns its id, or `None` at the limit.
    pub(super) fn add_folder(
        &self,
        workspace: WorkspaceId,
        name: &str,
        icon: Option<String>,
        color: FolderColor,
    ) -> Option<String> {
        let id = {
            let mut all = self.workspaces.borrow_mut();
            let group = &mut all[workspace.index()];
            if group.folders.len() >= MAX_FOLDERS {
                None
            } else {
                let id = new_folder_id();
                let mut folder = SavedFolder::new(&id, name, false)?;
                folder.icon = icon;
                folder.color = color;
                group.folders.push(folder);
                Some(id)
            }
        };
        match &id {
            Some(_) => {
                self.arrange(workspace);
                self.save_snapshot();
            }
            None => self.toast(crate::i18n::tr(
                "This workspace has reached its 50-folder limit.",
            )),
        }
        id
    }

    fn customize_folder(&self, id: &str, name: &str, icon: Option<String>, color: FolderColor) {
        let Some((workspace, index)) = self.folder_position(id) else {
            return;
        };
        {
            let mut all = self.workspaces.borrow_mut();
            let folder = &mut all[workspace.index()].folders[index];
            folder.name = session::clean_name(name, crate::i18n::tr("Folder"));
            folder.icon = icon;
            folder.color = color;
        }
        self.arrange(workspace);
        self.save_snapshot();
    }

    /// Removes a folder. Its tabs stay open, outside folders.
    pub(super) fn delete_folder(&self, id: &str) {
        let Some((workspace, index)) = self.folder_position(id) else {
            return;
        };
        let kept = {
            let mut all = self.workspaces.borrow_mut();
            let group = &mut all[workspace.index()];
            group.folders.remove(index);
            let mut kept = 0;
            for tab in &group.tabs {
                if tab.folder().as_deref() == Some(id) {
                    tab.set_folder(None);
                    kept += 1;
                }
            }
            kept
        };
        self.arrange(workspace);
        self.save_snapshot();
        self.toast(&match kept {
            0 => crate::i18n::tr("Folder deleted").to_owned(),
            1 => crate::i18n::tr("Folder deleted; its tab stays open").to_owned(),
            kept => crate::i18n::tr("Folder deleted; its {kept} tabs stay open")
                .replace("{kept}", &kept.to_string()),
        });
    }

    /// Opens or closes a folder in the sidebar.
    pub(super) fn toggle_folder(&self, workspace: WorkspaceId, id: &str) {
        {
            let mut all = self.workspaces.borrow_mut();
            let Some(folder) = all[workspace.index()]
                .folders
                .iter_mut()
                .find(|folder| folder.id == id)
            else {
                return;
            };
            folder.collapsed = !folder.collapsed;
        }
        self.arrange(workspace);
        self.save_snapshot();
    }

    /// Puts a tab in a folder of its workspace, or takes it out of its
    /// folder with `None`.
    pub(super) fn move_tab_to_folder(&self, tab_id: &str, folder: Option<&str>) {
        let Some((workspace, index)) = self.tab_position(tab_id) else {
            return;
        };
        {
            let all = self.workspaces.borrow();
            let group = &all[workspace.index()];
            if let Some(folder) = folder
                && !group.folders.iter().any(|known| known.id == folder)
            {
                // Folders belong to one workspace.
                return;
            }
            group.tabs[index].set_folder(folder.map(str::to_owned));
        }
        self.arrange(workspace);
        self.save_snapshot();
    }

    pub(super) fn folder_command(self: &Rc<Self>, verb: &str, id: &str) {
        let Some((workspace, index)) = self.folder_position(id) else {
            return;
        };
        match verb {
            "folder_new_tab" => {
                if self.workspaces.borrow()[workspace.index()].tabs.len() >= MAX_TABS {
                    self.toast(crate::i18n::tr(
                        "This workspace has reached its 100-tab limit.",
                    ));
                    return;
                }
                // Show the new tab even if the folder was closed.
                if let Some(folder) = self.workspaces.borrow_mut()[workspace.index()]
                    .folders
                    .iter_mut()
                    .find(|folder| folder.id == id)
                {
                    folder.collapsed = false;
                }
                self.open_tab(
                    workspace,
                    NewTab {
                        uri: HOME_URI,
                        title: home_title(false),
                        index: None,
                        foreground: true,
                        private: false,
                        folder: Some(id.to_owned()),
                    },
                );
                self.focus_address();
            }
            "folder_pin" => {
                {
                    let mut all = self.workspaces.borrow_mut();
                    let folders = &mut all[workspace.index()].folders;
                    folders[index].pinned = !folders[index].pinned;
                    folders.sort_by_key(|folder| !folder.pinned);
                }
                self.arrange(workspace);
                self.save_snapshot();
            }
            "folder_open_all" => {
                let tabs = {
                    let mut all = self.workspaces.borrow_mut();
                    let group = &mut all[workspace.index()];
                    group.folders[index].collapsed = false;
                    group
                        .tabs
                        .iter()
                        .filter(|tab| tab.folder().as_deref() == Some(id))
                        .cloned()
                        .collect::<Vec<_>>()
                };
                self.arrange(workspace);
                if let Some(first) = tabs.first() {
                    self.select_id(&first.id);
                    for tab in &tabs[1..] {
                        self.materialize(tab);
                    }
                } else {
                    self.save_snapshot();
                }
            }
            "folder_customize" => self.customize_folder_dialog(id),
            "folder_delete" => self.delete_folder(id),
            _ => {}
        }
    }

    /// Asks for a name with a small dialog and gives it to `save`.
    fn ask_appearance(
        self: &Rc<Self>,
        heading: &str,
        initial: &str,
        current_icon: Option<&str>,
        color: Option<FolderColor>,
        save: impl Fn(&Rc<Browser>, &str, Option<String>, Option<FolderColor>) + 'static,
    ) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if window.visible_dialog().is_some() {
            return;
        }
        let fields = adw::PreferencesGroup::new();
        crate::a11y::name_rows(&fields, heading);
        let name = adw::EntryRow::builder()
            .name("name-field")
            .title(crate::i18n::tr("Name"))
            .text(initial)
            .activates_default(true)
            .build();
        fields.add(&name);
        let icon = adw::EntryRow::builder()
            .name("icon-field")
            .title(if color.is_some() {
                crate::i18n::tr("Emoji (optional)")
            } else {
                crate::i18n::tr("Emoji (blank uses site icon)")
            })
            .text(current_icon.unwrap_or_default())
            .activates_default(true)
            .build();
        let picker = gtk4::EmojiChooser::new();
        let weak_icon = icon.downgrade();
        picker.connect_emoji_picked(move |_, text| {
            if let Some(icon) = weak_icon.upgrade() {
                icon.set_text(text);
            }
        });
        let emoji = gtk4::MenuButton::builder()
            .icon_name("face-smile-symbolic")
            .tooltip_text(crate::i18n::tr("Choose Emoji"))
            .css_classes(["flat"])
            .valign(gtk4::Align::Center)
            .popover(&picker)
            .build();
        icon.add_suffix(&emoji);
        fields.add(&icon);
        let colors = color.map(|color| {
            let options = FolderColor::ALL.map(FolderColor::name).map(crate::i18n::tr);
            let row = adw::ComboRow::builder()
                .name("color-field")
                .title(crate::i18n::tr("Color"))
                .model(&gtk4::StringList::new(&options))
                .selected(
                    FolderColor::ALL
                        .iter()
                        .position(|value| *value == color)
                        .unwrap_or(0) as u32,
                )
                .build();
            fields.add(&row);
            row
        });
        let alert = adw::AlertDialog::builder()
            .heading(heading)
            .extra_child(&fields)
            .build();
        alert.add_response("cancel", crate::i18n::tr("Cancel"));
        alert.add_response("save", crate::i18n::tr("Save"));
        alert.set_close_response("cancel");
        alert.set_default_response(Some("save"));
        alert.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        alert.set_response_enabled("save", !initial.trim().is_empty());
        let dialog = alert.downgrade();
        name.connect_changed(move |name| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.set_response_enabled("save", !name.text().trim().is_empty());
            }
        });
        alert.set_focus(Some(&name));
        let weak = Rc::downgrade(self);
        alert.connect_response(Some("save"), move |_, _| {
            let text = name.text();
            if let Some(browser) = weak.upgrade()
                && !text.trim().is_empty()
            {
                save(
                    &browser,
                    text.trim(),
                    session::clean_icon(&icon.text()),
                    colors
                        .as_ref()
                        .and_then(|row| FolderColor::ALL.get(row.selected() as usize).copied()),
                );
            }
        });
        self.with_view(|_, view| view.show_link(None));
        alert.present(Some(&window));
    }

    /// Asks for the name of a new folder in the current workspace. With a
    /// tab id, that tab moves into the folder.
    pub(super) fn new_folder_dialog(self: &Rc<Self>, tab: Option<String>) {
        let workspace = match &tab {
            Some(tab) => self.tab_position(tab).map(|(workspace, _)| workspace),
            None => Some(self.workspace.get()),
        };
        let Some(workspace) = workspace else {
            return;
        };
        self.ask_appearance(
            crate::i18n::tr("New Folder"),
            crate::i18n::tr("New folder"),
            None,
            Some(FolderColor::Neutral),
            move |browser, name, icon, color| {
                if let Some(folder) =
                    browser.add_folder(workspace, name, icon, color.unwrap_or_default())
                    && let Some(tab) = &tab
                {
                    browser.move_tab_to_folder(tab, Some(&folder));
                }
            },
        );
    }

    fn customize_folder_dialog(self: &Rc<Self>, id: &str) {
        let Some((workspace, index)) = self.folder_position(id) else {
            return;
        };
        let current = self.workspaces.borrow()[workspace.index()].folders[index].clone();
        let id = id.to_owned();
        self.ask_appearance(
            crate::i18n::tr("Customize Folder"),
            &current.name,
            current.icon.as_deref(),
            Some(current.color),
            move |browser, name, icon, color| {
                browser.customize_folder(&id, name, icon, color.unwrap_or_default());
            },
        );
    }

    /// Shows the profile's pins in the sidebar and asks for their icons.
    pub(super) fn sync_pins(self: &Rc<Self>) {
        let pins = self.pins.borrow().clone();
        self.sidebar.pins().set(&pins);
        let Some(database) = self
            .network
            .website_data_manager()
            .and_then(|data| data.favicon_database())
        else {
            return;
        };
        for (index, pin) in pins.into_iter().enumerate() {
            if pin.icon.is_some() {
                continue;
            }
            let uri = pin.uri;
            let weak = Rc::downgrade(self);
            let wanted = uri.clone();
            database.favicon(&uri, gio::Cancellable::NONE, move |result| {
                // The pins may have changed while the icon was looked up.
                if let Ok(texture) = result
                    && let Some(browser) = weak.upgrade()
                    && browser
                        .pins
                        .borrow()
                        .get(index)
                        .is_some_and(|pin| pin.uri == wanted)
                {
                    browser.sidebar.pins().set_icon(index, &texture);
                }
            });
        }
    }

    /// Pins the tab's page for quick access, or removes its pin.
    pub(super) fn toggle_pin(self: &Rc<Self>, tab: &Tab) {
        if tab.private {
            self.toast(crate::i18n::tr("Private tabs cannot be pinned."));
            return;
        }
        let uri = tab.uri();
        let position = self.pins.borrow().iter().position(|pin| pin.uri == uri);
        let message = match position {
            Some(index) => {
                self.pins.borrow_mut().remove(index);
                "Pin removed"
            }
            None => {
                let Some(pin) =
                    SavedPin::new(&uri, &tab.title()).filter(|_| is_recordable_uri(&uri))
                else {
                    self.toast(crate::i18n::tr("Open a web page to pin it."));
                    return;
                };
                if self.pins.borrow().len() >= MAX_PINS {
                    self.toast(crate::i18n::tr("Quick access is full. Remove a pin first."));
                    return;
                }
                self.pins.borrow_mut().push(pin);
                crate::i18n::tr("Pinned to quick access")
            }
        };
        self.sync_pins();
        self.save_snapshot();
        self.toast(message);
    }

    /// Goes to a pin: the tab of the current workspace already on that
    /// site, or a new tab. `new_tab` always opens one.
    pub(super) fn open_pin(self: &Rc<Self>, index: usize, new_tab: bool) {
        let Some(pin) = self.pins.borrow().get(index).cloned() else {
            return;
        };
        let workspace = self.workspace.get();
        let site = site_of(&pin.uri);
        let open = (!new_tab)
            .then(|| {
                self.workspaces.borrow()[workspace.index()]
                    .tabs
                    .iter()
                    .position(|tab| !tab.private && site.is_some() && site_of(&tab.uri()) == site)
            })
            .flatten();
        match open {
            Some(position) => self.select(workspace, position),
            None => {
                self.new_tab(workspace, &pin.uri, true);
            }
        }
    }

    pub(super) fn pin_command(self: &Rc<Self>, verb: &str, index: usize) {
        let count = self.pins.borrow().len();
        if index >= count {
            return;
        }
        match verb {
            "pin_open_new_tab" => return self.open_pin(index, true),
            "pin_customize" => {
                let pin = self.pins.borrow()[index].clone();
                let uri = pin.uri;
                self.ask_appearance(
                    crate::i18n::tr("Customize Pin"),
                    &pin.title,
                    pin.icon.as_deref(),
                    None,
                    move |browser, title, icon, _| {
                        let mut pins = browser.pins.borrow_mut();
                        let Some(pin) = pins.iter_mut().find(|pin| pin.uri == uri) else {
                            return;
                        };
                        pin.title = session::clean_name(title, &uri);
                        pin.icon = icon;
                        drop(pins);
                        browser.sync_pins();
                        browser.save_snapshot();
                    },
                );
                return;
            }
            "pin_remove" => {
                self.pins.borrow_mut().remove(index);
                self.toast(crate::i18n::tr("Pin removed"));
            }
            "pin_move_earlier" if index > 0 => self.pins.borrow_mut().swap(index, index - 1),
            "pin_move_later" if index + 1 < count => self.pins.borrow_mut().swap(index, index + 1),
            _ => return,
        }
        self.sync_pins();
        self.save_snapshot();
    }

    /// Opens the list of profiles.
    pub(super) fn show_profiles(self: &Rc<Self>) {
        let (Some(window), Some(host)) = (self.window.upgrade(), self.host.clone()) else {
            return;
        };
        if window.visible_dialog().is_none() {
            self.with_view(|_, view| view.show_link(None));
            crate::profiles_dialog::present(&window, host, self.photo.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(id: &str, collapsed: bool) -> SavedFolder {
        SavedFolder::new(id, id, collapsed).unwrap()
    }

    #[test]
    fn tabs_are_ordered_by_folder_then_loose_keeping_their_relative_order() {
        let folders = [folder("f-a", false), folder("f-b", false)];
        let some = |id: &str| Some(id.to_owned());
        let tabs = [
            None,
            some("f-b"),
            some("f-a"),
            None,
            some("f-b"),
            some("f-gone"),
            some("f-a"),
        ];
        assert_eq!(display_order(&folders, &tabs), [2, 6, 1, 4, 0, 3, 5]);
        assert_eq!(display_order(&[], &tabs), [0, 1, 2, 3, 4, 5, 6]);
        assert!(display_order(&folders, &[]).is_empty());
    }

    #[test]
    fn rows_list_folders_with_their_tabs_and_hide_collapsed_ones() {
        let folders = [
            folder("f-a", false),
            folder("f-b", true),
            folder("f-c", true),
        ];
        let tab = |id: &str, folder: Option<&str>| (id.to_owned(), folder.map(str::to_owned));
        let tabs = [
            tab("a1", Some("f-a")),
            tab("b1", Some("f-b")),
            tab("b2", Some("f-b")),
            tab("loose", None),
        ];
        let rows = sidebar_rows(&folders, &tabs, 2);
        let summary: Vec<String> = rows
            .iter()
            .map(|row| match row {
                Row::Folder { folder, count } => {
                    format!("[{} {count} {}]", folder.id, folder.collapsed)
                }
                Row::Tab {
                    id,
                    nested,
                    visible,
                } => format!("{id} {nested} {visible}"),
            })
            .collect();
        assert_eq!(
            summary,
            [
                "[f-a 1 false]",
                "a1 true true",
                "[f-b 2 true]",
                "b1 true false",
                // The selected tab shows through its collapsed folder.
                "b2 true true",
                "[f-c 0 true]",
                "loose false true",
            ]
        );
    }

    #[test]
    fn pins_match_tabs_by_site() {
        assert_eq!(
            site_of("https://www.Example.test/a?b").as_deref(),
            Some("example.test")
        );
        assert_eq!(
            site_of("http://mail.example.test:8080/").as_deref(),
            Some("mail.example.test")
        );
        assert_eq!(site_of("bitter://history"), None);
        assert_eq!(site_of("file:///tmp/a"), None);
        assert_eq!(site_of("nonsense"), None);
        let id = new_folder_id();
        assert!(id.starts_with("f-") && id.len() == 14);
        assert!(SavedFolder::new(&id, "x", false).is_some());
        assert_ne!(new_folder_id(), id);
    }
}
