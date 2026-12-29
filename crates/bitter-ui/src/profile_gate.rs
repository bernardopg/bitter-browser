//! The windows shown before a profile is open: asking for its password,
//! and choosing how a new profile is protected when there is no keyring.

use bitter_core::vault::MIN_PASSWORD_CHARS;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// How the user chose to protect a new profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Password(String),
    /// A key in a file next to the databases: no protection from other
    /// programs of this user, and no password to remember.
    KeyFile,
}

/// A gate window and the widgets tests drive.
#[cfg_attr(not(test), allow(dead_code))]
pub struct Gate {
    pub window: adw::ApplicationWindow,
    pub password: adw::PasswordEntryRow,
    pub repeat: Option<adw::PasswordEntryRow>,
    pub error: gtk4::Label,
    pub submit: gtk4::Button,
    pub key_file: Option<gtk4::Button>,
}

fn shell(
    app: &adw::Application,
    icon: &str,
    title: &str,
    description: &str,
) -> (adw::ApplicationWindow, gtk4::Box, adw::ToolbarView) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Bitter Browser")
        .default_width(460)
        .default_height(520)
        .build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    let page = adw::StatusPage::builder()
        .title(gtk4::glib::markup_escape_text(title))
        .description(gtk4::glib::markup_escape_text(description))
        .css_classes(["compact"])
        .build();
    let content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(12)
        .halign(gtk4::Align::Center)
        .width_request(320)
        .build();
    if !icon.is_empty() {
        page.set_icon_name(Some(icon));
    }
    page.set_child(Some(&content));
    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&page)
        .build();
    view.set_content(Some(&scroll));
    window.set_content(Some(&view));
    (window, content, view)
}

fn error_label() -> gtk4::Label {
    let label = gtk4::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .visible(false)
        .css_classes(["error"])
        .build();
    label.set_accessible_role(gtk4::AccessibleRole::Alert);
    label
}

fn show_error(label: &gtk4::Label, message: &str) {
    label.set_label(message);
    label.set_visible(true);
}

/// Closing the window without an answer runs `cancel`.
fn on_cancel(
    window: &adw::ApplicationWindow,
    answered: &Rc<Cell<bool>>,
    cancel: impl Fn() + 'static,
) {
    let answered = answered.clone();
    window.connect_close_request(move |_| {
        if !answered.get() {
            cancel();
        }
        gtk4::glib::Propagation::Proceed
    });
}

/// Asks for the password of a profile. `open` gets what was typed and
/// returns why it did not work; the window stays until it works or is
/// closed, which runs `cancel`.
pub fn ask_password(
    app: &adw::Application,
    profile: &str,
    open: impl Fn(&str) -> Result<(), String> + 'static,
    cancel: impl Fn() + 'static,
) -> Gate {
    let (window, content, _) = shell(
        app,
        "dialog-password-symbolic",
        &crate::i18n::tr("Unlock “{profile}”").replace("{profile}", profile),
        crate::i18n::tr(
            "This profile is protected by a password. Its history, bookmarks, settings and tabs are encrypted with it.",
        ),
    );
    let fields = adw::PreferencesGroup::new();
    crate::a11y::name_rows(&fields, crate::i18n::tr("Password"));
    let password = adw::PasswordEntryRow::builder()
        .title(crate::i18n::tr("Password"))
        .build();
    fields.add(&password);
    let error = error_label();
    let submit = gtk4::Button::builder()
        .label(crate::i18n::tr("Unlock"))
        .css_classes(["pill", "suggested-action"])
        .halign(gtk4::Align::Center)
        .build();
    content.append(&fields);
    content.append(&error);
    content.append(&submit);
    let answered = Rc::new(Cell::new(false));
    on_cancel(&window, &answered, cancel);
    let attempt = {
        let (window, password, error, answered) = (
            window.downgrade(),
            password.downgrade(),
            error.downgrade(),
            answered.clone(),
        );
        Rc::new(move || {
            let (Some(window), Some(password), Some(error)) =
                (window.upgrade(), password.upgrade(), error.upgrade())
            else {
                return;
            };
            if password.text().is_empty() {
                show_error(&error, crate::i18n::tr("Enter the password."));
                return;
            }
            match open(&password.text()) {
                Ok(()) => {
                    answered.set(true);
                    window.close();
                }
                Err(reason) => {
                    show_error(&error, &reason);
                    password.set_text("");
                    password.grab_focus();
                }
            }
        })
    };
    let run = attempt.clone();
    submit.connect_clicked(move |_| run());
    let run = attempt;
    password.connect_entry_activated(move |_| run());
    window.present();
    password.grab_focus();
    Gate {
        window,
        password,
        repeat: None,
        error,
        submit,
        key_file: None,
    }
}

/// Asks how to protect a new profile when no keyring can hold its key.
/// `apply` gets the choice and returns why it did not work.
pub fn choose_protection(
    app: &adw::Application,
    profile: &str,
    apply: impl Fn(Choice) -> Result<(), String> + 'static,
    cancel: impl Fn() + 'static,
) -> Gate {
    let (window, content, view) = shell(
        app,
        "",
        &crate::i18n::tr("Protect “{profile}”").replace("{profile}", profile),
        crate::i18n::tr(
            "No system keyring is available to keep this profile's key. Choose a password: it encrypts the profile's history, bookmarks, settings and tabs, and is asked each time the profile is opened. It cannot be recovered if you forget it.",
        ),
    );
    let fields = adw::PreferencesGroup::new();
    crate::a11y::name_rows(&fields, crate::i18n::tr("Password"));
    let password = adw::PasswordEntryRow::builder()
        .title(crate::i18n::tr("Password"))
        .build();
    let repeat = adw::PasswordEntryRow::builder()
        .title(crate::i18n::tr("Repeat password"))
        .build();
    fields.add(&password);
    fields.add(&repeat);
    let error = error_label();
    let submit = gtk4::Button::builder()
        .label(crate::i18n::tr("Set Password"))
        .css_classes(["pill", "suggested-action"])
        .halign(gtk4::Align::Center)
        .build();
    let key_file = gtk4::Button::builder()
        .label(crate::i18n::tr("Use a key file instead (not protected)"))
        .tooltip_text(crate::i18n::tr(
            "Keeps the key in a file only you can read. Other programs you run can read it too.",
        ))
        .css_classes(["flat"])
        .halign(gtk4::Align::Center)
        .build();
    content.append(&fields);
    let hint = gtk4::Label::new(Some(crate::i18n::tr("Use at least 8 characters.")));
    hint.add_css_class("caption");
    content.append(&error);
    // Keep both choices reachable even when an error or a large font
    // makes the form scroll. The unlock window keeps its original size.
    window.set_default_height(620);
    let actions = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    actions.set_margin_top(6);
    actions.set_margin_bottom(12);
    actions.append(&hint);
    actions.append(&submit);
    actions.append(&key_file);
    view.add_bottom_bar(&actions);
    submit.set_sensitive(false);
    let weak_submit = submit.downgrade();
    let weak_error = error.downgrade();
    password.connect_changed(move |entry| {
        if let Some(button) = weak_submit.upgrade() {
            button.set_sensitive(entry.text().chars().count() >= MIN_PASSWORD_CHARS);
        }
        if let Some(label) = weak_error.upgrade() {
            label.set_visible(false);
        }
    });
    let weak_error = error.downgrade();
    repeat.connect_changed(move |_| {
        if let Some(label) = weak_error.upgrade() {
            label.set_visible(false);
        }
    });
    let answered = Rc::new(Cell::new(false));
    on_cancel(&window, &answered, cancel);
    let apply = Rc::new(apply);
    let finish = {
        let (window, error, answered, apply) = (
            window.downgrade(),
            error.downgrade(),
            answered.clone(),
            apply.clone(),
        );
        Rc::new(move |choice: Choice| {
            let (Some(window), Some(error)) = (window.upgrade(), error.upgrade()) else {
                return;
            };
            match apply(choice) {
                Ok(()) => {
                    answered.set(true);
                    window.close();
                }
                Err(reason) => show_error(&error, &reason),
            }
        })
    };
    let with_password = {
        let (password, repeat, error, finish) = (
            password.downgrade(),
            repeat.downgrade(),
            error.downgrade(),
            finish.clone(),
        );
        Rc::new(move || {
            let (Some(password), Some(repeat), Some(error)) =
                (password.upgrade(), repeat.upgrade(), error.upgrade())
            else {
                return;
            };
            // Enter on the repeat row can bypass an insensitive button.
            if password.text().chars().count() < MIN_PASSWORD_CHARS {
                show_error(&error, crate::i18n::tr("Use at least 8 characters."));
                return;
            }
            if password.text() != repeat.text() {
                show_error(&error, crate::i18n::tr("The two passwords are different."));
                return;
            }
            finish(Choice::Password(password.text().to_string()));
        })
    };
    let run = with_password.clone();
    submit.connect_clicked(move |_| run());
    let run = with_password;
    repeat.connect_entry_activated(move |_| run());
    key_file.connect_clicked(move |_| finish(Choice::KeyFile));
    window.present();
    password.grab_focus();
    Gate {
        window,
        password,
        repeat: Some(repeat),
        error,
        submit,
        key_file: Some(key_file),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[gtk4::test]
    fn the_password_window_retries_until_the_profile_opens() {
        let _guard = crate::test_support::gtk_lock();
        let app = crate::test_support::app();
        let tried = Rc::new(RefCell::new(Vec::new()));
        let cancelled = Rc::new(Cell::new(0));
        let (seen, count) = (tried.clone(), cancelled.clone());
        let gate = ask_password(
            &app,
            "Work <b>",
            move |text| {
                seen.borrow_mut().push(text.to_owned());
                if text == "right password" {
                    Ok(())
                } else {
                    Err("That password does not open this profile.".to_owned())
                }
            },
            move || count.set(count.get() + 1),
        );
        assert!(gate.window.is_visible());
        assert!(!gate.error.is_visible());

        // An empty field is not tried.
        gate.submit.emit_clicked();
        assert_eq!(gate.error.label(), "Enter the password.");
        assert!(tried.borrow().is_empty());

        gate.password.set_text("wrong");
        gate.submit.emit_clicked();
        assert_eq!(
            gate.error.label(),
            "That password does not open this profile."
        );
        assert_eq!(gate.password.text(), "", "the wrong password is cleared");
        assert!(gate.window.is_visible());

        gate.password.set_text("right password");
        gate.password.emit_by_name::<()>("entry-activated", &[]);
        crate::test_support::settle();
        assert!(!gate.window.is_visible());
        assert_eq!(*tried.borrow(), ["wrong", "right password"]);
        assert_eq!(cancelled.get(), 0, "opening is not a cancellation");

        // Closing the window without a password cancels.
        let count = cancelled.clone();
        let gate = ask_password(&app, "Work", |_| Ok(()), move || count.set(count.get() + 1));
        gate.window.close();
        crate::test_support::settle();
        assert_eq!(cancelled.get(), 1);
    }

    #[gtk4::test]
    fn a_new_profile_without_a_keyring_gets_a_password_or_a_key_file() {
        let _guard = crate::test_support::gtk_lock();
        let app = crate::test_support::app();
        let choices = Rc::new(RefCell::new(Vec::new()));
        let seen = choices.clone();
        let gate = choose_protection(
            &app,
            "Default",
            move |choice| {
                let short = matches!(&choice, Choice::Password(text) if text.len() < 8);
                seen.borrow_mut().push(choice);
                if short {
                    Err("Use at least 8 characters.".to_owned())
                } else {
                    Ok(())
                }
            },
            || panic!("not cancelled"),
        );
        let repeat = gate.repeat.clone().unwrap();
        crate::test_support::settle();
        assert!(!gate.submit.is_sensitive());
        gate.password.set_text("ééééééé");
        assert!(!gate.submit.is_sensitive());
        gate.password.set_text("éééééééé");
        assert!(gate.submit.is_sensitive());
        gate.password.set_text("a long password");
        repeat.set_text("another password");
        gate.submit.emit_clicked();
        assert_eq!(gate.error.label(), "The two passwords are different.");
        assert!(choices.borrow().is_empty());

        gate.password.set_text("short");
        repeat.set_text("short");
        assert!(!gate.submit.is_sensitive());
        repeat.emit_by_name::<()>("entry-activated", &[]);
        assert!(choices.borrow().is_empty());
        assert_eq!(gate.error.label(), "Use at least 8 characters.");
        // Wayland can deliver the initial configure after the main context
        // first goes idle. Require real allocations for both choices together.
        let buttons = [&gate.submit, gate.key_file.as_ref().unwrap()];
        let fits = || {
            buttons.iter().all(|button| {
                button.is_mapped()
                    && button.compute_bounds(&gate.window).is_some_and(|bounds| {
                        bounds.height() > 0.0
                            && bounds.y() >= 0.0
                            && bounds.y() + bounds.height() <= gate.window.height() as f32
                    })
            })
        };
        assert!(
            crate::test_support::wait_until(std::time::Duration::from_secs(5), fits),
            "window height {}, protection choices {:?}",
            gate.window.height(),
            buttons.map(|button| button.compute_bounds(&gate.window))
        );
        assert!(gate.window.is_visible());

        gate.password.set_text("a long password");
        repeat.set_text("a long password");
        repeat.emit_by_name::<()>("entry-activated", &[]);
        crate::test_support::settle();
        assert!(!gate.window.is_visible());
        assert_eq!(
            *choices.borrow(),
            [Choice::Password("a long password".into())]
        );

        // The key file is the explicit, unprotected alternative.
        let seen = choices.clone();
        let gate = choose_protection(
            &app,
            "Default",
            move |choice| {
                seen.borrow_mut().push(choice);
                Ok(())
            },
            || panic!("not cancelled"),
        );
        let key_file = gate.key_file.clone().unwrap();
        assert!(key_file.label().unwrap().contains("not protected"));
        key_file.emit_clicked();
        crate::test_support::settle();
        assert_eq!(choices.borrow().last(), Some(&Choice::KeyFile));
        assert!(!gate.window.is_visible());
    }
}
