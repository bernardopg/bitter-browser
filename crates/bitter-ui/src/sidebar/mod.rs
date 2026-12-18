pub mod pins;
mod quick_access;
pub mod tab_item;
pub mod tab_list;
pub mod workspace;

use gtk4::prelude::*;
use libadwaita as adw;

pub struct Sidebar {
    container: gtk4::Box,
    tab_list: tab_list::TabList,
    workspace: workspace::Workspace,
    new_tab_button: gtk4::Button,
    pins: pins::Pins,
    profile_button: gtk4::Button,
    profile_avatar: adw::Avatar,
}

impl Sidebar {
    pub fn new(store: bitter_core::vault::Store) -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .hexpand(false)
            .css_classes(vec!["sidebar"])
            .build();

        let workspace = workspace::Workspace::new();
        let tab_list = tab_list::TabList::new();

        let new_tab_button = gtk4::Button::builder()
            .tooltip_text(crate::commands::tooltip("New Tab", "new_tab"))
            .child(
                &adw::ButtonContent::builder()
                    .label(crate::i18n::tr("New Tab"))
                    .icon_name("list-add-symbolic")
                    .halign(gtk4::Align::Start)
                    .build(),
            )
            .css_classes(["flat", "new-tab"])
            .hexpand(true)
            .build();
        let new_folder_button = gtk4::Button::builder()
            .icon_name("folder-new-symbolic")
            .tooltip_text(crate::i18n::tr("New Folder"))
            .action_name("win.new_folder")
            .css_classes(["flat"])
            .valign(gtk4::Align::Center)
            .build();
        let creation = gtk4::Box::builder()
            .css_classes(["sidebar-creation"])
            .build();
        creation.append(&new_tab_button);
        creation.append(&new_folder_button);

        let scrolled_window = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .vexpand(true)
            .child(tab_list.widget())
            .build();

        let pins = pins::Pins::new();
        // The profile in use, at the foot of the sidebar; opens the list.
        let profile_avatar = adw::Avatar::builder()
            .size(20)
            .valign(gtk4::Align::Center)
            .halign(gtk4::Align::Center)
            .show_initials(true)
            .build();
        let profile_button = gtk4::Button::builder()
            .child(&profile_avatar)
            .hexpand(true)
            .action_name("win.profiles")
            .tooltip_text(crate::i18n::tr("Profiles"))
            .css_classes(["flat", "profile-button"])
            .visible(false)
            .build();

        container.append(workspace.widget());
        container.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        container.append(pins.widget());
        container.append(&creation);
        container.append(&scrolled_window);
        container.append(&quick_access::build(&profile_button, store));

        Self {
            container,
            tab_list,
            workspace,
            new_tab_button,
            pins,
            profile_button,
            profile_avatar,
        }
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.container.upcast_ref()
    }

    pub fn tab_list(&self) -> &tab_list::TabList {
        &self.tab_list
    }

    pub fn workspace(&self) -> &workspace::Workspace {
        &self.workspace
    }

    pub fn new_tab_button(&self) -> &gtk4::Button {
        &self.new_tab_button
    }

    pub fn pins(&self) -> &pins::Pins {
        &self.pins
    }

    /// Shows which profile the window belongs to.
    pub fn avatar(&self) -> adw::Avatar {
        self.profile_avatar.clone()
    }

    pub fn set_profile(&self, name: &str, color: u8) {
        self.profile_avatar.set_text(Some(name));

        for index in 0..bitter_core::profiles::COLORS {
            self.profile_button
                .remove_css_class(&format!("profile-color-{index}"));
        }
        self.profile_button
            .add_css_class(&format!("profile-color-{color}"));
        let label = format!("{}: {name}", crate::i18n::tr("Profile"));
        self.profile_button
            .update_property(&[gtk4::accessible::Property::Label(&label)]);
        self.profile_button.set_tooltip_text(Some(&label));
        self.profile_button.set_visible(true);
    }

    #[cfg(test)]
    pub fn profile_label(&self) -> Option<String> {
        self.profile_button
            .is_visible()
            .then(|| self.profile_avatar.text().unwrap_or_default().to_string())
    }
}
