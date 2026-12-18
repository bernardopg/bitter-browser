//! Split view: two tabs of a workspace side by side.
//!
//! The page area is a pair of panes. The left one is the stack that holds
//! every page; the right one holds the page of the split view's second tab
//! and is hidden while no split view is on screen. Both tabs stay ordinary
//! tabs: the one in use is the active tab, which the toolbar, the address
//! bar and the keyboard act on, and a click or keyboard focus in the other
//! pane makes that one active. Showing a third tab hides the split view
//! until one of its two tabs is shown again.

use super::{Browser, HOME_URI};
use crate::webview::tab::{Tab, TabView};
use bitter_core::session::WorkspaceId;
use gtk4::glib;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::rc::Rc;

/// The two tabs of the split view, by id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Split {
    pub(super) left: String,
    pub(super) right: String,
}

impl Split {
    pub(super) fn holds(&self, id: &str) -> bool {
        self.left == id || self.right == id
    }

    /// The tab beside `id`.
    fn other(&self, id: &str) -> &str {
        if self.left == id {
            &self.right
        } else {
            &self.left
        }
    }
}

/// Builds the page area around the stack of pages: the two panes and the
/// holder of the right one.
pub(super) fn panes(stack: &gtk4::Stack) -> (gtk4::Paned, adw::Bin) {
    let side = adw::Bin::builder()
        .hexpand(true)
        .vexpand(true)
        .visible(false)
        .build();
    let panes = gtk4::Paned::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .start_child(stack)
        .end_child(&side)
        .resize_start_child(true)
        .resize_end_child(true)
        .shrink_start_child(false)
        .shrink_end_child(false)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["split-panes"])
        .build();
    (panes, side)
}

/// Where a split view is in a workspace's saved tabs, which leave out the
/// private ones: the left tab, then the right one. A split view with a
/// private tab, or with a tab of another workspace, is not saved.
pub(super) fn saved_split(split: Option<&Split>, tabs: &[Rc<Tab>]) -> Option<(usize, usize)> {
    let split = split?;
    let position = |id: &str| {
        let index = tabs.iter().position(|tab| tab.id == id)?;
        (!tabs[index].private).then(|| tabs[..index].iter().filter(|tab| !tab.private).count())
    };
    Some((position(&split.left)?, position(&split.right)?))
}

impl Browser {
    /// Makes the pane that is clicked, or that takes the keyboard focus,
    /// the one in use.
    pub(super) fn watch_panes(self: &Rc<Self>) {
        let panes: [(&gtk4::Widget, bool); 2] = [
            (self.stack.upcast_ref(), false),
            (self.side.upcast_ref(), true),
        ];
        for (pane, right) in panes {
            // Watched on the way down, so the page still gets the click.
            let click = gtk4::GestureClick::builder()
                .button(0)
                .propagation_phase(gtk4::PropagationPhase::Capture)
                .build();
            let weak = Rc::downgrade(self);
            click.connect_pressed(move |_, _, _, _| {
                if let Some(browser) = weak.upgrade() {
                    browser.use_pane(right);
                }
            });
            pane.add_controller(click);
            let focus = gtk4::EventControllerFocus::new();
            let weak = Rc::downgrade(self);
            focus.connect_enter(move |_| {
                if let Some(browser) = weak.upgrade() {
                    browser.use_pane(right);
                }
            });
            pane.add_controller(focus);
        }
    }

    /// Makes the tab of a pane the active one, when the split view is on
    /// screen and the other pane is in use.
    pub(super) fn use_pane(self: &Rc<Self>, right: bool) {
        // Focus moves while the panes are being arranged mean nothing.
        if self.arranging_panes.get() {
            return;
        }
        let Some(split) = self.visible_split() else {
            return;
        };
        let id = if right { split.right } else { split.left };
        if self.active().is_some_and(|active| active.id != id) {
            self.select_id(&id);
        }
    }

    /// The split view, while one of its tabs is the active one.
    pub(super) fn visible_split(&self) -> Option<Split> {
        let active = self.active()?;
        self.split
            .borrow()
            .clone()
            .filter(|split| split.holds(&active.id))
    }

    /// Whether the tab's page is on screen: the active tab, or the one
    /// beside it in the split view.
    pub(super) fn on_screen(&self, tab: &Tab) -> bool {
        self.is_active(tab)
            || self
                .visible_split()
                .is_some_and(|split| split.holds(&tab.id))
    }

    /// The tab beside the active one in the split view.
    pub(super) fn beside_active(&self) -> Option<Rc<Tab>> {
        let active = self.active()?;
        let split = self.visible_split()?;
        self.tab_with_id(split.other(&active.id))
    }

    fn tab_with_id(&self, id: &str) -> Option<Rc<Tab>> {
        let (workspace, index) = self.tab_position(id)?;
        self.workspaces.borrow()[workspace.index()]
            .tabs
            .get(index)
            .cloned()
    }

    /// Puts the page of `tab` on screen and returns its view: alone, or
    /// with the tab beside it when it is in the split view.
    pub(super) fn show_panes(self: &Rc<Self>, tab: &Rc<Tab>) -> Rc<TabView> {
        let pair = self
            .split
            .borrow()
            .clone()
            .filter(|split| split.holds(&tab.id))
            .and_then(|split| {
                Some((
                    self.tab_with_id(&split.left)?,
                    self.tab_with_id(&split.right)?,
                ))
            });
        let Some((left, right)) = pair else {
            let view = self.materialize(tab);
            self.place(&view, false);
            self.side.set_visible(false);
            self.mark_panes(None);
            self.stack.set_visible_child(&view.root);
            return view;
        };
        let left_view = self.materialize(&left);
        let right_view = self.materialize(&right);
        self.place(&left_view, false);
        self.place(&right_view, true);
        self.stack.set_visible_child(&left_view.root);
        self.side.set_visible(true);
        self.size_panes();
        let in_right = right.id == tab.id;
        self.mark_panes(Some(in_right));
        if in_right { right_view } else { left_view }
    }

    /// Moves a page to the right pane, or back to the stack of the left one.
    fn place(&self, view: &TabView, right: bool) {
        let root: &gtk4::Widget = view.root.upcast_ref();
        let held = self.side.child();
        let in_right = held.as_ref() == Some(root);
        if right == in_right {
            return;
        }
        if !right {
            self.side.set_child(gtk4::Widget::NONE);
            self.stack.add_child(root);
            return;
        }
        // The page of an earlier split view goes back first.
        if let Some(other) = held {
            self.side.set_child(gtk4::Widget::NONE);
            self.stack.add_child(&other);
        }
        if root.parent().is_some() {
            self.stack.remove(root);
        }
        self.side.set_child(Some(root));
    }

    /// Takes a page out of the window, from whichever pane holds it.
    pub(super) fn remove_page(&self, view: &TabView) {
        let root: &gtk4::Widget = view.root.upcast_ref();
        if self.side.child().as_ref() == Some(root) {
            self.side.set_child(gtk4::Widget::NONE);
        } else {
            self.stack.remove(root);
        }
    }

    /// Gives both panes half of the page area, once per split view; the
    /// person may then drag the divider.
    fn size_panes(self: &Rc<Self>) {
        if self.panes_sized.get() || self.center_divider() {
            return;
        }
        // Not laid out yet, as at startup: again on each frame until it is.
        let weak = Rc::downgrade(self);
        self.panes
            .add_tick_callback(move |_, _| match weak.upgrade() {
                Some(browser)
                    if !browser.panes_sized.get()
                        && browser.visible_split().is_some()
                        && !browser.center_divider() =>
                {
                    glib::ControlFlow::Continue
                }
                _ => glib::ControlFlow::Break,
            });
    }

    /// Puts the divider in the middle, once the page area has a width.
    fn center_divider(&self) -> bool {
        let width = self.panes.width();
        if width > 0 {
            self.panes.set_position(width / 2);
            self.panes_sized.set(true);
        }
        width > 0
    }

    /// Marks the panes of a split view on screen and the one in use.
    fn mark_panes(&self, right_in_use: Option<bool>) {
        let panes: [(&gtk4::Widget, bool); 2] = [
            (self.stack.upcast_ref(), false),
            (self.side.upcast_ref(), true),
        ];
        for (pane, right) in panes {
            if right_in_use.is_some() {
                pane.add_css_class("split-pane");
            } else {
                pane.remove_css_class("split-pane");
            }
            if right_in_use == Some(right) {
                pane.add_css_class("active");
            } else {
                pane.remove_css_class("active");
            }
        }
    }

    /// Shows two tabs side by side, replacing an earlier split view.
    fn start_split(self: &Rc<Self>, left: &Tab, right: &Tab) {
        self.drop_split();
        self.split.replace(Some(Split {
            left: left.id.clone(),
            right: right.id.clone(),
        }));
        self.panes_sized.set(false);
        let tabs = self.sidebar.tab_list();
        tabs.set_split(&left.id, true);
        tabs.set_split(&right.id, true);
        tabs.pair(&left.id, &right.id);
        self.show_active_again();
    }

    /// Forgets the split view and puts the active page back alone. Returns
    /// whether there was one.
    pub(super) fn drop_split(&self) -> bool {
        let Some(split) = self.split.take() else {
            return false;
        };
        let tabs = self.sidebar.tab_list();
        let previous = self.selecting.replace(true);
        tabs.unpair();
        self.selecting.set(previous);
        tabs.set_split(&split.left, false);
        tabs.set_split(&split.right, false);
        if let Some(page) = self.side.child() {
            self.side.set_child(gtk4::Widget::NONE);
            self.stack.add_child(&page);
        }
        self.side.set_visible(false);
        self.stack.set_visible(true);
        self.mark_panes(None);
        if let Some(view) = self.active().and_then(|tab| tab.view()) {
            self.stack.set_visible_child(&view.root);
        }
        true
    }

    /// Ends the split view when `id` is one of its tabs, as when that tab
    /// closes or moves to the other workspace.
    pub(super) fn drop_split_of(&self, id: &str) {
        let held = self
            .split
            .borrow()
            .as_ref()
            .is_some_and(|split| split.holds(id));
        if held {
            self.drop_split();
        }
    }

    /// Selects the active tab once more, to arrange the panes, move the
    /// focus and save the session.
    fn show_active_again(self: &Rc<Self>) {
        let workspace = self.workspace.get();
        let selected = self.workspaces.borrow()[workspace.index()].selected;
        self.select(workspace, selected);
    }

    /// The tab menu's "Open in Split View" and "Close Split View".
    pub(super) fn split_with(self: &Rc<Self>, tab: &Rc<Tab>) {
        let Some(active) = self.active() else {
            return;
        };
        if self
            .visible_split()
            .is_some_and(|split| split.holds(&tab.id))
        {
            self.close_split();
            return;
        }
        if active.id == tab.id {
            self.toast(crate::i18n::tr(
                "Choose another tab to show beside this one.",
            ));
            return;
        }
        let workspace = self.workspace.get();
        if self.tab_position(&tab.id).map(|(found, _)| found) != Some(workspace) {
            self.toast(crate::i18n::tr(
                "Split view needs two tabs of the same workspace.",
            ));
            return;
        }
        self.start_split(&active, tab);
    }

    /// The "Toggle Split View" command: closes the split view on screen,
    /// or shows the active tab beside the next one. A workspace with a
    /// single tab gets a new tab for the right pane.
    pub(super) fn toggle_split(self: &Rc<Self>) {
        if self.visible_split().is_some() {
            self.close_split();
            return;
        }
        let Some(active) = self.active() else {
            return;
        };
        let workspace = self.workspace.get();
        let Some(beside) = self
            .neighbor(workspace)
            .or_else(|| self.new_tab_beside(workspace))
        else {
            return;
        };
        self.start_split(&active, &beside);
    }

    /// The tab after the selected one, or before it at the end of the list.
    fn neighbor(&self, workspace: WorkspaceId) -> Option<Rc<Tab>> {
        let all = self.workspaces.borrow();
        let group = &all[workspace.index()];
        group
            .tabs
            .get(group.selected + 1)
            .or_else(|| group.tabs.get(group.selected.checked_sub(1)?))
            .cloned()
    }

    fn new_tab_beside(self: &Rc<Self>, workspace: WorkspaceId) -> Option<Rc<Tab>> {
        if !self.new_tab(workspace, HOME_URI, false) {
            return None;
        }
        self.neighbor(workspace)
    }

    /// Closes the split view; both tabs stay open.
    pub(super) fn close_split(self: &Rc<Self>) {
        if self.drop_split() {
            self.show_active_again();
        } else {
            self.toast(crate::i18n::tr("No split view is open."));
        }
    }

    /// The "Swap Split Panes" command.
    pub(super) fn swap_split(self: &Rc<Self>) {
        if self.visible_split().is_none() {
            self.toast(crate::i18n::tr("No split view is open."));
            return;
        }
        if let Some(split) = self.split.borrow_mut().as_mut() {
            std::mem::swap(&mut split.left, &mut split.right);
        }
        if let Some(split) = self.split.borrow().clone() {
            let previous = self.selecting.replace(true);
            self.sidebar.tab_list().pair(&split.left, &split.right);
            self.selecting.set(previous);
        }
        self.show_active_again();
    }

    /// The "Focus Other Split Pane" command.
    pub(super) fn focus_other_pane(self: &Rc<Self>) {
        match self.beside_active() {
            Some(tab) => self.select_id(&tab.id),
            None => self.toast(crate::i18n::tr("No split view is open.")),
        }
    }

    /// A page in full screen takes the whole page area: the pane beside it
    /// is hidden until the page leaves full screen.
    pub(super) fn set_page_fullscreen(&self, fullscreen: bool) {
        self.page_fullscreen.set(fullscreen);
        self.hide_inspector_for_fullscreen(fullscreen);
        let split = self.visible_split();
        if !fullscreen {
            self.stack.set_visible(true);
            self.side.set_visible(split.is_some());
        } else if let Some(split) = split
            && let Some(active) = self.active()
        {
            if split.right == active.id {
                self.stack.set_visible(false);
            } else {
                self.side.set_visible(false);
            }
        }
    }

    /// Shows again the split view of a restored workspace. `split` holds
    /// the positions of its tabs.
    pub(super) fn restore_split(&self, workspace: WorkspaceId, split: (usize, usize)) {
        if self.split.borrow().is_some() {
            return;
        }
        let ids = {
            let all = self.workspaces.borrow();
            let tabs = &all[workspace.index()].tabs;
            tabs.get(split.0)
                .zip(tabs.get(split.1))
                .map(|(left, right)| (left.id.clone(), right.id.clone()))
        };
        if let Some((left, right)) = ids {
            let tabs = self.sidebar.tab_list();
            tabs.set_split(&left, true);
            tabs.set_split(&right, true);
            tabs.pair(&left, &right);
            self.split.replace(Some(Split { left, right }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::browser_tests::{BOOKMARKS, Fixture, HISTORY, WAIT};
    use super::*;
    use crate::test_support::{settle, wait_until};
    use bitter_core::session::{self, SavedTab, SavedWorkspace, Session};
    use webkit6::prelude::*;

    /// The ids of the split view's tabs, left then right.
    fn split_ids(f: &Fixture) -> Option<(String, String)> {
        f.browser
            .split
            .borrow()
            .clone()
            .map(|split| (split.left, split.right))
    }

    fn tab_at(f: &Fixture, workspace: WorkspaceId, index: usize) -> Rc<Tab> {
        f.browser.workspaces.borrow()[workspace.index()].tabs[index].clone()
    }

    /// Whether the page of `tab` is the one in the right pane.
    fn in_right_pane(f: &Fixture, tab: &Tab) -> bool {
        tab.view()
            .is_some_and(|view| f.browser.side.child().as_ref() == Some(view.root.upcast_ref()))
    }

    /// Whether the page of `tab` is the one shown in the left pane.
    fn in_left_pane(f: &Fixture, tab: &Tab) -> bool {
        tab.view().is_some_and(|view| {
            f.browser.stack.visible_child().as_ref() == Some(view.root.upcast_ref())
        })
    }

    #[gtk4::test]
    fn two_tabs_share_the_window_and_the_pane_in_use_is_the_active_tab() {
        let f = Fixture::new();
        let main = WorkspaceId::Main;
        f.browser.new_tab(main, HISTORY, true);
        f.browser.new_tab(main, BOOKMARKS, false);
        let home = tab_at(&f, main, 0);
        let history = tab_at(&f, main, 1);
        let bookmarks = tab_at(&f, main, 2);
        assert!(!f.browser.side.is_visible());
        assert!(!bookmarks.has_view(), "a background tab is not loaded yet");

        // The tab menu puts a tab beside the active one, and loads it.
        f.browser.tab_command("tab_split", &history.id);
        assert_eq!(f.toasts(), ["Choose another tab to show beside this one."]);
        f.browser.tab_command("tab_split", &bookmarks.id);
        assert_eq!(
            split_ids(&f),
            Some((history.id.clone(), bookmarks.id.clone()))
        );
        assert!(f.browser.side.is_visible());
        assert!(in_left_pane(&f, &history) && in_right_pane(&f, &bookmarks));
        assert_eq!(f.active().id, history.id, "the left pane stays in use");
        assert!(f.browser.stack.has_css_class("active"));
        assert!(!f.browser.side.has_css_class("active"));
        assert!(f.browser.on_screen(&bookmarks) && !f.browser.on_screen(&home));
        assert!(wait_until(WAIT, || bookmarks.title() == "Bookmarks"));

        // A click or the keyboard focus in the other pane makes it active,
        // and the toolbar follows.
        f.browser.use_pane(true);
        assert_eq!(f.active().id, bookmarks.id);
        assert_eq!(f.entry().text(), super::super::address_text(BOOKMARKS));
        assert!(f.browser.side.has_css_class("active"));
        assert!(!f.browser.stack.has_css_class("active"));
        assert!(in_left_pane(&f, &history) && in_right_pane(&f, &bookmarks));
        f.browser.use_pane(true);
        assert_eq!(f.active().id, bookmarks.id, "the pane in use stays");
        f.browser.command("split_focus");
        assert_eq!(f.active().id, history.id);
        assert_eq!(f.entry().text(), super::super::address_text(HISTORY));

        // Swapping keeps the active tab and changes its side.
        f.browser.command("split_swap");
        assert_eq!(
            split_ids(&f),
            Some((bookmarks.id.clone(), history.id.clone()))
        );
        assert_eq!(f.active().id, history.id);
        assert!(in_left_pane(&f, &bookmarks) && in_right_pane(&f, &history));
        assert!(f.browser.side.has_css_class("active"));

        // A third tab hides the split view; either of its tabs brings it back.
        f.browser.select_id(&home.id);
        assert!(!f.browser.side.is_visible());
        assert!(in_left_pane(&f, &home));
        assert!(!f.browser.stack.has_css_class("split-pane"));
        assert!(split_ids(&f).is_some() && f.browser.visible_split().is_none());
        assert!(!f.browser.on_screen(&history));
        f.browser.use_pane(true);
        assert_eq!(f.active().id, home.id, "a hidden pane cannot be used");
        f.browser.command("split_focus");
        f.browser.command("split_swap");
        assert_eq!(f.toasts(), ["No split view is open."; 2]);
        f.browser.select_id(&bookmarks.id);
        assert!(f.browser.side.is_visible());
        assert!(in_left_pane(&f, &bookmarks) && in_right_pane(&f, &history));

        // The tab menu of a tab in the split view closes it; the tabs stay.
        f.browser.tab_command("tab_split", &history.id);
        assert_eq!(split_ids(&f), None);
        assert!(!f.browser.side.is_visible());
        assert!(f.browser.side.child().is_none());
        assert_eq!(f.active().id, bookmarks.id);
        assert!(in_left_pane(&f, &bookmarks));
        assert_eq!(f.uris(main).len(), 3);
        assert!(history.has_view());
        f.browser.close_split();
        assert_eq!(f.toasts(), ["No split view is open."]);
    }

    /// The controller of type `T` that the split view put on a pane.
    fn controller<T: IsA<glib::Object>>(pane: &impl IsA<gtk4::Widget>) -> T {
        let controllers = pane.observe_controllers();
        (0..controllers.n_items())
            .filter_map(|index| controllers.item(index))
            .find_map(|item| item.downcast::<T>().ok())
            .expect("the pane is watched")
    }

    #[gtk4::test]
    fn a_click_or_the_focus_in_a_pane_puts_it_in_use() {
        let f = Fixture::new();
        let main = WorkspaceId::Main;
        f.browser.new_tab(main, HISTORY, false);
        let (home, history) = (tab_at(&f, main, 0), tab_at(&f, main, 1));
        // A headless window gets no pointer or focus events, so the
        // controllers' signals are sent by hand.
        let click = |pane: &gtk4::Widget| {
            controller::<gtk4::GestureClick>(pane).emit_by_name::<()>("pressed", &[&1, &4.0, &4.0])
        };
        let focus = |pane: &gtk4::Widget| {
            controller::<gtk4::EventControllerFocus>(pane).emit_by_name::<()>("enter", &[])
        };
        let (left, right) = (
            f.browser.stack.clone().upcast::<gtk4::Widget>(),
            f.browser.side.clone().upcast::<gtk4::Widget>(),
        );
        // Without a split view the page area has one pane, always in use.
        click(&right);
        focus(&right);
        assert_eq!(f.active().id, home.id);

        f.browser.command("split_view");
        assert_eq!(split_ids(&f), Some((home.id.clone(), history.id.clone())));
        click(&right);
        assert_eq!(f.active().id, history.id);
        click(&left);
        assert_eq!(f.active().id, home.id);
        focus(&right);
        assert_eq!(f.active().id, history.id);
        focus(&left);
        assert_eq!(f.active().id, home.id);

        // A page in the right pane that enters full screen covers the left.
        focus(&right);
        f.browser.set_page_fullscreen(true);
        assert!(!f.browser.stack.is_visible() && f.browser.side.is_visible());
        f.browser.set_page_fullscreen(false);
        assert!(f.browser.stack.is_visible() && f.browser.side.is_visible());
    }

    #[gtk4::test]
    fn the_command_splits_with_a_neighbor_or_a_new_tab() {
        let f = Fixture::new();
        let (main, second) = (WorkspaceId::Main, WorkspaceId::Second);
        // A single tab gets a new one for the right pane.
        f.browser.command("split_view");
        assert_eq!(f.uris(main), [HOME_URI, HOME_URI]);
        let (first, new) = (tab_at(&f, main, 0), tab_at(&f, main, 1));
        assert_eq!(split_ids(&f), Some((first.id.clone(), new.id.clone())));
        assert_eq!(f.active().id, first.id);
        assert!(new.has_view() && in_right_pane(&f, &new));
        f.browser.command("split_view");
        assert_eq!(split_ids(&f), None);
        assert_eq!(
            f.uris(main).len(),
            2,
            "closing the split view keeps the tabs"
        );

        // The last tab of the list takes the one before it.
        f.browser.select_id(&new.id);
        f.browser.command("split_view");
        assert_eq!(split_ids(&f), Some((new.id.clone(), first.id.clone())));

        // A new split view replaces the one that is not on screen.
        f.browser.new_tab(main, HISTORY, true);
        let history = f.active();
        assert!(!f.browser.side.is_visible());
        f.browser.tab_command("tab_split", &first.id);
        assert_eq!(split_ids(&f), Some((history.id.clone(), first.id.clone())));
        assert!(in_right_pane(&f, &first) && in_left_pane(&f, &history));
        assert!(!in_right_pane(&f, &new));

        // Both tabs must be in the workspace on screen.
        f.browser.new_tab(second, BOOKMARKS, false);
        let far = tab_at(&f, second, 0);
        f.browser.tab_command("tab_split", &far.id);
        assert_eq!(
            f.toasts(),
            ["Split view needs two tabs of the same workspace."]
        );
        assert_eq!(split_ids(&f), Some((history.id.clone(), first.id.clone())));

        // Moving one of its tabs to the other workspace ends the split view.
        f.browser.tab_command("tab_move_workspace", &first.id);
        f.toasts();
        assert_eq!(split_ids(&f), None);
        assert!(!f.browser.side.is_visible() && f.browser.side.child().is_none());
        assert_eq!(f.active().id, first.id);
        assert!(in_left_pane(&f, &first));
    }

    #[gtk4::test]
    fn closing_or_unloading_a_split_tab_leaves_the_other_one_whole() {
        let f = Fixture::new();
        let main = WorkspaceId::Main;
        f.browser.new_tab(main, HISTORY, true);
        f.browser.new_tab(main, BOOKMARKS, false);
        let (home, history, bookmarks) = (
            tab_at(&f, main, 0),
            tab_at(&f, main, 1),
            tab_at(&f, main, 2),
        );
        f.browser.tab_command("tab_split", &bookmarks.id);
        assert!(wait_until(WAIT, || bookmarks.title() == "Bookmarks"));

        // Neither page on screen can be unloaded.
        f.browser.tab_command("tab_unload", &bookmarks.id);
        f.browser.tab_command("tab_unload", &history.id);
        assert_eq!(f.toasts(), ["Switch to another tab to unload this one."; 2]);
        assert!(!f.browser.unload(&bookmarks) && bookmarks.has_view());

        // Hidden behind a third tab, the right pane's tab can be, and
        // loads in its pane when the split view comes back.
        f.browser.select_id(&home.id);
        assert!(f.browser.unload(&bookmarks));
        assert!(!bookmarks.has_view() && f.browser.side.child().is_none());
        f.browser.select_id(&history.id);
        assert!(bookmarks.has_view() && in_right_pane(&f, &bookmarks));
        assert!(in_left_pane(&f, &history));
        assert!(wait_until(WAIT, || bookmarks
            .view()
            .is_some_and(|view| !view.web.is_loading())));

        // A page in full screen takes the whole page area.
        f.browser.set_page_fullscreen(true);
        assert!(f.browser.stack.is_visible() && !f.browser.side.is_visible());
        f.browser.set_page_fullscreen(false);
        assert!(f.browser.stack.is_visible() && f.browser.side.is_visible());
        f.browser.use_pane(true);
        f.browser.set_page_fullscreen(true);
        assert!(!f.browser.stack.is_visible() && f.browser.side.is_visible());
        f.browser.set_page_fullscreen(false);
        assert!(f.browser.stack.is_visible() && f.browser.side.is_visible());

        // Closing the tab in use ends the split view; the other tab stays
        // open with its page.
        assert_eq!(f.active().id, bookmarks.id);
        f.browser.close(&bookmarks.id);
        assert_eq!(split_ids(&f), None);
        assert!(!f.browser.side.is_visible() && f.browser.side.child().is_none());
        assert_eq!(f.uris(main), [HOME_URI, HISTORY]);
        assert!(history.has_view());
        let active = f.active();
        assert!(in_left_pane(&f, &active));
        assert!(!f.browser.stack.has_css_class("split-pane"));

        // Closing the tab beside the active one does the same.
        f.browser.select_id(&history.id);
        f.browser.tab_command("tab_split", &home.id);
        assert!(in_right_pane(&f, &home));
        f.browser.close(&home.id);
        assert_eq!(split_ids(&f), None);
        assert_eq!(f.active().id, history.id);
        assert!(in_left_pane(&f, &history) && !f.browser.side.is_visible());
        settle();
    }

    #[gtk4::test]
    fn the_split_view_is_saved_and_restored_without_private_tabs() {
        let f = Fixture::prepared(|profile| {
            session::save(
                &profile.data_dir().join("session.json"),
                Session {
                    workspace: WorkspaceId::Main,
                    workspaces: [
                        SavedWorkspace {
                            selected: 2,
                            tabs: [HOME_URI, HISTORY, BOOKMARKS]
                                .map(|uri| SavedTab::new(uri, uri))
                                .to_vec(),
                            split: Some((2, 0)),
                            ..Default::default()
                        },
                        SavedWorkspace::default(),
                        Default::default(),
                        Default::default(),
                        Default::default(),
                    ],
                    pins: Vec::new(),
                },
            )
            .unwrap();
        });
        let main = WorkspaceId::Main;
        let (home, history, bookmarks) = (
            tab_at(&f, main, 0),
            tab_at(&f, main, 1),
            tab_at(&f, main, 2),
        );
        // Both tabs of the split view load; the third one waits.
        assert_eq!(split_ids(&f), Some((bookmarks.id.clone(), home.id.clone())));
        assert_eq!(f.active().id, bookmarks.id);
        assert!(f.browser.side.is_visible());
        assert!(in_left_pane(&f, &bookmarks) && in_right_pane(&f, &home));
        assert!(!history.has_view());
        // The divider starts in the middle.
        assert!(wait_until(WAIT, || f.browser.panes_sized.get()));
        let (width, position) = (f.browser.panes.width(), f.browser.panes.position());
        assert!((position - width / 2).abs() <= 1, "{position} of {width}");

        let stored = |f: &Fixture| {
            f.browser.save_snapshot();
            settle();
            session::load_from(&f.vault.store("session.json")).unwrap()
        };
        assert!(wait_until(WAIT, || stored(&f).workspaces[0].split == Some((2, 0))));

        // Private tabs are not saved, so positions leave them out.
        assert!(f.browser.new_tab_in(main, HOME_URI, false, true));
        let private = tab_at(&f, main, 3);
        f.browser.select_id(&private.id);
        for _ in 0..3 {
            f.browser.reorder(-1);
        }
        assert!(tab_at(&f, main, 0).private);
        assert!(wait_until(WAIT, || stored(&f).workspaces[0].split == Some((2, 0))));
        // A split view with a private tab is not saved at all.
        f.browser.select_id(&bookmarks.id);
        f.browser.tab_command("tab_split", &private.id);
        assert_eq!(
            split_ids(&f),
            Some((bookmarks.id.clone(), private.id.clone()))
        );
        assert!(wait_until(WAIT, || stored(&f).workspaces[0]
            .split
            .is_none()));
        f.browser.command("split_view");
        assert!(wait_until(WAIT, || stored(&f).workspaces[0]
            .split
            .is_none()));
        assert_eq!(saved_split(None, std::slice::from_ref(&home)), None);
    }
}
