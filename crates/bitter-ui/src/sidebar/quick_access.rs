//! Profile-local footer. Only explicitly offered commands may be restored.
use crate::{commands, i18n::tr};
use bitter_core::vault::Store;
use gtk4::prelude::*;
use std::{cell::RefCell, rc::Rc};

const DEFAULTS: [&str; 5] = [
    "new_private_tab",
    "history",
    "bookmarks",
    "downloads",
    "preferences",
];
const CHOICES: &[&str] = &[
    "new_private_tab",
    "history",
    "bookmarks",
    "downloads",
    "new_tab",
    "reopen_tab",
    "new_folder",
    "pin_tab",
    "bookmark_page",
    "find",
    "palette",
    "split_view",
    "split_swap",
    "zen_mode",
    "fullscreen",
    "print",
    "site_permissions",
    "clear_data",
    "devtools",
    "shortcuts",
    "about",
    "preferences",
];

struct Footer {
    grid: gtk4::glib::WeakRef<gtk4::Grid>,
    store: Store,
    pins: RefCell<Vec<&'static str>>,
}

fn selected(store: &Store) -> Vec<&'static str> {
    let Some(ids) = store
        .read(4096)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok())
    else {
        return DEFAULTS.to_vec();
    };
    CHOICES
        .iter()
        .copied()
        .filter(|id| ids.iter().any(|value| value == id))
        .collect()
}

impl Footer {
    fn render(&self) {
        let Some(grid) = self.grid.upgrade() else {
            return;
        };
        while let Some(child) = grid.last_child() {
            if child.has_css_class("profile-button") {
                break;
            }
            grid.remove(&child);
        }
        for (index, id) in self.pins.borrow().iter().enumerate() {
            let Some(cmd) = commands::find(id) else {
                continue;
            };
            let icon = gtk4::Image::from_icon_name(cmd.icon);
            icon.set_pixel_size(20);
            let button = gtk4::Button::builder()
                .child(&icon)
                .action_name(format!("win.{id}"))
                .tooltip_text(commands::tooltip(cmd.title, id))
                .css_classes(["flat"])
                .build();
            button.update_property(&[gtk4::accessible::Property::Label(tr(cmd.title))]);
            let n = index as i32 + 1;
            grid.attach(&button, n % 6, n / 6, 1, 1);
        }
    }

    fn save(&self, pins: Vec<&'static str>) -> bool {
        if self
            .store
            .write_durably(&serde_json::to_vec(&pins).expect("string list"))
            .is_err()
        {
            return false;
        }
        self.pins.replace(pins);
        self.render();
        true
    }

    fn customize(self: &Rc<Self>, anchor: &gtk4::Box) {
        let pop = gtk4::Popover::builder()
            .position(gtk4::PositionType::Top)
            .build();
        let body = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        let title = gtk4::Label::new(Some(tr("Pin shortcuts to the sidebar")));
        title.add_css_class("heading");
        body.append(&title);
        let list = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        let error = gtk4::Label::new(Some(tr("Could not save shortcuts")));
        error.add_css_class("error");
        error.set_visible(false);
        for &id in CHOICES {
            let Some(cmd) = commands::find(id) else {
                continue;
            };
            let check = gtk4::CheckButton::with_label(tr(cmd.title));
            check.set_active(self.pins.borrow().contains(&id));
            let this = self.clone();
            let error = error.clone();
            check.connect_toggled(move |check| {
                let active = check.is_active();
                if active == this.pins.borrow().contains(&id) {
                    return;
                }
                let next = CHOICES
                    .iter()
                    .copied()
                    .filter(|&key| {
                        if key == id {
                            active
                        } else {
                            this.pins.borrow().contains(&key)
                        }
                    })
                    .collect();
                let saved = this.save(next);
                error.set_visible(!saved);
                if !saved {
                    check.set_active(!active);
                }
            });
            list.append(&check);
        }
        body.append(
            &gtk4::ScrolledWindow::builder()
                .min_content_height(280)
                .hscrollbar_policy(gtk4::PolicyType::Never)
                .child(&list)
                .build(),
        );
        body.append(&error);
        let reset = gtk4::Button::with_label(tr("Restore defaults"));
        let this = self.clone();
        let weak = pop.downgrade();
        reset.connect_clicked(move |_| {
            if this.save(DEFAULTS.to_vec()) {
                if let Some(pop) = weak.upgrade() {
                    pop.popdown();
                }
            } else {
                error.set_visible(true);
            }
        });
        body.append(&reset);
        pop.set_child(Some(&body));
        pop.set_parent(anchor);
        pop.connect_closed(|p| p.unparent());
        pop.popup();
    }
}

pub fn build(profile: &gtk4::Button, store: Store) -> gtk4::Box {
    let anchor = gtk4::Box::builder().css_classes(["quick-access"]).build();
    let grid = gtk4::Grid::builder()
        .column_homogeneous(true)
        .row_homogeneous(true)
        .hexpand(true)
        .build();
    grid.attach(profile, 0, 0, 1, 1);
    anchor.append(&grid);
    let footer = Rc::new(Footer {
        grid: grid.downgrade(),
        pins: RefCell::new(selected(&store)),
        store,
    });
    footer.render();
    let click = gtk4::GestureClick::builder()
        .button(gtk4::gdk::BUTTON_SECONDARY)
        .propagation_phase(gtk4::PropagationPhase::Capture)
        .build();
    let this = footer.clone();
    click.connect_pressed(move |gesture, _, _, _| {
        if let Some(anchor) = gesture.widget().and_downcast::<gtk4::Box>() {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            this.customize(&anchor);
        }
    });
    anchor.add_controller(click);
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(move |controller, key, _, mods| {
        if (key == gtk4::gdk::Key::Menu
            || (key == gtk4::gdk::Key::F10 && mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK)))
            && let Some(anchor) = controller.widget().and_downcast::<gtk4::Box>()
        {
            footer.customize(&anchor);
            return gtk4::glib::Propagation::Stop;
        }
        gtk4::glib::Propagation::Proceed
    });
    anchor.add_controller(keys);
    anchor
}

#[test]
fn persisted_actions_are_unique_and_allowlisted() {
    let dir = tempfile::tempdir().unwrap();
    let store: Store = dir.path().join("footer.json").into();
    assert_eq!(selected(&store), DEFAULTS);
    store
        .write_durably(br#"["history","history","close_tab","preferences"]"#)
        .unwrap();
    assert_eq!(selected(&store), ["history", "preferences"]);
    store.write_durably(b"[]").unwrap();
    assert!(selected(&store).is_empty());
    assert!(CHOICES.iter().all(|id| commands::find(id).is_some()));
}

#[gtk4::test]
fn footer_toggles_persist_and_reset_without_removing_the_profile() {
    use crate::test_support;
    let _guard = test_support::gtk_lock();
    let dir = tempfile::tempdir().unwrap();
    let store: Store = dir.path().join("footer.json").into();
    let profile = gtk4::Button::new();
    profile.add_css_class("profile-button");
    let anchor = build(&profile, store.clone());
    let window = gtk4::Window::builder()
        .application(&test_support::app())
        .child(&anchor)
        .build();
    window.present();
    test_support::settle();
    let grid = anchor.first_child().and_downcast::<gtk4::Grid>().unwrap();
    let action = |column| {
        grid.child_at(column, 0)
            .and_downcast::<gtk4::Button>()
            .unwrap()
            .action_name()
            .unwrap()
    };
    assert_eq!(action(1), "win.new_private_tab");
    let gesture = anchor
        .observe_controllers()
        .iter::<gtk4::glib::Object>()
        .flatten()
        .find_map(|c| c.downcast::<gtk4::GestureClick>().ok())
        .unwrap();
    gesture.emit_by_name::<()>("pressed", &[&1i32, &0.0f64, &0.0f64]);
    let pop = anchor.last_child().and_downcast::<gtk4::Popover>().unwrap();
    let body = pop.child().unwrap();
    let scroll = body
        .first_child()
        .unwrap()
        .next_sibling()
        .and_downcast::<gtk4::ScrolledWindow>()
        .unwrap();
    let list = scroll
        .child()
        .and_downcast::<gtk4::Viewport>()
        .unwrap()
        .child()
        .unwrap();
    let checks: Vec<_> = list
        .observe_children()
        .iter::<gtk4::glib::Object>()
        .map(|item| item.unwrap().downcast::<gtk4::CheckButton>().unwrap())
        .collect();
    assert_eq!(checks.len(), CHOICES.len());
    checks[0].set_active(false);
    assert_eq!(action(1), "win.history");
    assert!(!selected(&store).contains(&"new_private_tab"));
    for check in &checks {
        check.set_active(true);
    }
    assert_eq!(selected(&store), CHOICES);
    assert!(grid.child_at(0, 1).is_some());
    body.last_child()
        .and_downcast::<gtk4::Button>()
        .unwrap()
        .emit_clicked();
    assert_eq!(selected(&store), DEFAULTS);
    assert_eq!(action(1), "win.new_private_tab");
    assert!(grid.child_at(0, 1).is_none());
    assert_eq!(grid.child_at(0, 0).unwrap(), profile);
    window.close();
}
