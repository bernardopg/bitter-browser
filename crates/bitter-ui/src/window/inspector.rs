//! Native developer tools dock and element selection.
use super::*;
use bitter_core::inspector_layout::Side;

pub(super) const PICK: &str = "inspect_element";

impl Browser {
    pub(super) fn diagnostics(self: &Rc<Self>, panel: Option<&str>) {
        if let Some(view) = self.developer_view() {
            self.show_panels(&view, panel);
        }
    }

    pub(super) fn toggle_inspector(self: &Rc<Self>) {
        let Some(view) = self.developer_view() else {
            return;
        };
        if inspector_open(&view) {
            super::panels::close_panels(&view);
            view.web.grab_focus();
        } else {
            self.show_panels(&view, None);
        }
    }

    fn developer_view(&self) -> Option<Rc<TabView>> {
        if !preferences::current(&self.preferences).developer_tools {
            self.feedback.add_toast(
                adw::Toast::builder()
                    .title(crate::i18n::tr("Developer tools are off"))
                    .button_label(crate::i18n::tr("Settings"))
                    .action_name("win.preferences")
                    .build(),
            );
            return None;
        }
        self.active()?.view()
    }

    pub(super) fn inspect_element(self: &Rc<Self>) {
        if let Some(view) = self.developer_view() {
            self.show_panels(&view, Some("elements"));
            super::panels::pick_element(&view);
        }
    }

    pub(super) fn install_inspector_keys(self: &Rc<Self>, window: &adw::ApplicationWindow) {
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(browser) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if !is_pick_shortcut(key, modifiers) {
                return glib::Propagation::Proceed;
            }
            browser.inspect_element();
            glib::Propagation::Stop
        });
        window.add_controller(keys);
    }

    pub(super) fn connect_inspector(self: &Rc<Self>, view: &Rc<TabView>) {
        if let Ok(url) = std::env::var("BITTER_DEBUG_PROJECT") {
            let weak = Rc::downgrade(self);
            let tab = Rc::downgrade(view);
            view.web.connect_load_changed(move |web, event| {
                if event == webkit6::LoadEvent::Finished
                    && web.uri().as_deref() == Some(&url)
                    && let (Some(browser), Some(view)) = (weak.upgrade(), tab.upgrade())
                    && !inspector_open(&view)
                    && preferences::current(&browser.preferences).developer_tools
                {
                    browser.show_panels(&view, Some("debug"));
                }
            });
        }
        let weak = Rc::downgrade(self);
        let tab_view = Rc::downgrade(view);
        view.dock.connect_position_notify(move |dock| {
            if let (Some(browser), Some(view)) = (weak.upgrade(), tab_view.upgrade())
                && !view.placing_inspector.get()
            {
                browser.remember_share(dock);
            }
        });
    }

    /// Keeps the share of the tab the docked inspector takes, once the
    /// person stops dragging the handle.
    fn remember_share(self: &Rc<Self>, dock: &gtk4::Paned) {
        if dock.end_child().is_none() {
            return;
        }
        let total = dock_length(dock);
        if total <= 0 {
            return;
        }
        let side = dock_side(dock);
        let share = 1.0 - f64::from(dock.position()) / f64::from(total);
        if let Some(pending) = self.inspector_save.take() {
            pending.remove();
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(Duration::from_millis(400), move || {
            let Some(browser) = weak.upgrade() else {
                return;
            };
            browser.inspector_save.take();
            if let Err(error) = browser.inspector_layout.borrow_mut().set_share(side, share) {
                tracing::warn!("Could not save the inspector's size: {error}");
            }
        });
        self.inspector_save.set(Some(source));
    }

    /// The "Move Inspector to the Other Side" command. It moves the
    /// panels when they hold the dock.
    pub(super) fn switch_inspector_side(&self) {
        let Some(view) = self.active().and_then(|tab| tab.view()) else {
            return;
        };
        if view
            .dock
            .end_child()
            .is_some_and(|child| super::panels::docked(&view, &child))
        {
            let side = dock_side(&view.dock).other();
            if let Err(error) = self.inspector_layout.borrow_mut().set_side(side) {
                tracing::warn!("Could not save where the inspector docks: {error}");
            }
            let share = self.inspector_layout.borrow().share(side);
            place(&view, side, share);
            return;
        }
        let side = self.inspector_layout.borrow().side().other();
        if let Err(error) = self.inspector_layout.borrow_mut().set_side(side) {
            tracing::warn!("Could not save dock side: {error}");
        }
        self.toast(match side {
            Side::Bottom => crate::i18n::tr("The inspector opens at the bottom."),
            Side::Right => crate::i18n::tr("The inspector opens at the side."),
        });
    }
    /// While a page is in full screen, its docked inspector hides.
    pub(super) fn hide_inspector_for_fullscreen(&self, fullscreen: bool) {
        if let Some(view) = self.active().and_then(|tab| tab.view())
            && let Some(child) = view.dock.end_child()
        {
            child.set_visible(!fullscreen);
        }
    }
}

pub(super) fn inspector_open(view: &TabView) -> bool {
    view.panels.borrow().is_some()
}

pub(super) fn dock_side(dock: &gtk4::Paned) -> Side {
    match dock.orientation() {
        gtk4::Orientation::Horizontal => Side::Right,
        _ => Side::Bottom,
    }
}

pub(super) fn dock_length(dock: &gtk4::Paned) -> i32 {
    match dock_side(dock) {
        Side::Bottom => dock.height(),
        Side::Right => dock.width(),
    }
}

/// Lays the dock out for a side and gives the inspector its share once
/// the dock has its size for that side. Until then, positions the dock
/// reports are the browser's, not the person's.
pub(super) fn place(view: &TabView, side: Side, share: f64) {
    view.placing_inspector.set(true);
    view.dock.set_orientation(match side {
        Side::Bottom => gtk4::Orientation::Vertical,
        Side::Right => gtk4::Orientation::Horizontal,
    });
    let dock = view.dock.downgrade();
    let placing = view.placing_inspector.clone();
    // The pane keeps the inspector's size across its first layout for the
    // new side, so the share is applied on the frame after it.
    let frames = Cell::new(0);
    view.dock.add_tick_callback(move |_, _| {
        let Some(dock) = dock.upgrade() else {
            return glib::ControlFlow::Break;
        };
        frames.set(frames.get() + 1);
        let total = dock_length(&dock);
        if total <= 0 || frames.get() < 2 {
            return glib::ControlFlow::Continue;
        }
        dock.set_position((f64::from(total) * (1.0 - share)).round() as i32);
        placing.set(false);

        glib::ControlFlow::Break
    });
}

fn is_pick_shortcut(key: gtk4::gdk::Key, modifiers: gtk4::gdk::ModifierType) -> bool {
    let modifiers = modifiers & gtk4::accelerator_get_default_mod_mask();
    let pressed = gtk4::accelerator_name(key.to_lower(), modifiers).to_string();
    commands::find(PICK).is_some_and(|command| {
        command
            .accels()
            .iter()
            .any(|accel| commands::normalize(accel).as_deref() == Some(pressed.as_str()))
    })
}

#[cfg(test)]
mod tests {
    use super::super::browser_tests::Fixture;
    use super::*;
    use crate::test_support::wait_until;
    use bitter_core::inspector_layout::{DEFAULT_SHARE, InspectorLayout};

    const WAIT: Duration = Duration::from_secs(30);

    fn saved(f: &Fixture) -> InspectorLayout {
        InspectorLayout::open(f.vault.store("inspector.json")).0
    }

    /// The share of the tab the docked inspector takes now.
    fn share(view: &TabView) -> f64 {
        let total = f64::from(dock_length(&view.dock));
        1.0 - f64::from(view.dock.position()) / total
    }

    fn placed(view: &TabView, expected: f64) -> bool {
        !view.placing_inspector.get() && (share(view) - expected).abs() < 0.02
    }

    #[gtk4::test]
    fn the_inspector_docks_in_the_tab_moves_sides_and_keeps_its_size() {
        let f = Fixture::new();
        f.window.window.set_size_request(1200, 900);
        let view = f.active().view().unwrap();
        assert!(wait_until(WAIT, || view.web.height() >= 700));
        assert!(!inspector_open(&view));

        f.browser.command("devtools");
        assert!(wait_until(WAIT, || inspector_open(&view)));
        assert!(view.panels.borrow().is_some());
        assert!(
            !webkit6::prelude::WebViewExt::settings(&view.web)
                .unwrap()
                .enables_developer_extras()
        );
        assert!(inspector_open(&view));
        assert_eq!(view.dock.orientation(), gtk4::Orientation::Vertical);
        assert!(
            wait_until(WAIT, || placed(&view, DEFAULT_SHARE)),
            "share {}",
            share(&view)
        );

        // The person drags the handle: the size is kept for the profile.
        let half = dock_length(&view.dock) / 2;
        view.dock.set_position(half);
        assert!(wait_until(WAIT, || (saved(&f).share(Side::Bottom) - 0.5)
            .abs()
            < 0.02));

        // Closed and opened again, it comes back at that size.
        f.browser.command("devtools");
        assert!(wait_until(WAIT, || view.dock.end_child().is_none()));
        assert!(!inspector_open(&view));
        f.browser.command("devtools");
        assert!(wait_until(WAIT, || view.dock.end_child().is_some()));
        assert!(
            wait_until(WAIT, || placed(&view, 0.5)),
            "share {}",
            share(&view)
        );

        // The other side, remembered for next time.
        f.browser.command("inspector_side");
        assert_eq!(view.dock.orientation(), gtk4::Orientation::Horizontal);
        assert!(
            wait_until(WAIT, || placed(&view, DEFAULT_SHARE)),
            "share {}",
            share(&view)
        );
        assert_eq!(saved(&f).side(), Side::Right);
        f.browser.command("devtools");
        assert!(!inspector_open(&view));
    }

    #[gtk4::test]
    fn the_picker_shortcut_follows_the_shortcuts() {
        let _guard = crate::test_support::gtk_lock();
        use gtk4::gdk::{Key, ModifierType};
        commands::set_changed(Default::default());
        let ctrl_shift = ModifierType::CONTROL_MASK | ModifierType::SHIFT_MASK;
        assert!(is_pick_shortcut(Key::C, ctrl_shift));
        assert!(is_pick_shortcut(Key::c, ctrl_shift));
        assert!(!is_pick_shortcut(Key::c, ModifierType::CONTROL_MASK));
        let mut changed = std::collections::BTreeMap::new();
        changed.insert(PICK.to_owned(), vec!["<Alt>i".to_owned()]);
        commands::set_changed(changed);
        assert!(is_pick_shortcut(Key::i, ModifierType::ALT_MASK));
        assert!(!is_pick_shortcut(Key::c, ctrl_shift));
        commands::set_changed(Default::default());
    }
}
