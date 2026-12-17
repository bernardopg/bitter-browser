//! The Web Inspector: opening and closing it, the element picker shortcut
//! and the window it uses when it is not docked.
//!
//! WebKit's public API can show and close the inspector but cannot start
//! its element picker. The inspector starts it on its own shortcut,
//! Ctrl+Shift+C, so the browser hands that key press to the inspector:
//! people press it on the page, as in other browsers.

use super::*;
use crate::webview::tab::InspectorWindow;
use bitter_core::inspector_layout::Side;

/// The command whose shortcut starts the element picker. Its key presses
/// are handed to the inspector, so it is not an application accelerator.
pub(super) const PICK: &str = "inspect_element";

impl Browser {
    /// Opens Bitter DevTools of the active tab on `panel`, or on the panel
    /// shown last. Use the same developer tools preference as the Web
    /// Inspector.
    pub(super) fn diagnostics(self: &Rc<Self>, panel: Option<&str>) {
        if self.active_inspector().is_some()
            && let Some(view) = self.active().and_then(|tab| tab.view())
        {
            self.show_panels(&view, panel);
        }
    }

    /// Shows the inspector of the active tab, or closes it when it shows.
    pub(super) fn toggle_inspector(&self) {
        let Some(inspector) = self.active_inspector() else {
            return;
        };
        if inspector_shown(&inspector) {
            inspector.close();
        } else {
            inspector.show();
        }
    }

    /// The inspector of the active tab, when developer tools are on. Says
    /// how to turn them on otherwise.
    fn active_inspector(&self) -> Option<webkit6::WebInspector> {
        if !preferences::current(&self.preferences).developer_tools {
            self.feedback.add_toast(
                adw::Toast::builder()
                    .title("Developer tools are off")
                    .button_label("Settings")
                    .action_name("win.preferences")
                    .build(),
            );
            return None;
        }
        self.active()?.view()?.web.inspector()
    }

    /// From the command palette: shows the inspector, whose crosshair
    /// button (or the shortcut, pressed again) starts the picker.
    pub(super) fn inspect_element(&self) {
        if let Some(inspector) = self.active_inspector() {
            inspector.show();
        }
    }

    /// Hands the picker shortcut to the inspector when it is pressed on the
    /// page. With the inspector closed, the first press opens it: its page
    /// loads after the key press is gone, so the next press starts the
    /// picker.
    pub(super) fn install_inspector_keys(self: &Rc<Self>, window: &adw::ApplicationWindow) {
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |controller, key, _, modifiers| {
            let Some(browser) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if !is_pick_shortcut(key, modifiers) {
                return glib::Propagation::Proceed;
            }
            // In the inspector the key is its own.
            let window = controller.widget();
            let focus = window.and_then(|window| window.root()?.focus());
            let Some(inspector) = browser.active_inspector() else {
                return glib::Propagation::Stop;
            };
            let Some(view) = inspector.web_view().filter(|_| inspector_shown(&inspector)) else {
                inspector.show();
                return glib::Propagation::Stop;
            };
            let view_widget = view.clone().upcast::<gtk4::Widget>();
            if focus.is_some_and(|focus| focus == view_widget || focus.is_ancestor(&view_widget)) {
                return glib::Propagation::Proceed;
            }
            controller.forward(&view);
            glib::Propagation::Stop
        });
        window.add_controller(keys);
    }

    /// Hosts the tab's inspector in the browser's own dock and window:
    /// WebKit asks through `attach`, `detach` and `open-window`, and the
    /// browser places the inspector's view itself. A second `attach` while
    /// the inspector is docked comes from its dock buttons: the signal does
    /// not say which side, so it moves the dock to the other one.
    pub(super) fn connect_inspector(self: &Rc<Self>, view: &Rc<TabView>) {
        let Some(inspector) = view.web.inspector() else {
            return;
        };
        let weak = Rc::downgrade(self);
        let tab_view = Rc::downgrade(view);
        inspector.connect_attach(move |inspector| {
            let (Some(browser), Some(view)) = (weak.upgrade(), tab_view.upgrade()) else {
                return false;
            };
            browser.dock_inspector(&view, inspector, None)
        });
        let weak = Rc::downgrade(self);
        let tab_view = Rc::downgrade(view);
        inspector.connect_detach(move |inspector| {
            let (Some(browser), Some(view)) = (weak.upgrade(), tab_view.upgrade()) else {
                return false;
            };
            browser.undock(&view);
            browser.inspector_window(&view, inspector)
        });
        let weak = Rc::downgrade(self);
        let tab_view = Rc::downgrade(view);
        inspector.connect_open_window(move |inspector| {
            let (Some(browser), Some(view)) = (weak.upgrade(), tab_view.upgrade()) else {
                return false;
            };
            browser.inspector_window(&view, inspector)
        });
        let weak = Rc::downgrade(self);
        let tab_view = Rc::downgrade(view);
        inspector.connect_closed(move |_| {
            let Some(view) = tab_view.upgrade() else {
                return;
            };
            close_window(&view);
            if view
                .panels
                .borrow()
                .as_ref()
                .is_some_and(|p| p.frame.parent().is_none())
            {
                super::panels::close_panels(&view);
            }
            let Some(browser) = weak.upgrade() else {
                return;
            };
            browser.undock(&view);
            if browser
                .active()
                .and_then(|tab| tab.view())
                .is_some_and(|active| Rc::ptr_eq(&active, &view))
            {
                view.web.grab_focus();
            }
        });
        let weak = Rc::downgrade(self);
        let tab_view = Rc::downgrade(view);
        view.dock.connect_position_notify(move |dock| {
            if let (Some(browser), Some(view)) = (weak.upgrade(), tab_view.upgrade())
                && !view.placing_inspector.get()
            {
                browser.remember_share(dock);
            }
        });
        // The window follows the page to other sites.
        let tab_view = Rc::downgrade(view);
        view.web.connect_uri_notify(move |page| {
            if let Some(view) = tab_view.upgrade() {
                name_window(&view, page.uri().as_deref());
            }
        });
    }

    /// Docks the inspector of a tab view at `side`, or at the saved side.
    /// Asked again while docked, moves it to the other side.
    fn dock_inspector(
        &self,
        view: &TabView,
        inspector: &webkit6::WebInspector,
        side: Option<Side>,
    ) -> bool {
        let Some(inspector_view) = inspector.web_view() else {
            return false;
        };
        let docked = view
            .dock
            .end_child()
            .is_some_and(|child| child == inspector_view);
        let side = match side {
            Some(side) => side,
            None if docked => dock_side(&view.dock).other(),
            None => self.inspector_layout.borrow().side(),
        };
        if let Err(error) = self.inspector_layout.borrow_mut().set_side(side) {
            tracing::warn!("Could not save where the inspector docks: {error}");
        }
        if !docked {
            close_window(view);
            if inspector_view.parent().is_some() {
                // Not the browser's: leave it to WebKit.
                return false;
            }
            super::panels::suspend_panels(view);
            view.dock.set_end_child(Some(&inspector_view));
        }
        let share = self.inspector_layout.borrow().share(side);
        place(view, side, share);
        true
    }

    /// Takes the inspector out of the dock of a tab view. The panels stay
    /// when they hold the dock: WebKit says the inspector closed after
    /// they took its place.
    fn undock(&self, view: &TabView) {
        if view
            .dock
            .end_child()
            .is_some_and(|child| !super::panels::docked(view, &child))
        {
            view.dock.set_end_child(None::<&gtk4::Widget>);
        }
    }

    /// Shows the inspector in a window of the browser: a header bar with
    /// the site, buttons to dock it again, and the size it had last time.
    fn inspector_window(
        self: &Rc<Self>,
        view: &Rc<TabView>,
        inspector: &webkit6::WebInspector,
    ) -> bool {
        let Some(inspector_view) = inspector.web_view() else {
            return false;
        };
        // WebKit asks again with `open-window` after `detach`.
        if view.inspector_window.borrow().as_ref().is_some_and(|open| {
            inspector_view
                .root()
                .is_some_and(|root| root == open.window.clone().upcast::<gtk4::Root>())
        }) {
            return true;
        }
        if inspector_view.parent().is_some() {
            return false;
        }
        close_window(view);
        let (width, height) = self.inspector_layout.borrow().window();
        let title = adw::WindowTitle::new("Web Inspector", "");
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        for (side, icon, tooltip) in [
            (Side::Bottom, "go-bottom-symbolic", "Dock at the Bottom"),
            (
                Side::Right,
                "sidebar-show-right-symbolic",
                "Dock at the Side",
            ),
        ] {
            let button = gtk4::Button::builder()
                .icon_name(icon)
                .tooltip_text(tooltip)
                .build();
            button.update_property(&[gtk4::accessible::Property::Label(tooltip)]);
            let weak = Rc::downgrade(self);
            let tab_view = Rc::downgrade(view);
            let inspector = inspector.downgrade();
            button.connect_clicked(move |_| {
                let (Some(browser), Some(view), Some(inspector)) =
                    (weak.upgrade(), tab_view.upgrade(), inspector.upgrade())
                else {
                    return;
                };
                if let Err(error) = browser.inspector_layout.borrow_mut().set_side(side) {
                    tracing::warn!("Could not save where the inspector docks: {error}");
                }
                if inspector.is_attached() {
                    browser.dock_inspector(&view, &inspector, Some(side));
                } else {
                    dock_again(&view, &inspector, 4);
                }
            });
            header.pack_end(&button);
        }
        let content = adw::ToolbarView::new();
        content.add_top_bar(&header);
        content.set_content(Some(&inspector_view));
        let window = adw::Window::builder()
            .default_width(width)
            .default_height(height)
            .content(&content)
            .icon_name(crate::APP_ID)
            .build();
        window.add_css_class("inspector-window");
        let weak = Rc::downgrade(self);
        let inspector_ref = inspector.downgrade();
        window.connect_close_request(move |window| {
            if let Some(browser) = weak.upgrade() {
                browser.remember_window(window);
            }
            // Closing the window closes the inspector; WebKit then says so.
            if let Some(inspector) = inspector_ref.upgrade() {
                inspector.close();
            }
            glib::Propagation::Proceed
        });
        *view.inspector_window.borrow_mut() = Some(InspectorWindow {
            window: window.clone(),
            title,
        });
        name_window(view, view.web.uri().as_deref());
        window.present();
        true
    }

    /// Keeps the size of the inspector's window for next time.
    fn remember_window(&self, window: &adw::Window) {
        let size = window.default_size();
        if let Err(error) = self.inspector_layout.borrow_mut().set_window(size) {
            tracing::warn!("Could not save the inspector window's size: {error}");
        }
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
        let Some(inspector) = self.active_inspector() else {
            return;
        };
        let side = if view.dock.end_child().is_some() {
            dock_side(&view.dock).other()
        } else {
            self.inspector_layout.borrow().side().other()
        };
        if view.dock.end_child().is_some() {
            self.dock_inspector(&view, &inspector, Some(side));
            return;
        }
        if let Err(error) = self.inspector_layout.borrow_mut().set_side(side) {
            tracing::warn!("Could not save where the inspector docks: {error}");
        }
        if inspector_shown(&inspector) {
            inspector.attach();
        } else {
            self.toast(match side {
                Side::Bottom => "The inspector opens at the bottom.",
                Side::Right => "The inspector opens at the side.",
            });
        }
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

/// Whether a tab view's inspector or panels show, docked or in a window:
/// the memory saver keeps such tabs loaded.
pub(super) fn inspector_open(view: &TabView) -> bool {
    view.panels.borrow().is_some()
        || view.dock.end_child().is_some()
        || view.inspector_window.borrow().is_some()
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

/// Asks WebKit to dock the inspector, again a few times: just after it left
/// the tab, WebKit ignores the request for a moment.
fn dock_again(view: &Rc<TabView>, inspector: &webkit6::WebInspector, tries: u32) {
    inspector.attach();
    if tries == 0 {
        return;
    }
    let view = Rc::downgrade(view);
    let inspector = inspector.downgrade();
    glib::timeout_add_local_once(Duration::from_millis(500), move || {
        if let (Some(view), Some(inspector)) = (view.upgrade(), inspector.upgrade())
            && view.dock.end_child().is_none()
            && view.inspector_window.borrow().is_some()
        {
            dock_again(&view, &inspector, tries - 1);
        }
    });
}

/// Closes the browser's inspector window of a tab view, leaving its
/// inspector alone.
fn close_window(view: &TabView) {
    // Dropping it destroys the window.
    view.inspector_window.borrow_mut().take();
}

/// Names the inspector's window after the page it inspects.
fn name_window(view: &TabView, uri: Option<&str>) {
    if let Some(InspectorWindow { window, title }) = view.inspector_window.borrow().as_ref() {
        window.set_title(Some(&inspector_title(uri)));
        title.set_subtitle(&host_of(uri).unwrap_or_default());
    }
}

fn host_of(uri: Option<&str>) -> Option<String> {
    uri.and_then(|uri| url::Url::parse(uri).ok())
        .and_then(|url| url.host_str().map(str::to_owned))
}

/// Whether the inspector shows, docked or in its own window.
fn inspector_shown(inspector: &webkit6::WebInspector) -> bool {
    inspector.web_view().is_some_and(|view| view.is_visible())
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

/// "Web Inspector — example.com" for the inspector's own window.
fn inspector_title(uri: Option<&str>) -> String {
    match host_of(uri) {
        Some(host) => format!("Web Inspector — {host}"),
        None => "Web Inspector".to_owned(),
    }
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
        // WebKit docks the inspector only beside a page that has room.
        f.window.window.set_size_request(1200, 900);
        let view = f.active().view().unwrap();
        assert!(wait_until(WAIT, || view.web.height() >= 700));
        assert!(!inspector_open(&view));

        f.browser.command("devtools");
        let opened = wait_until(WAIT, || inspector_open(&view));
        let inspector = view.web.inspector().unwrap();
        assert!(
            view.dock.end_child().is_some(),
            "opened={opened} window={} can_attach={} attached={} mapped={} size={}x{}",
            view.inspector_window.borrow().is_some(),
            inspector.can_attach(),
            inspector.is_attached(),
            view.web.is_mapped(),
            view.web.width(),
            view.web.height()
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

        // Its own window: named after the page, gone when it docks again.
        inspector.detach();
        assert!(wait_until(WAIT, || view
            .inspector_window
            .borrow()
            .is_some()));
        assert!(view.dock.end_child().is_none());
        assert!(inspector_open(&view));
        let title = view
            .inspector_window
            .borrow()
            .as_ref()
            .unwrap()
            .window
            .title();
        assert!(title.is_some_and(|title| title.starts_with("Web Inspector")));
        // Right after it leaves the tab, WebKit ignores a request to dock
        // it again for a moment (its `can-attach` stays false throughout).
        let docked = (0..10).any(|_| {
            inspector.attach();
            wait_until(Duration::from_secs(2), || view.dock.end_child().is_some())
        });
        assert!(docked, "the inspector did not dock again");
        assert!(view.inspector_window.borrow().is_none());
        assert_eq!(view.dock.orientation(), gtk4::Orientation::Horizontal);

        // Full screen of the page hides the dock until it ends.
        f.browser.hide_inspector_for_fullscreen(true);
        assert!(!view.dock.end_child().unwrap().is_visible());
        f.browser.hide_inspector_for_fullscreen(false);
        assert!(view.dock.end_child().unwrap().is_visible());

        inspector.close();
        assert!(wait_until(WAIT, || !inspector_open(&view)));
    }

    #[test]
    fn the_inspector_window_is_named_after_the_page() {
        assert_eq!(
            inspector_title(Some("https://docs.example.org/a?b")),
            "Web Inspector — docs.example.org"
        );
        assert_eq!(
            inspector_title(Some("bitter://newtab")),
            "Web Inspector — newtab"
        );
        assert_eq!(inspector_title(None), "Web Inspector");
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
