//! The list of profiles: switch, create, rename, protect and remove.

use crate::profile_session::ProfileHost;
use bitter_core::profiles::{ProfileEntry, Protection};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::rc::Rc;

pub fn present(parent: &impl IsA<gtk4::Widget>, host: Rc<dyn ProfileHost>, photo: Photo) {
    build(host, Some(photo)).present(Some(parent));
}

#[derive(Clone)]
pub struct Photo {
    store: bitter_core::vault::Store,
    avatar: adw::Avatar,
}

impl Photo {
    pub fn load(store: bitter_core::vault::Store, avatar: adw::Avatar) -> Self {
        if let Ok(Some(bytes)) = store.read(256 * 1024)
            && !bytes.is_empty()
            && let Ok(image) = gtk4::gdk::Texture::from_bytes(&gtk4::glib::Bytes::from_owned(bytes))
        {
            avatar.set_custom_image(Some(&image));
        }
        Self { store, avatar }
    }
}

fn save_photo(context: &Rc<Context>, image: Option<gtk4::gdk::Texture>) {
    let Some(photo) = &context.photo else { return };
    let bytes = image.as_ref().map(|t| t.save_to_png_bytes());
    if photo
        .store
        .write_durably(bytes.as_deref().unwrap_or_default())
        .is_err()
    {
        notify(context, crate::i18n::tr("Could not save profile photo"));
        return;
    }
    photo.avatar.set_custom_image(image.as_ref());
    fill(context);
}

fn choose_photo(context: &Rc<Context>) {
    let parent = context.dialog.root().and_downcast::<gtk4::Window>();
    let filter = gtk4::FileFilter::new();
    filter.add_mime_type("image/jpeg");
    filter.add_mime_type("image/png");
    let filters = gtk4::gio::ListStore::new::<gtk4::FileFilter>();
    filters.append(&filter);
    let chooser = gtk4::FileDialog::builder()
        .title(crate::i18n::tr("Choose profile photo"))
        .filters(&filters)
        .build();
    let weak = Rc::downgrade(context);
    chooser.open(parent.as_ref(), gtk4::gio::Cancellable::NONE, move |file| {
        let (Some(context), Ok(file)) = (weak.upgrade(), file) else {
            return;
        };
        let image = file.path().and_then(|path| {
            let meta = path.metadata().ok()?;
            if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
                return None;
            }
            let (format, w, h) = gtk4::gdk_pixbuf::Pixbuf::file_info(&path)?;
            if !matches!(format.name().as_deref(), Some("png" | "jpeg"))
                || i64::from(w) * i64::from(h) > 32_000_000
            {
                return None;
            }
            let pixbuf = gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 192, 192, true).ok()?;
            Some(gtk4::gdk::Texture::for_pixbuf(&pixbuf))
        });
        if image.is_some() {
            save_photo(&context, image);
        } else {
            notify(
                &context,
                "Choose a PNG or JPEG up to 8 MiB and 32 megapixels",
            );
        }
    });
}

struct Context {
    dialog: adw::Dialog,
    page: adw::PreferencesPage,
    toasts: adw::ToastOverlay,
    photo: Option<Photo>,
    host: Rc<dyn ProfileHost>,
}

fn protection_text(entry: &ProfileEntry) -> &'static str {
    match entry.protection {
        Some(Protection::Password) => crate::i18n::tr("Protected by a password"),
        Some(Protection::Keyring) => crate::i18n::tr("Key in the system keyring"),
        Some(Protection::KeyFile) => crate::i18n::tr("Key in a file (not protected)"),
        None => crate::i18n::tr("Not opened yet"),
    }
}

fn build(host: Rc<dyn ProfileHost>, photo: Option<Photo>) -> adw::Dialog {
    let page = adw::PreferencesPage::new();
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&page));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&toasts));
    let dialog = adw::Dialog::builder()
        .title(crate::i18n::tr("Profiles"))
        .content_width(560)
        .content_height(760)
        .child(&view)
        .build();
    let context = Rc::new(Context {
        dialog: dialog.clone(),
        page,
        toasts,
        host,
        photo,
    });
    fill(&context);
    // The rows hold the context; the dialog keeps it until it closes.
    let kept = RefCellHolder(std::cell::RefCell::new(Some(context)));
    dialog.connect_closed(move |_| {
        kept.0.borrow_mut().take();
    });
    dialog
}

struct RefCellHolder(std::cell::RefCell<Option<Rc<Context>>>);

fn notify(context: &Context, message: &str) {
    context.toasts.add_toast(adw::Toast::new(message));
}

/// Rebuilds the page from the host's list.
fn fill(context: &Rc<Context>) {
    let mut child = context.page.first_child();
    let mut groups = Vec::new();
    // Collect the groups first: removing while walking skips siblings.
    fn collect(widget: &gtk4::Widget, groups: &mut Vec<adw::PreferencesGroup>) {
        if let Some(group) = widget.downcast_ref::<adw::PreferencesGroup>() {
            groups.push(group.clone());
            return;
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            collect(&current, groups);
            child = current.next_sibling();
        }
    }
    while let Some(widget) = child {
        collect(&widget, &mut groups);
        child = widget.next_sibling();
    }
    for group in groups {
        context.page.remove(&group);
    }

    let profiles = context.host.profiles();
    let current = context.host.current();
    let list = adw::PreferencesGroup::builder()
        .title(crate::i18n::tr("Profiles"))
        .description(
            crate::i18n::tr("Each profile has its own settings, history, bookmarks, tabs, pins, sign-ins and site data, in its own encrypted databases."),
        )
        .build();
    for entry in &profiles {
        let in_use = entry.id == current;
        let row = adw::ActionRow::builder()
            .title(gtk4::glib::markup_escape_text(&entry.name))
            .subtitle(if in_use {
                format!("{} · {}", crate::i18n::tr("In use"), protection_text(entry))
            } else {
                protection_text(entry).to_owned()
            })
            .build();
        row.set_widget_name(&format!("profile-{}", entry.id));
        let avatar = adw::Avatar::builder()
            .valign(gtk4::Align::Center)
            .size(36)
            .text(&entry.name)
            .show_initials(true)
            .build();
        if in_use && let Some(photo) = &context.photo {
            avatar.set_custom_image(photo.avatar.custom_image().as_ref());
            let change = gtk4::Button::builder()
                .child(&avatar)
                .tooltip_text(crate::i18n::tr("Choose profile photo"))
                .css_classes(["flat", "circular"])
                .valign(gtk4::Align::Center)
                .build();
            let weak = Rc::downgrade(context);
            change.connect_clicked(move |_| {
                if let Some(context) = weak.upgrade() {
                    choose_photo(&context);
                }
            });
            row.add_prefix(&change);
            if photo.avatar.custom_image().is_some() {
                let clear = gtk4::Button::builder()
                    .icon_name("edit-clear-symbolic")
                    .tooltip_text(crate::i18n::tr("Remove profile photo"))
                    .valign(gtk4::Align::Center)
                    .css_classes(["flat"])
                    .build();
                let weak = Rc::downgrade(context);
                clear.connect_clicked(move |_| {
                    if let Some(context) = weak.upgrade() {
                        save_photo(&context, None);
                    }
                });
                row.add_suffix(&clear);
            }
        } else {
            row.add_prefix(&avatar);
        }
        let rename = gtk4::Button::builder()
            .icon_name("document-edit-symbolic")
            .tooltip_text(crate::i18n::tr("Rename"))
            .valign(gtk4::Align::Center)
            .css_classes(["flat"])
            .build();
        let (weak, id, name) = (Rc::downgrade(context), entry.id.clone(), entry.name.clone());
        rename.connect_clicked(move |_| {
            if let Some(context) = weak.upgrade() {
                rename_dialog(&context, &id, &name);
            }
        });
        row.add_suffix(&rename);
        if !in_use {
            if entry.id != bitter_core::paths::DEFAULT_PROFILE {
                let remove = gtk4::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text(crate::i18n::tr("Remove this profile and its data"))
                    .valign(gtk4::Align::Center)
                    .css_classes(["flat"])
                    .build();
                let (weak, id, name) =
                    (Rc::downgrade(context), entry.id.clone(), entry.name.clone());
                remove.connect_clicked(move |_| {
                    if let Some(context) = weak.upgrade() {
                        remove_dialog(&context, &id, &name);
                    }
                });
                row.add_suffix(&remove);
            }
            let switch = gtk4::Button::builder()
                .label(crate::i18n::tr("Switch"))
                .valign(gtk4::Align::Center)
                .build();
            let (weak, id) = (Rc::downgrade(context), entry.id.clone());
            switch.connect_clicked(move |_| {
                if let Some(context) = weak.upgrade() {
                    context.dialog.close();
                    context.host.switch_to(&id);
                }
            });
            row.add_suffix(&switch);
            row.set_activatable_widget(Some(&switch));
        }
        list.add(&row);
    }
    context.page.add(&list);

    let new = adw::PreferencesGroup::builder()
        .title(crate::i18n::tr("New Profile"))
        .build();
    let name = adw::EntryRow::builder()
        .title(crate::i18n::tr("Name of the new profile"))
        .show_apply_button(true)
        .build();
    name.set_widget_name("new-profile-name");
    let weak = Rc::downgrade(context);
    name.connect_apply(move |name| {
        let Some(context) = weak.upgrade() else {
            return;
        };
        match context.host.create(&name.text()) {
            Ok(entry) => {
                fill(&context);
                notify(
                    &context,
                    &crate::i18n::tr("Profile “{}” created").replace("{}", &entry.name),
                );
            }
            Err(reason) => {
                name.add_css_class("error");
                notify(&context, &reason);
            }
        }
    });
    name.connect_changed(|name| name.remove_css_class("error"));
    new.add(&name);
    context.page.add(&new);

    if let Some(entry) = profiles.iter().find(|entry| entry.id == current) {
        password_group(context, entry);
    }
}

/// Setting, changing and removing the password of the profile in use.
fn password_group(context: &Rc<Context>, entry: &ProfileEntry) {
    let has_password = entry.protection == Some(Protection::Password);
    let group = adw::PreferencesGroup::builder()
        .title(crate::i18n::tr("Password for “{}”").replace("{}", &gtk4::glib::markup_escape_text(&entry.name)))
        .description(if has_password {
            crate::i18n::tr("The password is asked each time this profile is opened. It cannot be recovered if you forget it.")
        } else {
            crate::i18n::tr("With a password, this profile's data cannot be opened by another person or program without it. It is asked each time the profile is opened and cannot be recovered if you forget it.")
        })
        .build();
    let password = adw::PasswordEntryRow::builder()
        .title(if has_password {
            crate::i18n::tr("New password")
        } else {
            crate::i18n::tr("Password")
        })
        .build();
    password.set_widget_name("profile-password");
    let repeat = adw::PasswordEntryRow::builder()
        .title(crate::i18n::tr("Repeat password"))
        .build();
    repeat.set_widget_name("profile-password-repeat");
    group.add(&password);
    group.add(&repeat);
    let buttons = gtk4::Box::builder()
        .spacing(8)
        .margin_top(12)
        .halign(gtk4::Align::End)
        .build();
    let set = gtk4::Button::builder()
        .label(if has_password {
            crate::i18n::tr("Change Password")
        } else {
            crate::i18n::tr("Set Password")
        })
        .css_classes(["suggested-action"])
        .build();
    set.set_widget_name("profile-password-set");
    let weak = Rc::downgrade(context);
    let (first, second) = (password.downgrade(), repeat.downgrade());
    set.connect_clicked(move |_| {
        let (Some(context), Some(first), Some(second)) =
            (weak.upgrade(), first.upgrade(), second.upgrade())
        else {
            return;
        };
        if first.text() != second.text() {
            notify(
                &context,
                crate::i18n::tr("The two passwords are different."),
            );
            return;
        }
        match context.host.set_password(Some(&first.text())) {
            // The window is reopened with the new key.
            Ok(()) => {
                context.dialog.close();
            }
            Err(reason) => notify(&context, &reason),
        }
    });
    if has_password {
        let remove = gtk4::Button::builder()
            .label(crate::i18n::tr("Remove Password"))
            .build();
        remove.set_widget_name("profile-password-remove");
        if context.host.keyring_available() {
            remove.set_tooltip_text(Some(crate::i18n::tr(
                "Keeps the key in the system keyring instead",
            )));
        } else {
            remove.set_sensitive(false);
            remove.set_tooltip_text(Some(crate::i18n::tr(
                "Needs a system keyring to keep the key, and none is available",
            )));
        }
        let weak = Rc::downgrade(context);
        remove.connect_clicked(move |_| {
            let Some(context) = weak.upgrade() else {
                return;
            };
            match context.host.set_password(None) {
                Ok(()) => {
                    context.dialog.close();
                }
                Err(reason) => notify(&context, &reason),
            }
        });
        buttons.append(&remove);
    }
    buttons.append(&set);
    group.add(&buttons);
    context.page.add(&group);
}

fn rename_dialog(context: &Rc<Context>, id: &str, name: &str) {
    let fields = adw::PreferencesGroup::new();
    crate::a11y::name_rows(&fields, crate::i18n::tr("Rename Profile"));
    let entry = adw::EntryRow::builder()
        .title(crate::i18n::tr("Name"))
        .text(name)
        .activates_default(true)
        .build();
    entry.set_widget_name("rename-profile-name");
    fields.add(&entry);
    let alert = adw::AlertDialog::builder()
        .heading(crate::i18n::tr("Rename Profile"))
        .extra_child(&fields)
        .build();
    alert.add_response("cancel", crate::i18n::tr("Cancel"));
    alert.add_response("save", crate::i18n::tr("Save"));
    alert.set_close_response("cancel");
    alert.set_default_response(Some("save"));
    alert.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    let (weak, id) = (Rc::downgrade(context), id.to_owned());
    alert.connect_response(Some("save"), move |_, _| {
        let Some(context) = weak.upgrade() else {
            return;
        };
        match context.host.rename(&id, &entry.text()) {
            Ok(()) => fill(&context),
            Err(reason) => notify(&context, &reason),
        }
    });
    alert.present(Some(&context.dialog));
}

fn remove_dialog(context: &Rc<Context>, id: &str, name: &str) {
    let alert = adw::AlertDialog::builder()
        .heading(crate::i18n::tr("Remove “{name}”?").replace("{name}",name))
        .body(crate::i18n::tr("Its settings, history, bookmarks, tabs, pins, sign-ins and site data are deleted from this computer. This cannot be undone."))
        .build();
    alert.add_response("cancel", crate::i18n::tr("Cancel"));
    alert.add_response("remove", crate::i18n::tr("Remove Profile"));
    alert.set_close_response("cancel");
    alert.set_default_response(Some("cancel"));
    alert.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    let (weak, id, name) = (Rc::downgrade(context), id.to_owned(), name.to_owned());
    alert.connect_response(Some("remove"), move |_, _| {
        let Some(context) = weak.upgrade() else {
            return;
        };
        match context.host.remove(&id) {
            Ok(()) => {
                fill(&context);
                notify(
                    &context,
                    &crate::i18n::tr("Profile “{name}” removed")
                        .replace("{name}", &name.to_string()),
                );
            }
            Err(reason) => notify(&context, &reason),
        }
    });
    alert.present(Some(&context.dialog));
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use std::cell::RefCell;

    /// A profile host in memory that records what it was asked to do.
    pub struct FakeHost {
        pub profiles: RefCell<Vec<ProfileEntry>>,
        pub current: String,
        pub keyring: bool,
        pub calls: RefCell<Vec<String>>,
    }

    impl FakeHost {
        pub fn new(profiles: Vec<ProfileEntry>, current: &str) -> Rc<Self> {
            Rc::new(Self {
                profiles: RefCell::new(profiles),
                current: current.to_owned(),
                keyring: true,
                calls: RefCell::default(),
            })
        }
    }

    impl ProfileHost for FakeHost {
        fn profiles(&self) -> Vec<ProfileEntry> {
            self.profiles.borrow().clone()
        }
        fn current(&self) -> String {
            self.current.clone()
        }
        fn keyring_available(&self) -> bool {
            self.keyring
        }
        fn switch_to(&self, id: &str) {
            self.calls.borrow_mut().push(format!("switch {id}"));
        }
        fn create(&self, name: &str) -> Result<ProfileEntry, String> {
            let name = bitter_core::profiles::validate_name(name, &self.profiles.borrow(), None)
                .map_err(str::to_owned)?;
            let entry = ProfileEntry {
                id: format!("p-{}", self.profiles.borrow().len()),
                name,
                protection: None,
                color: 1,
            };
            self.profiles.borrow_mut().push(entry.clone());
            self.calls
                .borrow_mut()
                .push(format!("create {}", entry.name));
            Ok(entry)
        }
        fn rename(&self, id: &str, name: &str) -> Result<(), String> {
            let name =
                bitter_core::profiles::validate_name(name, &self.profiles.borrow(), Some(id))
                    .map_err(str::to_owned)?;
            self.calls.borrow_mut().push(format!("rename {id} {name}"));
            for entry in self.profiles.borrow_mut().iter_mut() {
                if entry.id == id {
                    entry.name = name.clone();
                }
            }
            Ok(())
        }
        fn remove(&self, id: &str) -> Result<(), String> {
            self.calls.borrow_mut().push(format!("remove {id}"));
            self.profiles.borrow_mut().retain(|entry| entry.id != id);
            Ok(())
        }
        fn set_password(&self, password: Option<&str>) -> Result<(), String> {
            if let Some(text) = password {
                bitter_core::vault::Key::password(text).map_err(str::to_owned)?;
            }
            self.calls
                .borrow_mut()
                .push(format!("password {}", password.is_some()));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::FakeHost;
    use super::*;
    use crate::profile_session::testing::entry;
    use crate::test_support::{gtk_lock, settle};

    fn named<T: IsA<gtk4::Widget>>(root: &impl IsA<gtk4::Widget>, name: &str) -> Option<T> {
        fn find(widget: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
            if widget.widget_name() == name {
                return Some(widget.clone());
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                if let Some(found) = find(&current, name) {
                    return Some(found);
                }
                child = current.next_sibling();
            }
            None
        }
        find(root.upcast_ref(), name).and_then(|widget| widget.downcast().ok())
    }

    fn buttons(row: &adw::ActionRow) -> Vec<gtk4::Button> {
        fn collect(widget: &gtk4::Widget, found: &mut Vec<gtk4::Button>) {
            if let Some(button) = widget.downcast_ref::<gtk4::Button>() {
                found.push(button.clone());
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                collect(&current, found);
                child = current.next_sibling();
            }
        }
        let mut found = Vec::new();
        collect(row.upcast_ref(), &mut found);
        found
    }

    #[gtk4::test]
    fn profile_photo_round_trips_in_the_vault_and_can_be_cleared() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let key = bitter_core::vault::Key::generate().unwrap();
        let vault = bitter_core::vault::Vault::open(&dir.path().join("photo.db"), &key).unwrap();
        let load = || {
            Photo::load(
                vault.store("avatar.png"),
                adw::Avatar::new(32, Some("Alice"), true),
            )
        };
        let context = Rc::new(Context {
            host: FakeHost::new(
                vec![entry("default", "Alice", Some(Protection::KeyFile))],
                "default",
            ),
            dialog: adw::Dialog::new(),
            page: adw::PreferencesPage::new(),
            toasts: adw::ToastOverlay::new(),
            photo: Some(load()),
        });
        let pixbuf =
            gtk4::gdk_pixbuf::Pixbuf::new(gtk4::gdk_pixbuf::Colorspace::Rgb, true, 8, 8, 8)
                .unwrap();
        pixbuf.fill(0x336699ff);
        save_photo(&context, Some(gtk4::gdk::Texture::for_pixbuf(&pixbuf)));
        assert_eq!(load().avatar.custom_image().unwrap().intrinsic_width(), 8);
        save_photo(&context, None);
        assert!(load().avatar.custom_image().is_none());
        assert_eq!(load().avatar.text().as_deref(), Some("Alice"));
    }

    #[gtk4::test]
    fn profiles_are_listed_switched_created_and_protected() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        let host = FakeHost::new(
            vec![
                entry("default", "Default", Some(Protection::Keyring)),
                entry("p-work", "Work & <b>", Some(Protection::Password)),
            ],
            "default",
        );
        let window = adw::Window::new();
        window.present();
        let dialog = build(host.clone(), None);
        dialog.present(Some(&window));

        let current: adw::ActionRow = named(&dialog, "profile-default").unwrap();
        assert_eq!(
            current.subtitle().unwrap(),
            "In use · Key in the system keyring"
        );
        // The profile in use can be renamed, not switched to or removed.
        assert_eq!(buttons(&current).len(), 1);
        let other: adw::ActionRow = named(&dialog, "profile-p-work").unwrap();
        assert_eq!(other.title(), "Work &amp; &lt;b&gt;");
        assert_eq!(other.subtitle().unwrap(), "Protected by a password");
        let other_buttons = buttons(&other);
        assert_eq!(other_buttons.len(), 3);
        other_buttons
            .iter()
            .find(|button| button.label().as_deref() == Some("Switch"))
            .unwrap()
            .emit_clicked();
        assert_eq!(*host.calls.borrow(), ["switch p-work"]);

        // A new profile needs a name that is free.
        let dialog = build(host.clone(), None);
        dialog.present(Some(&window));
        let name: adw::EntryRow = named(&dialog, "new-profile-name").unwrap();
        name.set_text("default");
        name.emit_by_name::<()>("apply", &[]);
        assert!(name.has_css_class("error"));
        assert_eq!(host.profiles.borrow().len(), 2);
        name.set_text("Family");
        assert!(!name.has_css_class("error"));
        name.emit_by_name::<()>("apply", &[]);
        assert_eq!(host.profiles.borrow().len(), 3);
        assert!(named::<adw::ActionRow>(&dialog, "profile-p-2").is_some());

        // A password must be repeated and long enough.
        let password: adw::PasswordEntryRow = named(&dialog, "profile-password").unwrap();
        let repeat: adw::PasswordEntryRow = named(&dialog, "profile-password-repeat").unwrap();
        let set: gtk4::Button = named(&dialog, "profile-password-set").unwrap();
        assert_eq!(set.label().as_deref(), Some("Set Password"));
        assert!(named::<gtk4::Button>(&dialog, "profile-password-remove").is_none());
        password.set_text("a long password");
        repeat.set_text("different");
        set.emit_clicked();
        password.set_text("short");
        repeat.set_text("short");
        set.emit_clicked();
        assert!(
            !host
                .calls
                .borrow()
                .iter()
                .any(|call| call.starts_with("password"))
        );
        password.set_text("a long password");
        repeat.set_text("a long password");
        set.emit_clicked();
        assert_eq!(host.calls.borrow().last().unwrap(), "password true");
        settle();
        window.close();
    }

    #[gtk4::test]
    fn a_password_can_be_removed_only_with_a_keyring() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        let profiles = vec![entry("default", "Default", Some(Protection::Password))];
        let window = adw::Window::new();
        window.present();

        let host = FakeHost::new(profiles.clone(), "default");
        let dialog = build(host.clone(), None);
        dialog.present(Some(&window));
        let set: gtk4::Button = named(&dialog, "profile-password-set").unwrap();
        assert_eq!(set.label().as_deref(), Some("Change Password"));
        let remove: gtk4::Button = named(&dialog, "profile-password-remove").unwrap();
        assert!(remove.is_sensitive());
        remove.emit_clicked();
        assert_eq!(*host.calls.borrow(), ["password false"]);
        settle();

        let without = Rc::new(FakeHost {
            profiles: std::cell::RefCell::new(profiles),
            current: "default".into(),
            keyring: false,
            calls: Default::default(),
        });
        let dialog = build(without, None);
        dialog.present(Some(&window));
        let remove: gtk4::Button = named(&dialog, "profile-password-remove").unwrap();
        assert!(!remove.is_sensitive());
        assert!(remove.tooltip_text().unwrap().contains("none is available"));
        for (protection, text) in [
            (Some(Protection::KeyFile), "Key in a file (not protected)"),
            (None, "Not opened yet"),
        ] {
            assert_eq!(protection_text(&entry("p-x", "X", protection)), text);
        }
        window.close();
    }
}
