//! The Keyboard Shortcuts dialog: every command with its shortcut, which
//! the person can change, remove or restore. A shortcut that another
//! command also uses is marked, and setting it moves it from that command.

use crate::commands::{self, COMMANDS, Group};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// What the dialog changes: the profile's shortcuts.
pub trait Bindings {
    /// Gives a command these accelerators; none removes its shortcut.
    fn set(&self, id: &str, accelerators: Vec<String>) -> Result<(), String>;
    /// Gives a command its default shortcut again.
    fn reset(&self, id: &str) -> Result<(), String>;
    /// Gives every command its default shortcut again.
    fn reset_all(&self) -> Result<(), String>;
}

/// Shortcuts that are not commands, shown for reference.
const OTHER: &[(&str, &str)] = &[
    ("Switch to tab 1 to 8", "Ctrl+1 to Ctrl+8"),
    ("Switch to the last tab", "Ctrl+9"),
    ("Close a tab from the sidebar", "Middle click"),
    ("Open a tab's menu", "Menu or Shift+F10"),
    ("Open a link in a background tab", "Ctrl+click"),
    ("Discard an address draft or stop loading", "Escape"),
    ("Toggle or leave full screen", "F11 or Escape"),
    ("Main menu", "F10"),
    ("Quit", "Ctrl+Q"),
];

/// One command's row and what shows its state.
struct Row {
    id: &'static str,
    keys: gtk4::Label,
    warning: gtk4::Image,
    reset: gtk4::Button,
}

struct Editor {
    dialog: glib::WeakRef<adw::PreferencesDialog>,
    bindings: Rc<dyn Bindings>,
    rows: RefCell<Vec<Row>>,
    /// Called after every change, to apply the shortcuts.
    changed: Box<dyn Fn()>,
}

impl Editor {
    /// Shows the shortcut, conflict and reset button of every row.
    fn refresh(&self) {
        let conflicts = commands::conflicts();
        for row in self.rows.borrow().iter() {
            let Some(command) = commands::find(row.id) else {
                continue;
            };
            let accels = command.accels();
            let shown = if command.id == "fullscreen" {
                "F11".to_owned()
            } else {
                labels(&accels)
            };
            row.keys.set_label(if shown.is_empty() {
                crate::i18n::tr("None")
            } else {
                &shown
            });
            // "None" is a word, not a key.
            if shown.is_empty() {
                row.keys.add_css_class("secondary-text");
                row.keys.remove_css_class("shortcut-keys");
            } else {
                row.keys.remove_css_class("secondary-text");
                row.keys.add_css_class("shortcut-keys");
            }
            match conflicts.iter().find(|(id, _)| *id == row.id) {
                Some((_, other)) => {
                    row.warning.set_tooltip_text(Some(
                        &crate::i18n::tr("Also used by “{other}”")
                            .replace("{other}", &other.to_string()),
                    ));
                    row.warning.set_visible(true);
                }
                None => row.warning.set_visible(false),
            }
            row.reset.set_visible(command.changed());
        }
    }

    fn report(&self, error: &str) {
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.add_toast(adw::Toast::new(
                &crate::i18n::tr("The shortcut could not be saved: {error}")
                    .replace("{error}", error),
            ));
        }
    }

    fn done(&self, result: Result<(), String>) {
        match result {
            Ok(()) => (self.changed)(),
            Err(error) => self.report(&error),
        }
        self.refresh();
    }

    /// Gives `id` the accelerator, taking it from the command that had it.
    fn assign(&self, id: &str, accelerator: Option<String>) {
        let result = (|| {
            if let Some(accelerator) = &accelerator {
                let wanted = commands::normalize(accelerator);
                for other in COMMANDS.iter().filter(|other| other.id != id) {
                    let kept: Vec<String> = other
                        .accels()
                        .into_iter()
                        .filter(|own| commands::normalize(own) != wanted)
                        .collect();
                    if kept.len() != other.accels().len() {
                        self.bindings.set(other.id, kept)?;
                    }
                }
            }
            self.bindings.set(id, accelerator.into_iter().collect())
        })();
        self.done(result);
    }

    /// Asks for a new shortcut for `id`.
    fn capture(self: &Rc<Self>, id: &'static str) {
        let Some(command) = commands::find(id) else {
            return;
        };
        let Some(dialog) = self.dialog.upgrade() else {
            return;
        };
        let question = adw::AlertDialog::builder()
            .heading(crate::i18n::tr("Set Shortcut for “{action}”").replace("{action}",crate::i18n::tr(command.title)))
            .body(crate::i18n::tr("Press the keys, with Ctrl, Alt or Super, or a function key. Backspace removes the shortcut."))
            .build();
        question.add_responses(&[
            ("cancel", crate::i18n::tr("Cancel")),
            ("set", crate::i18n::tr("Set Shortcut")),
        ]);
        question.set_close_response("cancel");
        question.set_default_response(Some("set"));
        question.set_response_appearance("set", adw::ResponseAppearance::Suggested);
        question.set_response_enabled("set", false);
        let keys = gtk4::Label::builder()
            .label(crate::i18n::tr("Waiting for keys…"))
            .css_classes(["title-2", "secondary-text"])
            .build();
        let note = gtk4::Label::builder()
            .wrap(true)
            .justify(gtk4::Justification::Center)
            .visible(false)
            .build();
        let column = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(12)
            .build();
        column.append(&keys);
        column.append(&note);
        question.set_extra_child(Some(&column));

        let chosen: Rc<RefCell<Option<String>>> = Rc::default();
        let controller = gtk4::EventControllerKey::new();
        controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let (seen, shown, told, asked) = (
            chosen.clone(),
            keys.clone(),
            note.clone(),
            question.downgrade(),
        );
        controller.connect_key_pressed(move |_, key, _, state| {
            let Some(question) = asked.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let modifiers = state & gtk4::accelerator_get_default_mod_mask();
            // Enter sets the shortcut chosen; Escape and Tab keep their
            // meaning in the dialog.
            if modifiers.is_empty()
                && matches!(key, gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter)
            {
                if seen.borrow().is_some() {
                    question.emit_by_name::<()>("response", &[&"set"]);
                    question.close();
                }
                return glib::Propagation::Stop;
            }
            if modifiers.is_empty()
                && matches!(
                    key,
                    gtk4::gdk::Key::Escape | gtk4::gdk::Key::Tab | gtk4::gdk::Key::ISO_Left_Tab
                )
            {
                return glib::Propagation::Proceed;
            }
            if modifiers.is_empty() && key == gtk4::gdk::Key::BackSpace {
                seen.replace(None);
                question.emit_by_name::<()>("response", &[&"remove"]);
                question.close();
                return glib::Propagation::Stop;
            }
            let key = key.to_lower();
            if !commands::acceptable(key, modifiers) {
                // A modifier alone, or a key that would take text from pages.
                return glib::Propagation::Stop;
            }
            let accelerator = gtk4::accelerator_name(key, modifiers).to_string();
            shown.set_label(&gtk4::accelerator_get_label(key, modifiers));
            shown.remove_css_class("secondary-text");
            let fixed = commands::fixed(&accelerator);
            match commands::used_by(&accelerator, id) {
                Some(other) if fixed => {
                    told.set_label(
                        &crate::i18n::tr("“{other}” uses this shortcut, and it cannot be changed.")
                            .replace("{other}", crate::i18n::tr(&other)),
                    );
                    told.set_visible(true);
                }
                Some(other) => {
                    told.set_label(
                        &crate::i18n::tr(
                            "“{other}” uses this shortcut. Setting it here removes it there.",
                        )
                        .replace("{other}", crate::i18n::tr(&other)),
                    );
                    told.set_visible(true);
                }
                None => told.set_visible(false),
            }
            question.set_response_enabled("set", !fixed);
            seen.replace((!fixed).then_some(accelerator));
            glib::Propagation::Stop
        });
        question.add_controller(controller);
        let editor = Rc::downgrade(self);
        question.connect_response(None, move |_, response| {
            let Some(editor) = editor.upgrade() else {
                return;
            };
            match response {
                "set" => {
                    if let Some(accelerator) = chosen.borrow().clone() {
                        editor.assign(id, Some(accelerator));
                    }
                }
                "remove" => editor.assign(id, None),
                _ => {}
            }
        });
        question.present(Some(&dialog));
    }

    fn reset(&self, id: &str) {
        self.done(self.bindings.reset(id));
    }

    fn reset_all(self: &Rc<Self>) {
        let Some(dialog) = self.dialog.upgrade() else {
            return;
        };
        let question = adw::AlertDialog::builder()
            .heading(crate::i18n::tr("Restore Every Shortcut?"))
            .body(crate::i18n::tr(
                "Every command gets its original shortcut back.",
            ))
            .build();
        question.add_responses(&[
            ("cancel", crate::i18n::tr("Cancel")),
            ("restore", crate::i18n::tr("Restore")),
        ]);
        question.set_close_response("cancel");
        question.set_response_appearance("restore", adw::ResponseAppearance::Destructive);
        let editor = Rc::downgrade(self);
        question.connect_response(Some("restore"), move |_, _| {
            if let Some(editor) = editor.upgrade() {
                editor.done(editor.bindings.reset_all());
            }
        });
        question.present(Some(&dialog));
    }
}

/// Whether a command has its own row. Of two commands with one title (the
/// palette's Reload and the one with its keys), the one with the default
/// shortcuts is shown.
fn shown(command: &commands::Command) -> bool {
    let twins: Vec<&commands::Command> = COMMANDS
        .iter()
        .filter(|other| other.title == command.title)
        .collect();
    let keyed = twins.iter().find(|twin| !twin.accelerators.is_empty());
    match keyed {
        Some(keyed) => keyed.id == command.id,
        None => twins.first().is_some_and(|first| first.id == command.id),
    }
}

/// The accelerators as people read them, joined with "or".
fn labels(accels: &[String]) -> String {
    let mut shown: Vec<String> = Vec::new();
    for accelerator in accels {
        let label = commands::shortcut_label(accelerator);
        // Keypad variants repeat the main key.
        if !label.is_empty() && !shown.contains(&label) {
            shown.push(label);
        }
    }
    shown.join(crate::i18n::tr(" or "))
}

/// The dialog. `changed` runs after every change, to apply the shortcuts.
pub fn dialog(bindings: Rc<dyn Bindings>, changed: impl Fn() + 'static) -> adw::PreferencesDialog {
    let dialog = adw::PreferencesDialog::builder()
        .title(crate::i18n::tr("Keyboard Shortcuts"))
        .search_enabled(true)
        .content_width(620)
        .content_height(680)
        .build();
    let editor = Rc::new(Editor {
        dialog: dialog.downgrade(),
        bindings,
        rows: RefCell::default(),
        changed: Box::new(changed),
    });
    let page = adw::PreferencesPage::builder()
        .title(crate::i18n::tr("Shortcuts"))
        .icon_name("preferences-desktop-keyboard-shortcuts-symbolic")
        .build();
    let intro = adw::PreferencesGroup::builder()
        .description(crate::i18n::tr(
            "Select a command to change its shortcut. Your shortcuts are kept in this profile.",
        ))
        .build();
    let restore = gtk4::Button::builder()
        .label(crate::i18n::tr("Restore All"))
        .valign(gtk4::Align::Center)
        .css_classes(["flat"])
        .build();
    let weak = Rc::downgrade(&editor);
    restore.connect_clicked(move |_| {
        if let Some(editor) = weak.upgrade() {
            editor.reset_all();
        }
    });
    intro.set_header_suffix(Some(&restore));
    page.add(&intro);
    for group in Group::ALL {
        let section = adw::PreferencesGroup::builder()
            .title(crate::i18n::tr(group.title()))
            .build();
        for command in COMMANDS
            .iter()
            .filter(|command| command.group == group && shown(command))
        {
            section.add(&command_row(&editor, command));
        }
        page.add(&section);
    }
    let other = adw::PreferencesGroup::builder()
        .title(crate::i18n::tr("Other shortcuts"))
        .description(crate::i18n::tr("These cannot be changed."))
        .build();
    for (title, keys) in OTHER {
        let row = adw::ActionRow::builder()
            .title(crate::i18n::tr(title))
            .build();
        row.add_suffix(
            &gtk4::Label::builder()
                .label(crate::i18n::tr(keys))
                .css_classes(["shortcut-keys", "secondary-text"])
                .valign(gtk4::Align::Center)
                .build(),
        );
        other.add(&row);
    }
    page.add(&other);
    dialog.add(&page);
    editor.refresh();
    // The rows hold the editor weakly; the dialog keeps it.
    let kept = editor.clone();
    dialog.connect_closed(move |_| {
        let _ = &kept;
    });
    dialog
}

fn command_row(editor: &Rc<Editor>, command: &'static commands::Command) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(crate::i18n::tr(command.title))
        .activatable(command.editable())
        .build();
    let warning = gtk4::Image::builder()
        .icon_name("dialog-warning-symbolic")
        .css_classes(["warning"])
        .valign(gtk4::Align::Center)
        .visible(false)
        .build();
    let keys = gtk4::Label::builder()
        .css_classes(["shortcut-keys"])
        .valign(gtk4::Align::Center)
        .build();
    let reset = gtk4::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text(crate::i18n::tr("Restore the original shortcut"))
        .valign(gtk4::Align::Center)
        .css_classes(["flat", "circular"])
        .visible(false)
        .build();
    reset.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
        "Restore the original shortcut",
    ))]);
    row.add_suffix(&warning);
    row.add_suffix(&keys);
    row.add_suffix(&reset);
    let id = command.id;
    let weak = Rc::downgrade(editor);
    reset.connect_clicked(move |_| {
        if let Some(editor) = weak.upgrade() {
            editor.reset(id);
        }
    });
    if command.editable() {
        let weak = Rc::downgrade(editor);
        row.connect_activated(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.capture(id);
            }
        });
    }
    editor.rows.borrow_mut().push(Row {
        id,
        keys,
        warning,
        reset,
    });
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::gtk_lock;
    use std::collections::BTreeMap;

    /// Bindings kept in memory, as the window keeps them in the profile.
    #[derive(Default)]
    struct Memory(RefCell<BTreeMap<String, Vec<String>>>);

    impl Memory {
        fn publish(&self) {
            commands::set_changed(self.0.borrow().clone());
        }
    }

    impl Bindings for Memory {
        fn set(&self, id: &str, accelerators: Vec<String>) -> Result<(), String> {
            self.0.borrow_mut().insert(id.to_owned(), accelerators);
            self.publish();
            Ok(())
        }
        fn reset(&self, id: &str) -> Result<(), String> {
            self.0.borrow_mut().remove(id);
            self.publish();
            Ok(())
        }
        fn reset_all(&self) -> Result<(), String> {
            self.0.borrow_mut().clear();
            self.publish();
            Ok(())
        }
    }

    fn row<'a>(editor: &'a Editor, id: &str) -> std::cell::Ref<'a, Row> {
        std::cell::Ref::map(editor.rows.borrow(), |rows| {
            rows.iter().find(|row| row.id == id).unwrap()
        })
    }

    #[gtk4::test]
    fn shortcuts_are_changed_moved_from_their_owner_removed_and_restored() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        commands::set_changed(BTreeMap::new());
        let memory = Rc::new(Memory::default());
        let applied = Rc::new(std::cell::Cell::new(0));
        let counted = applied.clone();
        let dialog = dialog(memory.clone(), move || counted.set(counted.get() + 1));
        let editor = {
            // The editor is reached through a row's handler in the app; here
            // through the dialog it belongs to.
            let page = dialog.visible_page().unwrap();
            assert!(page.is::<adw::PreferencesPage>());
            Rc::new(Editor {
                dialog: dialog.downgrade(),
                bindings: memory.clone(),
                rows: RefCell::default(),
                changed: Box::new(|| {}),
            })
        };
        for command in COMMANDS.iter().filter(|command| shown(command)) {
            command_row(&editor, command);
        }
        editor.refresh();
        assert!(editor.rows.borrow().iter().all(|row| row.id != "reload"));
        assert_eq!(row(&editor, "new_tab").keys.label(), "Ctrl+T");
        assert_eq!(row(&editor, "refresh").keys.label(), "Ctrl+R or F5");
        assert_eq!(row(&editor, "about").keys.label(), "None");
        assert!(!row(&editor, "new_tab").reset.is_visible());

        // Ctrl+R moves from Reload to New Tab: Reload keeps F5.
        editor.assign("new_tab", Some("<Control>r".into()));
        assert_eq!(row(&editor, "new_tab").keys.label(), "Ctrl+R");
        assert!(row(&editor, "new_tab").reset.is_visible());
        assert_eq!(row(&editor, "refresh").keys.label(), "F5");
        assert!(commands::conflicts().is_empty());
        assert_eq!(commands::find("new_tab").unwrap().shortcut(), "Ctrl+R");

        // A shortcut written into the profile that clashes is marked.
        memory.set("print", vec!["<Control>t".into()]).unwrap();
        memory.set("bookmarks", vec!["<Control>t".into()]).unwrap();
        editor.refresh();
        assert!(row(&editor, "print").warning.is_visible());
        assert_eq!(
            row(&editor, "print").warning.tooltip_text().unwrap(),
            "Also used by “Open Bookmarks”"
        );

        // Removed, then restored one by one and all together.
        editor.assign("print", None);
        assert_eq!(row(&editor, "print").keys.label(), "None");
        assert!(!row(&editor, "bookmarks").warning.is_visible());
        editor.reset("print");
        assert_eq!(row(&editor, "print").keys.label(), "Ctrl+P");
        editor.done(memory.reset_all());
        assert_eq!(row(&editor, "new_tab").keys.label(), "Ctrl+T");
        assert!(COMMANDS.iter().all(|command| !command.changed()));
        assert_eq!(applied.get(), 0, "the test editor applies nothing");
    }

    #[gtk4::test]
    fn commands_that_share_a_name_are_listed_once_with_their_keys() {
        let _guard = gtk_lock();
        adw::init().unwrap();
        commands::set_changed(BTreeMap::new());
        // The palette's Reload has no keys of its own; the hidden command
        // with that name has Ctrl+R and F5. The list showed the one without
        // keys (fixed in version 0.9.0).
        let reload = commands::find("reload").unwrap();
        assert!(reload.accelerators.is_empty());
        assert_eq!(commands::find("refresh").unwrap().title, reload.title);

        fn rows_titled(widget: &gtk4::Widget, title: &str, found: &mut Vec<adw::ActionRow>) {
            if let Some(row) = widget.downcast_ref::<adw::ActionRow>()
                && row.title() == title
            {
                found.push(row.clone());
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                rows_titled(&current, title, found);
                child = current.next_sibling();
            }
        }
        fn keys_of(widget: &gtk4::Widget) -> Option<String> {
            if let Some(label) = widget.downcast_ref::<gtk4::Label>()
                && label.has_css_class("shortcut-keys")
            {
                return Some(label.label().to_string());
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                if let Some(keys) = keys_of(&current) {
                    return Some(keys);
                }
                child = current.next_sibling();
            }
            None
        }

        let dialog = dialog(Rc::new(Memory::default()), || {});
        let page = dialog.visible_page().unwrap().upcast::<gtk4::Widget>();
        let mut twins = 0;
        for command in COMMANDS {
            let named: Vec<&commands::Command> = COMMANDS
                .iter()
                .filter(|other| other.title == command.title)
                .collect();
            if named.len() < 2 || named[0].id != command.id {
                continue;
            }
            twins += 1;
            let mut rows = Vec::new();
            rows_titled(&page, command.title, &mut rows);
            assert_eq!(
                rows.len(),
                1,
                "“{}” is listed {} times",
                command.title,
                rows.len()
            );
            // The row shows the keys of the command that has them.
            if let Some(keyed) = named.iter().find(|twin| !twin.accelerators.is_empty()) {
                assert_eq!(
                    keys_of(rows[0].upcast_ref()),
                    Some(labels(&keyed.accels())),
                    "the keys of “{}”",
                    command.title
                );
            }
        }
        assert!(twins > 0, "no two commands share a name any more");
        let mut reload = Vec::new();
        rows_titled(&page, "Reload Page", &mut reload);
        assert_eq!(reload.len(), 1);
        assert_eq!(
            keys_of(reload[0].upcast_ref()).as_deref(),
            Some("Ctrl+R or F5")
        );
    }

    #[gtk4::test]
    fn missing_and_fixed_keys_and_the_question_are_readable() {
        let _guard = gtk_lock();
        // Colors do not depend on the display; popovers do not map on a
        // headless Weston without a seat, so the measure runs on X11.
        if crate::test_support::skipped_on_wayland("contrast is measured on X11") {
            return;
        }
        adw::init().unwrap();
        commands::set_changed(BTreeMap::new());
        let memory = Rc::new(Memory::default());
        let window = adw::Window::builder()
            .default_width(900)
            .default_height(760)
            .build();
        window.present();
        let dialog = dialog(memory.clone(), || {});
        dialog.present(Some(&window));
        let page = dialog.visible_page().unwrap();
        crate::contrast::assert_secondary_text_readable("keyboard shortcuts", &page);

        let editor = Rc::new(Editor {
            dialog: dialog.downgrade(),
            bindings: memory,
            rows: RefCell::default(),
            changed: Box::new(|| {}),
        });
        editor.capture("new_tab");
        crate::test_support::settle();
        let question = find_alert(window.upcast_ref()).expect("the question is shown");
        crate::contrast::assert_secondary_text_readable("keyboard shortcuts, question", &question);
        question.force_close();
        dialog.force_close();
        window.destroy();
    }

    fn find_alert(widget: &gtk4::Widget) -> Option<adw::AlertDialog> {
        if let Some(alert) = widget.downcast_ref::<adw::AlertDialog>() {
            return Some(alert.clone());
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            if let Some(alert) = find_alert(&current) {
                return Some(alert);
            }
            child = current.next_sibling();
        }
        None
    }

    #[gtk4::test]
    fn keys_that_would_take_text_are_refused_and_fixed_ones_are_known() {
        let _guard = gtk_lock();
        use gtk4::gdk::{Key, ModifierType};
        assert!(!commands::acceptable(Key::a, ModifierType::empty()));
        assert!(!commands::acceptable(Key::a, ModifierType::SHIFT_MASK));
        assert!(commands::acceptable(Key::a, ModifierType::CONTROL_MASK));
        assert!(commands::acceptable(Key::F4, ModifierType::empty()));
        assert!(commands::fixed("<Primary>q"));
        assert!(commands::fixed("<Control>1"));
        assert!(!commands::fixed("<Control>t"));
        assert_eq!(
            commands::normalize("<Ctrl>T"),
            commands::normalize("<Control>t")
        );
        assert_eq!(
            labels(&["<Control>plus".into(), "<Control>KP_Add".into()]),
            "Ctrl++"
        );
    }
}
