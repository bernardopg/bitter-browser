//! Drives a real browser window on a temporary profile. Pages are internal
//! ones or loopback addresses that refuse the connection, so nothing leaves
//! the machine.

use super::*;
use crate::test_support::{gtk_lock, settle, wait_until};
use bitter_core::config::ConfigStore;
use bitter_core::paths::Profile;
use std::sync::MutexGuard;

pub(super) const HISTORY: &str = "bitter://history";
pub(super) const BOOKMARKS: &str = "bitter://bookmarks";
/// A loopback page that cannot load: nothing listens on its port.
///
/// A fixed low port is not safe: on a CI runner the load to port 9 never
/// failed (found on 2026-11-29).
pub(super) static WEB: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let port = crate::test_support::refused_port();
    format!("http://127.0.0.1:{port}/page")
});
pub(super) const WAIT: Duration = Duration::from_secs(20);

pub(super) struct Fixture {
    pub(super) browser: Rc<Browser>,
    pub(super) window: BitterWindow,
    pub(super) profile: Profile,
    /// The profile's encrypted documents, as the window uses them.
    pub(super) vault: bitter_core::vault::Vault,
    pub(super) key: bitter_core::vault::Key,
    pub(super) dir: std::path::PathBuf,
    _guard: MutexGuard<'static, ()>,
}

impl Fixture {
    pub(super) fn new() -> Self {
        Self::prepared(|_| {})
    }

    /// Builds the window after `prepare` wrote files into the profile, the
    /// way an earlier version left them: the default profile takes them
    /// over when it is unlocked.
    pub(super) fn prepared(prepare: impl FnOnce(&Profile)) -> Self {
        Self::with_host(prepare, None)
    }

    pub(super) fn with_host(
        prepare: impl FnOnce(&Profile),
        host: Option<Rc<dyn ProfileHost>>,
    ) -> Self {
        let guard = gtk_lock();
        let dir = crate::test_support::web_profile_dir();
        let profile =
            Profile::open_at(&dir.join("config"), &dir.join("data"), &dir.join("cache")).unwrap();
        prepare(&profile);
        let entry = bitter_core::profiles::ProfileEntry {
            id: profile.id().to_owned(),
            name: "Default".to_owned(),
            protection: Some(bitter_core::profiles::Protection::KeyFile),
            color: 0,
        };
        let key = bitter_core::vault::Key::generate().unwrap();
        let unlocked = crate::profile_session::unlock(&profile, &entry, key.clone())
            .unwrap_or_else(|error| panic!("the test profile did not open: {error}"));
        let vault = unlocked.data.vault.clone();
        let window = BitterWindow::new(
            &crate::test_support::app(),
            &unlocked.data,
            unlocked.history,
            unlocked.bookmarks,
            unlocked.config,
            host,
        );
        window.present();
        let browser = window.browser.clone();
        settle();
        Self {
            browser,
            window,
            profile,
            vault,
            key,
            dir,
            _guard: guard,
        }
    }

    /// Closes the window and opens a new one on the same profile, as a
    /// restart does. Both fixtures share the process-owned directory.
    pub(super) fn reopen(&self) -> Fixture {
        self.window.window.close();
        settle();
        let entry = bitter_core::profiles::ProfileEntry {
            id: self.profile.id().to_owned(),
            name: "Default".to_owned(),
            protection: None,
            color: 0,
        };
        let unlocked =
            crate::profile_session::unlock(&self.profile, &entry, self.key.clone()).unwrap();
        let reopened = BitterWindow::new(
            &crate::test_support::app(),
            &unlocked.data,
            unlocked.history,
            unlocked.bookmarks,
            unlocked.config,
            None,
        );
        reopened.present();
        settle();
        let dir = &self.dir;
        Fixture {
            browser: reopened.browser.clone(),
            window: reopened,
            profile: Profile::open_at(
                &dir.join("config2"),
                &dir.join("data2"),
                &dir.join("cache2"),
            )
            .unwrap(),
            vault: self.vault.clone(),
            key: self.key.clone(),
            dir: dir.clone(),
            _guard: crate::test_support::gtk_relock(),
        }
    }

    /// The session as it is saved in the profile, as text.
    pub(super) fn saved_session(&self) -> Option<String> {
        self.vault
            .read("session.json")
            .unwrap()
            .map(|bytes| String::from_utf8(bytes).unwrap())
    }

    pub(super) fn uris(&self, workspace: WorkspaceId) -> Vec<String> {
        self.browser.workspaces.borrow()[workspace.index()]
            .tabs
            .iter()
            .map(|tab| tab.uri())
            .collect()
    }

    pub(super) fn selected(&self, workspace: WorkspaceId) -> usize {
        self.browser.workspaces.borrow()[workspace.index()].selected
    }

    pub(super) fn active(&self) -> Rc<Tab> {
        self.browser.active().expect("an active tab")
    }

    pub(super) fn toasts(&self) -> Vec<String> {
        std::mem::take(&mut self.browser.toasts.borrow_mut())
    }

    pub(super) fn entry(&self) -> gtk4::Entry {
        self.browser
            .toolbar
            .omnibar()
            .widget()
            .clone()
            .downcast()
            .unwrap()
    }

    pub(super) fn type_address(&self, text: &str) {
        let entry = self.entry();
        entry.set_text(text);
        entry.emit_activate();
    }

    /// The address bar star: absent, hollow or filled.
    pub(super) fn star(&self) -> Option<bool> {
        self.browser.toolbar.omnibar().bookmark_state()
    }

    pub(super) fn history_is_empty(&self) -> bool {
        self.browser.history.recent(10).unwrap().is_empty()
    }

    pub(super) fn close_dialog(&self) {
        let dialog = self.window.window.visible_dialog().expect("an open dialog");
        dialog.force_close();
        assert!(wait_until(WAIT, || self
            .window
            .window
            .visible_dialog()
            .is_none()));
    }

    /// Opens the loopback page in the active tab and waits for its failure.
    pub(super) fn open_failing_page(&self) -> Rc<Tab> {
        self.browser.navigate_active(WEB.as_str());
        let tab = self.active();
        assert!(
            wait_until(WAIT, || tab.view().is_some_and(|view| view.failed.get())),
            "the loopback page did not fail: loading {}, progress {}, address {:?}",
            tab.view().is_some_and(|view| view.web.is_loading()),
            tab.view()
                .map_or(0.0, |view| view.web.estimated_load_progress()),
            tab.view().and_then(|view| view.web.uri()),
        );
        tab
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Tabs of other workspaces are not in the window's widgets.
        for tab in self.browser.loaded_tabs() {
            if let Some(view) = tab.view() {
                view.web.terminate_web_process();
            }
        }
        crate::test_support::end_web_processes();
        self.window.window.close();
        self.window.window.destroy();
        settle();
    }
}

#[gtk4::test]
fn pending_sandbox_mounts_survive_fixture_teardown() {
    let fixture = Fixture::new();
    let media = fixture.dir.join("data/bitter-ui/mediakeys/v1");
    std::fs::create_dir_all(&media).unwrap();
    drop(fixture);
    assert!(media.is_dir(), "WebKit may still be mounting {media:?}");
}

/// The title and address fields of the Edit Bookmark dialog.
fn bookmark_fields(dialog: &adw::AlertDialog) -> (adw::EntryRow, adw::EntryRow) {
    fn named(widget: &gtk4::Widget, name: &str) -> Option<adw::EntryRow> {
        if widget.widget_name() == name {
            return widget.clone().downcast().ok();
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            if let Some(found) = named(&current, name) {
                return Some(found);
            }
            child = current.next_sibling();
        }
        None
    }
    let fields = dialog.extra_child().expect("the dialog's fields");
    (
        named(&fields, "bookmark-title").expect("a title field"),
        named(&fields, "bookmark-address").expect("an address field"),
    )
}

/// Answers an alert the way its buttons do.
pub(super) fn respond(dialog: &adw::AlertDialog, response: &str) {
    dialog.emit_by_name_with_details::<()>(
        "response",
        glib::Quark::from_str(response),
        &[&response],
    );
}

/// Runs a window action the way menus and other applications do.
fn activate(window: &adw::ApplicationWindow, action: &str, parameter: glib::Variant) -> bool {
    gtk4::prelude::WidgetExt::activate_action(window, action, Some(&parameter)).is_ok()
}

fn saved(uris: &[&str], selected: usize) -> SavedWorkspace {
    SavedWorkspace {
        selected,
        tabs: uris.iter().map(|uri| SavedTab::new(uri, uri)).collect(),
        folders: Vec::new(),
        split: None,
    }
}

#[gtk4::test]
fn a_fresh_profile_starts_with_one_new_tab_per_shown_workspace() {
    let f = Fixture::new();
    assert_eq!(f.uris(WorkspaceId::Main), [HOME_URI]);
    assert!(f.uris(WorkspaceId::Second).is_empty());
    assert_eq!(f.active().title(), "New Tab");
    assert_eq!(f.browser.toolbar.omnibar().text(), "");
    assert_eq!(f.star(), None, "internal pages have no star");
    assert!(f.active().view().is_some());

    f.browser.command("workspace_second");
    assert_eq!(f.browser.workspace.get(), WorkspaceId::Second);
    assert_eq!(f.uris(WorkspaceId::Second), [HOME_URI]);
    f.browser.command("workspace_main");
    assert_eq!(f.browser.workspace.get(), WorkspaceId::Main);
    assert_eq!(f.uris(WorkspaceId::Main), [HOME_URI]);
    // An unknown command changes nothing.
    f.browser.command("no_such_command");
    assert_eq!(f.uris(WorkspaceId::Main), [HOME_URI]);
    assert!(f.toasts().is_empty());
}

#[gtk4::test]
fn tabs_cycle_reorder_select_by_position_close_and_reopen() {
    let f = Fixture::new();
    let main = WorkspaceId::Main;
    assert!(f.browser.new_tab(main, HISTORY, false));
    assert!(f.browser.new_tab(main, BOOKMARKS, false));
    assert_eq!(f.uris(main), [HOME_URI, HISTORY, BOOKMARKS]);
    // Background tabs load nothing until they are selected.
    assert!(f.browser.workspaces.borrow()[0].tabs[1].view().is_none());

    f.browser.command("next_tab");
    assert_eq!(f.active().uri(), HISTORY);
    assert_eq!(f.active().title(), "History");
    f.browser.command("previous_tab");
    f.browser.command("previous_tab");
    assert_eq!(f.active().uri(), BOOKMARKS);
    f.browser.command("next_tab");
    assert_eq!(f.active().uri(), HOME_URI);

    f.browser.select_position(9);
    assert_eq!(f.selected(main), 2);
    f.browser.select_position(2);
    assert_eq!(f.selected(main), 1);
    f.browser.select_position(7);
    assert_eq!(f.selected(main), 1);
    assert!(activate(
        &f.window.window,
        "win.select_tab",
        1i32.to_variant()
    ));
    assert_eq!(f.selected(main), 0);

    f.browser.command("move_left");
    assert_eq!(f.uris(main), [HOME_URI, HISTORY, BOOKMARKS]);
    f.browser.command("move_right");
    assert_eq!(f.uris(main), [HISTORY, HOME_URI, BOOKMARKS]);
    assert_eq!(f.selected(main), 1);
    f.browser.command("move_left");
    assert_eq!(f.uris(main), [HOME_URI, HISTORY, BOOKMARKS]);

    // A closed New Tab page is not worth reopening.
    f.browser.command("close_tab");
    assert_eq!(f.uris(main), [HISTORY, BOOKMARKS]);
    f.browser.command("reopen_tab");
    assert_eq!(f.uris(main), [HISTORY, BOOKMARKS]);

    f.browser.command("close_tab");
    assert_eq!(f.uris(main), [BOOKMARKS]);
    f.browser.command("close_tab");
    assert_eq!(f.uris(main), [HOME_URI], "the last tab is replaced");
    f.browser.command("reopen_tab");
    assert_eq!(f.uris(main), [BOOKMARKS, HOME_URI]);
    assert_eq!(f.active().uri(), BOOKMARKS);
    f.browser.command("reopen_tab");
    assert_eq!(f.uris(main), [HISTORY, BOOKMARKS, HOME_URI]);
    assert_eq!(f.active().uri(), HISTORY);
    f.browser.command("reopen_tab");
    assert_eq!(f.uris(main).len(), 3);
}

#[gtk4::test]
fn tab_cycling_and_reordering_do_nothing_in_a_workspace_without_tabs() {
    let f = Fixture::new();
    let (main, second) = (WorkspaceId::Main, WorkspaceId::Second);
    // Moving the only tab away leaves Main without tabs; it gets a new
    // one only when it is shown again. Until then the browser can be on
    // it, as it is while its last tab closes.
    f.browser.command("move_to_other_workspace");
    assert!(f.uris(main).is_empty());
    assert_eq!(f.uris(second), [HOME_URI]);
    f.browser.workspace.set(main);
    // Each of these took a remainder or a clamp over zero tabs and
    // panicked before the guards of version 0.4.0.
    for command in ["next_tab", "previous_tab", "move_left", "move_right"] {
        f.browser.command(command);
    }
    f.browser.select_position(1);
    f.browser.select_position(9);
    assert!(f.uris(main).is_empty());
    assert_eq!(f.uris(second), [HOME_URI]);
    f.browser.command("workspace_main");
    assert_eq!(f.uris(main), [HOME_URI]);
}

#[gtk4::test]
fn closed_tabs_are_remembered_up_to_a_limit_and_workspaces_are_capped() {
    let f = Fixture::new();
    let second = WorkspaceId::Second;
    for _ in 0..MAX_TABS {
        assert!(f.browser.new_tab(second, HISTORY, false));
    }
    assert!(!f.browser.new_tab(second, HISTORY, false));
    assert_eq!(
        f.toasts(),
        ["This workspace has reached its 100-tab limit."]
    );
    let last = f.browser.workspaces.borrow()[second.index()].tabs[MAX_TABS - 1]
        .id
        .clone();
    f.browser.duplicate(&last);
    assert_eq!(
        f.toasts(),
        ["This workspace has reached its 100-tab limit."]
    );
    // The other workspace cannot send a tab into a full one.
    f.browser.command("move_to_other_workspace");
    assert_eq!(
        f.toasts(),
        ["The other workspace has reached its 100-tab limit."]
    );
    assert_eq!(f.uris(WorkspaceId::Main), [HOME_URI]);

    let ids: Vec<String> = f.browser.workspaces.borrow()[second.index()]
        .tabs
        .iter()
        .take(MAX_CLOSED_TABS + 5)
        .map(|tab| tab.id.clone())
        .collect();
    for id in &ids {
        f.browser.close(id);
    }
    assert_eq!(f.browser.closed.borrow().len(), MAX_CLOSED_TABS);
    f.browser.close("unknown-tab");
    assert_eq!(f.uris(second).len(), MAX_TABS - MAX_CLOSED_TABS - 5);

    // A reopened tab needs room in its own workspace.
    for _ in 0..MAX_CLOSED_TABS + 5 {
        f.browser.new_tab(second, BOOKMARKS, false);
    }
    f.browser.command("reopen_tab");
    assert_eq!(
        f.toasts(),
        ["Close a tab in that workspace before reopening this one."]
    );
    assert_eq!(f.browser.closed.borrow().len(), MAX_CLOSED_TABS);
}

#[gtk4::test]
fn all_five_workspaces_switch_and_accept_a_moved_tab() {
    let f = Fixture::new();
    f.browser.new_tab(WorkspaceId::Main, HISTORY, true);
    let id = f.active().id.clone();
    for (slot, name) in ["main", "second", "third", "fourth", "fifth"]
        .into_iter()
        .enumerate()
    {
        f.browser.command(&format!("workspace_{name}"));
        assert_eq!(f.browser.workspace.get().index(), slot);
        f.browser
            .tab_command(&format!("tab_move_{}", slot + 1), &id);
        assert_eq!(f.active().id, id);
        assert_eq!(f.active().uri(), HISTORY);
    }
}

#[gtk4::test]
fn tabs_duplicate_move_between_workspaces_and_close_the_others() {
    let f = Fixture::new();
    let (main, second) = (WorkspaceId::Main, WorkspaceId::Second);
    f.browser.new_tab(main, HISTORY, true);
    f.browser.command("duplicate_tab");
    assert_eq!(f.uris(main), [HOME_URI, HISTORY, HISTORY]);
    assert_eq!(f.selected(main), 2);
    assert_eq!(f.active().title(), "History");

    let moved = f.active().id.clone();
    f.browser.command("move_to_other_workspace");
    assert_eq!(f.uris(main), [HOME_URI, HISTORY]);
    assert_eq!(f.uris(second), [HISTORY]);
    assert_eq!(f.browser.workspace.get(), second);
    assert_eq!(f.active().id, moved, "the browser follows the moved tab");
    assert_eq!(f.toasts(), ["Tab moved to Workspace 2"]);

    f.browser.command("move_to_other_workspace");
    assert_eq!(f.uris(main), [HOME_URI, HISTORY, HISTORY]);
    assert!(f.uris(second).is_empty());
    assert_eq!(f.browser.workspace.get(), main);
    assert_eq!(f.active().id, moved);
    assert_eq!(f.toasts(), ["Tab moved to Workspace 1"]);

    f.browser.command("close_other_tabs");
    assert_eq!(f.uris(main), [HISTORY]);
    assert_eq!(f.active().id, moved);
    assert_eq!(f.toasts(), ["Closed 2 other tabs"]);
    f.browser.command("close_other_tabs");
    assert!(f.toasts().is_empty(), "nothing else to close");

    // Closing the others from a background tab's menu keeps that tab.
    f.browser.new_tab(main, BOOKMARKS, false);
    let kept = f.browser.workspaces.borrow()[0].tabs[1].id.clone();
    f.browser.tab_command("tab_close_others", &kept);
    assert_eq!(f.uris(main), [BOOKMARKS]);
    assert_eq!(f.toasts(), ["Closed 1 other tab"]);
    f.browser.tab_command("tab_close_others", "unknown-tab");
    f.browser.close_others("unknown-tab");
    f.browser.duplicate("unknown-tab");
    f.browser.move_to_other_workspace("unknown-tab");
    assert_eq!(f.uris(main), [BOOKMARKS]);

    // Moving the only tab leaves a workspace that refills when shown.
    f.browser.command("move_to_other_workspace");
    assert!(f.uris(main).is_empty());
    assert_eq!(f.uris(second), [BOOKMARKS]);
    f.browser.command("workspace_main");
    assert_eq!(f.uris(main), [HOME_URI]);
}

#[gtk4::test]
fn tab_menu_actions_reach_tabs_by_id() {
    let f = Fixture::new();
    let main = WorkspaceId::Main;
    let window = &f.window.window;
    let run = |verb: &str, id: &str| {
        assert!(
            activate(window, &format!("win.{verb}"), id.to_variant()),
            "{verb}"
        );
    };
    f.browser.new_tab(main, HISTORY, false);
    let home = f.active().id.clone();
    let history = f.browser.workspaces.borrow()[0].tabs[1].id.clone();

    run("tab_copy_address", &home);
    assert_eq!(f.toasts(), ["This page has no address to copy."]);
    run("tab_copy_address", &history);
    assert_eq!(f.toasts(), ["Address copied"]);
    f.browser.command("copy_url");
    assert_eq!(f.toasts(), ["This page has no address to copy."]);

    run("tab_toggle_mute", &history);
    assert_eq!(f.toasts(), ["Open this tab before muting it."]);
    let view = f.active().view().unwrap().web.clone();
    assert!(!view.is_muted());
    run("tab_toggle_mute", &home);
    assert!(view.is_muted());
    f.browser.command("toggle_mute");
    assert!(!view.is_muted());

    run("tab_reload", &home);
    run("tab_reload", &history);
    run("tab_duplicate", &history);
    assert_eq!(f.uris(main), [HOME_URI, HISTORY, HISTORY]);
    assert_eq!(f.selected(main), 2);
    run("tab_move_workspace", &history);
    assert_eq!(f.uris(WorkspaceId::Second), [HISTORY]);
    run("tab_close", &history);
    assert_eq!(f.uris(WorkspaceId::Second), [HOME_URI]);
    run("tab_close", "unknown-tab");
    f.browser.tab_command("tab_unknown_verb", &home);
    assert_eq!(f.uris(main), [HOME_URI, HISTORY]);
}

#[gtk4::test]
fn the_address_bar_opens_internal_pages_and_rejects_other_schemes() {
    let f = Fixture::new();
    f.type_address("bitter://history");
    assert_eq!(f.active().uri(), HISTORY);
    assert_eq!(f.active().title(), "History");
    assert_eq!(f.browser.toolbar.omnibar().text(), HISTORY);

    f.type_address("ftp://files.example.test/");
    assert_eq!(f.toasts(), ["This address scheme is unavailable."]);
    f.type_address("https://");
    assert_eq!(f.toasts(), ["Enter a complete web address."]);
    f.type_address("   ");
    assert_eq!(f.active().uri(), HISTORY);

    // A draft marks the bar as edited until it is committed or discarded.
    f.entry().set_text("127.0.0.1:9/dr");
    assert!(f.browser.toolbar.omnibar().editing());
    f.entry().set_text("");
    f.browser.display_address(&f.active());
    assert!(!f.browser.toolbar.omnibar().editing());
    assert_eq!(f.browser.toolbar.omnibar().text(), HISTORY);

    f.browser.command("bookmarks");
    assert_eq!(f.active().uri(), BOOKMARKS);
    assert_eq!(f.active().title(), "Bookmarks");
    f.browser.command("home");
    assert_eq!(f.active().uri(), HOME_URI);
    assert_eq!(f.browser.toolbar.omnibar().text(), "");
    f.browser.command("history");
    assert_eq!(f.active().uri(), HISTORY);
    f.browser.command("refresh");
    f.browser.command("hard_reload");
    assert_eq!(f.active().uri(), HISTORY);

    f.browser.command("focus_omnibar");
    f.browser.command("new_tab");
    assert_eq!(f.uris(WorkspaceId::Main), [HISTORY, HOME_URI]);
    assert_eq!(f.selected(WorkspaceId::Main), 1);
}

#[gtk4::test]
fn dialogs_open_one_at_a_time() {
    let f = Fixture::new();
    let window = &f.window.window;
    assert!(window.visible_dialog().is_none());
    f.browser.command("shortcuts");
    assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
    assert_eq!(
        window.visible_dialog().unwrap().title(),
        "Keyboard Shortcuts"
    );
    // A second dialog waits until the first one is closed.
    f.browser.command("about");
    f.browser.command("preferences");
    assert_eq!(
        window.visible_dialog().unwrap().title(),
        "Keyboard Shortcuts"
    );
    f.close_dialog();

    f.browser.command("about");
    assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
    assert!(window.visible_dialog().unwrap().is::<adw::AboutDialog>());
    f.close_dialog();

    f.type_address("bitter://settings");
    assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
    assert!(
        window
            .visible_dialog()
            .unwrap()
            .is::<adw::PreferencesDialog>()
    );
    assert_eq!(f.active().uri(), HOME_URI, "settings is not a page");
    f.close_dialog();

    f.browser.command("site_permissions");
    assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
    f.close_dialog();
    f.browser.command("clear_data");
    assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
    f.close_dialog();
    f.browser.command("palette");
    assert!(f.browser.palette_is_open());
}

#[gtk4::test]
fn a_page_that_cannot_load_shows_a_problem_and_can_be_bookmarked() {
    let f = Fixture::new();
    let tab = f.open_failing_page();
    let view = tab.view().unwrap();
    assert_eq!(tab.uri(), WEB.as_str());
    assert_eq!(tab.title(), WEB.as_str());
    assert_eq!(*view.requested.borrow(), WEB.as_str());
    assert!(!view.certificate_failed.get());
    assert_eq!(f.browser.toolbar.omnibar().text(), WEB.as_str());
    assert!(f.history_is_empty(), "a failed load is not a visit");

    // Reload retries the failed address.
    f.browser.command("reload");
    assert!(wait_until(WAIT, || view.failed.get()));
    assert_eq!(tab.uri(), WEB.as_str());

    assert_eq!(f.star(), Some(false));
    // The star in the address bar runs the same action as Ctrl+D.
    f.entry()
        .emit_by_name::<()>("icon-press", &[&gtk4::EntryIconPosition::Secondary]);
    assert_eq!(f.toasts(), ["Bookmark saved"]);
    assert!(f.browser.bookmarks.is_bookmarked(WEB.as_str()).unwrap());
    assert_eq!(f.star(), Some(true));

    // The star follows the selected tab.
    f.browser.new_tab(WorkspaceId::Main, HOME_URI, true);
    assert_eq!(f.star(), None);
    f.browser.command("bookmark_page");
    assert_eq!(f.toasts(), ["Open a web page to bookmark it."]);
    f.browser.command("edit_bookmark");
    assert_eq!(f.toasts(), ["Bookmark this page before editing it."]);
    f.browser.command("previous_tab");
    assert_eq!(f.star(), Some(true));

    f.browser.command("edit_bookmark");
    let window = &f.window.window;
    assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
    let dialog = window
        .visible_dialog()
        .unwrap()
        .downcast::<adw::AlertDialog>()
        .unwrap();
    assert_eq!(dialog.heading().as_deref(), Some("Edit Bookmark"));
    let (title, address) = bookmark_fields(&dialog);
    assert_eq!(title.text(), WEB.as_str());
    assert_eq!(address.text(), WEB.as_str());
    title.set_text("   ");
    assert!(!dialog.is_response_enabled("save"));
    title.set_text("  Loopback  ");
    assert!(dialog.is_response_enabled("save"));
    respond(&dialog, "save");
    assert_eq!(f.toasts(), ["Bookmark updated"]);
    assert_eq!(
        f.browser.bookmarks.title(WEB.as_str()).unwrap().as_deref(),
        Some("Loopback")
    );
    f.close_dialog();

    f.browser.command("bookmark_page");
    assert_eq!(f.toasts(), ["Bookmark removed"]);
    assert!(!f.browser.bookmarks.is_bookmarked(WEB.as_str()).unwrap());
    assert_eq!(f.star(), Some(false));
}

#[gtk4::test]
fn an_error_page_does_not_show_a_secure_connection() {
    let f = Fixture::new();
    // An HTTPS address whose port refuses the connection: no certificate
    // was ever checked, so nothing about the connection is secure.
    let address = WEB.replacen("http://", "https://", 1);
    f.browser.navigate_active(&address);
    let tab = f.active();
    assert!(
        wait_until(WAIT, || tab.view().is_some_and(|view| view.failed.get())),
        "the loopback page did not fail"
    );
    assert!(!tab.view().unwrap().certificate_failed.get());
    assert_eq!(tab.uri(), address);
    assert_eq!(f.browser.toolbar.omnibar().text(), address);
    let entry = f.entry();
    assert_eq!(
        entry.primary_icon_name().as_deref(),
        Some("system-search-symbolic"),
        "an error page shows no connection state"
    );
    assert!(!entry.has_css_class("secure"));
    assert!(!entry.has_css_class("insecure"));
    // Selecting the tab again draws the address bar again, the same way.
    f.browser.new_tab(WorkspaceId::Main, HOME_URI, true);
    f.browser.command("previous_tab");
    assert_eq!(
        entry.primary_icon_name().as_deref(),
        Some("system-search-symbolic")
    );
    assert!(!entry.has_css_class("secure"));
}

#[gtk4::test]
fn only_a_list_page_can_delete_its_own_entries() {
    let f = Fixture::new();
    let page = "https://example.test/a?b=c d";
    let encoded: String = url::form_urlencoded::byte_serialize(page.as_bytes()).collect();
    let history = format!("bitter://history/delete?url={encoded}");
    let bookmarks = format!("bitter://bookmarks/delete?url={encoded}");
    f.browser.history.add_visit(page, Some("Example")).unwrap();
    f.browser
        .bookmarks
        .add_bookmark(page, Some("Example"))
        .unwrap();

    for source in ["https://evil.test/", HOME_URI, BOOKMARKS] {
        assert_eq!(f.browser.handle_internal_action(source, &history), None);
    }
    for source in ["https://evil.test/", HOME_URI, HISTORY] {
        assert_eq!(f.browser.handle_internal_action(source, &bookmarks), None);
    }
    assert_eq!(
        f.browser
            .handle_internal_action(HISTORY, "https://example.test/"),
        None
    );
    assert!(!f.history_is_empty());
    assert!(f.browser.bookmarks.is_bookmarked(page).unwrap());

    assert_eq!(
        f.browser.handle_internal_action(HISTORY, &history),
        Some(true)
    );
    assert_eq!(
        f.browser.handle_internal_action(HISTORY, &history),
        Some(false)
    );
    assert!(f.history_is_empty());
    assert!(f.browser.bookmarks.is_bookmarked(page).unwrap());

    assert_eq!(
        f.browser.handle_internal_action(BOOKMARKS, &bookmarks),
        Some(true)
    );
    assert_eq!(
        f.browser.handle_internal_action(BOOKMARKS, &bookmarks),
        Some(false)
    );
    assert!(!f.browser.bookmarks.is_bookmarked(page).unwrap());
    assert!(f.toasts().is_empty());

    // Only internal pages are reloaded after an action.
    f.browser.command("history");
    let tab = f.active();
    f.browser.reload_internal_page(&tab, &tab.view().unwrap());
    assert_eq!(tab.uri(), HISTORY);
}

#[gtk4::test]
fn zoom_steps_are_remembered_for_the_site_and_reset_to_the_default() {
    let f = Fixture::new();
    // Internal pages zoom without being remembered.
    f.browser.command("zoom_in");
    let home = f.active();
    assert!((home.view().unwrap().web.zoom_level() - 1.1).abs() < 1e-6);
    f.browser.command("zoom_reset");
    assert!((home.view().unwrap().web.zoom_level() - 1.0).abs() < 1e-6);

    let tab = f.open_failing_page();
    let web = tab.view().unwrap().web.clone();
    f.browser.command("zoom_in");
    f.browser.command("zoom_in");
    assert!((web.zoom_level() - 1.25).abs() < 1e-6);
    assert_eq!(f.browser.zoom_levels.borrow().get("127.0.0.1"), Some(1.25));
    assert!((f.browser.saved_zoom(WEB.as_str()) - 1.25).abs() < 1e-6);
    assert!((f.browser.saved_zoom("https://other.example.test/") - 1.0).abs() < 1e-6);
    f.browser.command("zoom_out");
    assert_eq!(f.browser.zoom_levels.borrow().get("127.0.0.1"), Some(1.1));
    f.browser.command("zoom_reset");
    assert!((web.zoom_level() - 1.0).abs() < 1e-6);
    assert_eq!(f.browser.zoom_levels.borrow().get("127.0.0.1"), None);

    // A new default zoom applies to loaded pages without their own level.
    let mut preferences = preferences::current(&f.browser.preferences);
    preferences.default_zoom = 150;
    f.browser
        .preferences
        .borrow_mut()
        .as_mut()
        .unwrap()
        .save(preferences)
        .unwrap();
    f.browser.apply_preferences(preferences);
    assert!((web.zoom_level() - 1.5).abs() < 1e-6);
    assert!((f.browser.default_zoom() - 1.5).abs() < 1e-6);
}

#[gtk4::test]
fn a_new_view_has_the_saved_zoom_before_its_page_loads() {
    let f = Fixture::new();
    f.browser
        .zoom_levels
        .borrow_mut()
        .set("127.0.0.1", 1.25)
        .unwrap();
    // No main loop runs between opening the tab and the check: the zoom
    // is not waiting for the load to commit. The page never commits, as
    // nothing listens on its port.
    assert!(f.browser.new_tab(WorkspaceId::Main, WEB.as_str(), true));
    let web = f.active().view().unwrap().web.clone();
    assert!(web.is_loading());
    assert!(
        (web.zoom_level() - 1.25).abs() < 1e-6,
        "{}",
        web.zoom_level()
    );

    // A tab restored from an unloaded state takes it before loading too.
    let tab = f.active();
    assert!(wait_until(WAIT, || tab
        .view()
        .is_some_and(|view| view.failed.get())));
    assert!(f.browser.new_tab(WorkspaceId::Main, HISTORY, true));
    assert!(f.browser.unload(&tab));
    f.browser
        .zoom_levels
        .borrow_mut()
        .set("127.0.0.1", 1.5)
        .unwrap();
    f.browser.command("previous_tab");
    let web = tab.view().unwrap().web.clone();
    assert!(
        (web.zoom_level() - 1.5).abs() < 1e-6,
        "{}",
        web.zoom_level()
    );
}

#[gtk4::test]
fn full_screen_hides_the_chrome_and_the_sidebar_can_be_toggled() {
    let f = Fixture::new();
    let chrome = f.browser.chrome.clone();
    assert!(chrome.toolbar_shown());
    f.browser.command("find");
    assert!(f.browser.find.is_open());

    f.browser.command("fullscreen");
    assert!(f.browser.fullscreen.get());
    assert!(!chrome.toolbar_shown());
    assert!(!chrome.sidebar_shown());
    assert!(!f.browser.find.is_open(), "full screen closes the find bar");
    assert_eq!(f.toasts(), ["Press F11 or Esc to exit full screen"]);
    f.browser.set_fullscreen(true);
    assert!(f.toasts().is_empty());

    f.browser.command("fullscreen");
    assert!(!f.browser.fullscreen.get());
    assert!(chrome.toolbar_shown());
    assert!(chrome.sidebar_shown());

    // A page that asks for full screen gets no hint about leaving it.
    f.browser.page_fullscreen.set(true);
    f.browser.set_fullscreen(true);
    assert!(f.toasts().is_empty());
    f.browser.page_fullscreen.set(false);
    f.browser.set_fullscreen(false);

    assert!(chrome.sidebar_shown());
    f.browser.command("toggle_sidebar");
    assert!(!chrome.sidebar_shown());
    f.browser.command("toggle_sidebar");
    assert!(chrome.sidebar_shown());
}

#[gtk4::test]
fn layout_preferences_shape_the_window_and_zen_mode_is_saved() {
    use bitter_core::config::{Density, ToolbarButtons};
    let f = Fixture::new();
    let chrome = f.browser.chrome.clone();
    let root = chrome.widget().clone();
    assert!(!root.has_css_class("density-compact"));
    let mut preferences = preferences::current(&f.browser.preferences);
    preferences.density = Density::UltraCompact;
    preferences.toolbar = ToolbarButtons {
        navigation: false,
        reload: true,
        sidebar: false,
    };
    f.browser
        .preferences
        .borrow_mut()
        .as_mut()
        .unwrap()
        .save(preferences)
        .unwrap();
    f.browser.apply_preferences(preferences);
    assert!(root.has_css_class("density-ultra-compact"));
    assert!(!f.browser.toolbar.omnibar().widget().is_focus());
    assert_eq!(chrome.layout().density, Density::UltraCompact);
    assert!(f.browser.sidebar.widget().is_ancestor(&root));

    // Zen Mode hides both bars and saves the choice.
    f.browser.command("zen_mode");
    let saved = preferences::current(&f.browser.preferences);
    assert!(saved.auto_hide_sidebar && saved.auto_hide_toolbar);
    assert!(!chrome.sidebar_shown() && !chrome.toolbar_shown());
    assert_eq!(
        f.toasts(),
        ["Zen Mode is on. Point at the left or top edge to show the sidebar or toolbar."]
    );
    // The address bar brings the toolbar back while it has the focus.
    f.browser.command("focus_omnibar");
    settle();
    assert!(chrome.toolbar_shown());
    assert!(
        f.browser.toolbar.omnibar().widget().has_focus()
            || f.browser.toolbar.omnibar().widget().focus_child().is_some()
    );
    // F9 slides the floating sidebar in without changing the saved state.
    f.browser.command("toggle_sidebar");
    assert!(chrome.sidebar_shown());
    f.browser.command("toggle_sidebar");
    assert!(!chrome.sidebar_shown());

    // Half of Zen Mode on turns all of it on; then off docks both.
    let mut half = saved;
    half.auto_hide_toolbar = false;
    f.browser
        .preferences
        .borrow_mut()
        .as_mut()
        .unwrap()
        .save(half)
        .unwrap();
    f.browser.apply_preferences(half);
    f.browser.command("zen_mode");
    assert!(preferences::current(&f.browser.preferences).auto_hide_toolbar);
    f.browser.command("zen_mode");
    let off = preferences::current(&f.browser.preferences);
    assert!(!off.auto_hide_sidebar && !off.auto_hide_toolbar);
    assert_eq!(off.density, Density::UltraCompact);
    assert!(chrome.sidebar_shown() && chrome.toolbar_shown());
    assert_eq!(
        f.toasts().last().map(String::as_str),
        Some("Zen Mode is off")
    );
}

#[gtk4::test]
fn find_in_page_opens_steps_and_closes_when_the_tab_changes() {
    let f = Fixture::new();
    assert!(!f.browser.find.is_open());
    f.browser.command("find_next");
    assert!(f.browser.find.is_open(), "stepping opens the bar first");
    f.browser.command("find_next");
    f.browser.command("find_previous");
    assert!(f.browser.find.is_open());
    f.browser.new_tab(WorkspaceId::Main, HISTORY, true);
    assert!(!f.browser.find.is_open());
    f.browser.command("find");
    assert!(f.browser.find.is_open());
    f.browser.command("workspace_second");
    assert!(!f.browser.find.is_open());
}

#[gtk4::test]
fn links_from_other_applications_open_in_new_tabs() {
    let f = Fixture::new();
    let window = &f.window.window;
    let open = |uri: &str| {
        assert!(activate(window, "win.open_uri", uri.to_variant()));
    };
    open("  http://127.0.0.1:9/shared  ");
    assert_eq!(
        f.uris(WorkspaceId::Main),
        [HOME_URI, "http://127.0.0.1:9/shared"]
    );
    assert_eq!(f.selected(WorkspaceId::Main), 1);
    for rejected in ["javascript:alert(1)", "bitter://history", "not an address"] {
        open(rejected);
        assert_eq!(f.toasts(), ["This address scheme is unavailable."]);
    }
    assert_eq!(f.uris(WorkspaceId::Main).len(), 2);
}

#[gtk4::test]
fn the_session_is_restored_lazily_and_saved_when_the_window_closes() {
    let f = Fixture::prepared(|profile| {
        session::save(
            &profile.data_dir().join("session.json"),
            Session {
                workspace: WorkspaceId::Second,
                workspaces: [
                    saved(&[HISTORY, BOOKMARKS], 1),
                    saved(&[HOME_URI, HISTORY], 1),
                    Default::default(),
                    Default::default(),
                    Default::default(),
                ],
                pins: Vec::new(),
            },
        )
        .unwrap();
    });
    assert_eq!(f.browser.workspace.get(), WorkspaceId::Second);
    assert_eq!(f.active().uri(), HISTORY);
    assert_eq!(f.uris(WorkspaceId::Main), [HISTORY, BOOKMARKS]);
    assert_eq!(f.selected(WorkspaceId::Main), 1);
    let loaded = |workspace: WorkspaceId| -> Vec<bool> {
        f.browser.workspaces.borrow()[workspace.index()]
            .tabs
            .iter()
            .map(|tab| tab.view().is_some())
            .collect()
    };
    assert_eq!(loaded(WorkspaceId::Main), [false, false]);
    assert_eq!(loaded(WorkspaceId::Second), [false, true]);

    f.browser.new_tab(WorkspaceId::Second, BOOKMARKS, true);
    f.browser.command("workspace_main");
    assert_eq!(loaded(WorkspaceId::Main), [false, true]);
    f.window.window.close();
    let stored = session::load_from(&f.vault.store("session.json")).unwrap();
    assert_eq!(stored.workspace, WorkspaceId::Main);
    // The tab that was never shown keeps the title it was saved with.
    assert_eq!(
        stored.workspaces[0],
        SavedWorkspace {
            selected: 1,
            tabs: vec![
                SavedTab::new(HISTORY, HISTORY),
                SavedTab::new(BOOKMARKS, "Bookmarks"),
            ],
            folders: Vec::new(),
            split: None,
        }
    );
    assert_eq!(
        stored.workspaces[1],
        SavedWorkspace {
            selected: 2,
            tabs: vec![
                SavedTab::new(HOME_URI, "New Tab"),
                SavedTab::new(HISTORY, "History"),
                SavedTab::new(BOOKMARKS, "Bookmarks"),
            ],
            folders: Vec::new(),
            split: None,
        }
    );
}

/// Earlier versions saved a History or Bookmarks tab that had not loaded
/// with its address as its title. Shown again, restored or reopened, such
/// a tab is named "History" or "Bookmarks" at once, before its page has
/// loaded and given a title (a760615).
#[gtk4::test]
fn restored_and_reopened_internal_tabs_show_their_names_before_they_load() {
    let f = Fixture::prepared(|profile| {
        session::save(
            &profile.data_dir().join("session.json"),
            Session {
                workspace: WorkspaceId::Main,
                workspaces: [
                    saved(&[HOME_URI, HISTORY, BOOKMARKS], 0),
                    saved(&[HOME_URI], 0),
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
    let tab = |index: usize| f.browser.workspaces.borrow()[main.index()].tabs[index].clone();
    // The sidebar localizes internal titles even before a view exists.
    assert_eq!(tab(1).title(), "History");
    assert_eq!(tab(2).title(), "Bookmarks");
    assert_eq!(tab(1).saved().title, HISTORY);
    assert_eq!(tab(2).saved().title, BOOKMARKS);
    assert!(tab(1).view().is_none() && tab(2).view().is_none());
    // The page has not loaded, so its title cannot have come from it.
    let unloaded = |tab: &Tab| {
        tab.view()
            .is_some_and(|view| view.web.title().is_none_or(|title| title.is_empty()))
    };

    // A restored tab, shown.
    f.browser.select(main, 1);
    let history = f.active();
    assert_eq!(history.uri(), HISTORY);
    assert!(unloaded(&history));
    assert_eq!(history.title(), "History");

    // A tab closed before it was ever shown, then reopened.
    f.browser.tab_command("tab_close", &f.tab_id(main, 2));
    assert_eq!(f.uris(main), [HOME_URI, HISTORY]);
    f.browser.command("reopen_tab");
    let bookmarks = f.active();
    assert_eq!(bookmarks.uri(), BOOKMARKS);
    assert!(unloaded(&bookmarks));
    assert_eq!(bookmarks.title(), "Bookmarks");

    // Let both pages finish before the profile goes: a web process still
    // starting when it is removed aborts the test binary.
    for tab in [history, bookmarks] {
        assert!(wait_until(WAIT, || tab
            .view()
            .is_some_and(|view| !view.web.is_loading()
                && view.web.title().is_some_and(|title| !title.is_empty()))));
    }
}

#[gtk4::test]
fn a_damaged_session_file_is_kept_and_the_browser_starts_fresh() {
    let f = Fixture::prepared(|profile| {
        std::fs::write(profile.data_dir().join("session.json"), b"{ not json").unwrap();
    });
    assert_eq!(f.uris(WorkspaceId::Main), [HOME_URI]);
    assert!(f.browser.writer.borrow().is_none());
    f.browser.new_tab(WorkspaceId::Main, HISTORY, true);
    // Close only after the page loaded: a web process still starting
    // when the profile is removed cannot mount its folders, and the test
    // binary aborts (found on 2026-12-10).
    let tab = f.active();
    assert!(wait_until(WAIT, || tab.title() == "History"
        && tab.view().is_some_and(|view| !view.web.is_loading())));
    f.window.window.close();
    // The damaged session was moved into the profile as it was, and kept.
    assert_eq!(f.saved_session().as_deref(), Some("{ not json"));
}

#[gtk4::test]
fn restoring_can_be_turned_off_and_broken_settings_fall_back_to_defaults() {
    let f = Fixture::prepared(|profile| {
        session::save(
            &profile.data_dir().join("session.json"),
            Session {
                workspace: WorkspaceId::Main,
                workspaces: [
                    saved(&[HISTORY, BOOKMARKS], 0),
                    saved(&[], 0),
                    Default::default(),
                    Default::default(),
                    Default::default(),
                ],
                pins: Vec::new(),
            },
        )
        .unwrap();
        let mut store = ConfigStore::open(profile.config_path()).unwrap();
        store
            .save(Preferences {
                restore_session: false,
                ..Preferences::default()
            })
            .unwrap();
    });
    assert_eq!(f.uris(WorkspaceId::Main), [HOME_URI]);
    assert!(f.browser.writer.borrow().is_some());
    drop(f);

    let f = Fixture::prepared(|profile| {
        std::fs::create_dir_all(profile.config_path().parent().unwrap()).unwrap();
        std::fs::write(profile.config_path(), b"= broken [\n").unwrap();
    });
    assert!(f.browser.preferences.borrow().is_err());
    assert_eq!(
        preferences::current(&f.browser.preferences),
        Preferences::default()
    );
    assert_eq!(f.uris(WorkspaceId::Main), [HOME_URI]);
}

#[gtk4::test]
fn preference_hooks_change_permissions_blocking_and_the_engine() {
    let f = Fixture::new();
    let hooks = f.browser.hooks();
    let origin = "https://meet.example.test";
    hooks.set_permission(origin, Permission::Camera, Some(true));
    hooks.set_permission(origin, Permission::Notifications, Some(false));
    assert_eq!(hooks.site_permissions().len(), 2);
    assert_eq!(
        f.browser
            .sites
            .borrow()
            .decision(origin, Permission::Camera),
        Some(true)
    );
    hooks.set_permission(origin, Permission::Camera, None);
    assert_eq!(hooks.site_permissions().len(), 1);
    hooks.reset_permissions();
    assert!(hooks.site_permissions().is_empty());

    hooks.set_unblocked("news.example.test", true);
    assert_eq!(hooks.unblocked_sites(), ["news.example.test"]);
    hooks.set_unblocked("news.example.test", false);
    assert!(hooks.unblocked_sites().is_empty());
    assert!(!hooks.blocking_status().is_empty());
    hooks.update_filter_lists();

    assert!(!f.browser.web_settings.enables_developer_extras());
    f.browser.command("devtools");
    assert!(f.active().view().unwrap().panels.borrow().is_some());
    assert!(f.browser.blocker.is_enabled());
    hooks.applied(Preferences {
        developer_tools: false,
        block_ads: false,
        spell_check: false,
        block_third_party_cookies: false,
        prevent_tracking: false,
        ..Preferences::default()
    });
    assert!(!f.browser.web_settings.enables_developer_extras());
    assert!(f.active().view().unwrap().panels.borrow().is_none());
    assert!(!f.browser.blocker.is_enabled());
    assert!(!f.browser.network.is_itp_enabled());
    assert_eq!(hooks.blocking_status(), "Off");
    hooks.applied(Preferences::default());
    assert!(f.browser.blocker.is_enabled());
    assert!(f.browser.network.is_itp_enabled());
    assert!(f.toasts().is_empty());
}

#[gtk4::test]
fn clearing_data_removes_history_and_closed_tabs() {
    let f = Fixture::new();
    for page in ["https://a.example.test/", "https://b.example.test/x"] {
        f.browser.history.add_visit(page, Some("Page")).unwrap();
    }
    f.browser.new_tab(WorkspaceId::Main, HISTORY, true);
    f.browser.command("close_tab");
    assert_eq!(f.browser.closed.borrow().len(), 1);
    assert_eq!(f.browser.frequent_sites().len(), 2);

    let hooks = f.browser.hooks();
    let outcome = Rc::new(RefCell::new(None));
    for (since, site_data) in [(Some(0), true), (None, false)] {
        let seen = outcome.clone();
        hooks.clear_data(
            crate::preferences::ClearRequest {
                since,
                history: true,
                site_data,
                cache: true,
                downloads: true,
            },
            Box::new(move |result| *seen.borrow_mut() = Some(result)),
        );
        assert!(wait_until(WAIT, || outcome.borrow().is_some()));
        assert_eq!(outcome.borrow_mut().take(), Some(Ok(())));
    }
    assert!(f.history_is_empty());
    assert!(f.browser.closed.borrow().is_empty());
    assert!(f.browser.frequent_sites().is_empty());

    // Nothing selected: the callback still runs.
    let seen = outcome.clone();
    hooks.clear_data(
        crate::preferences::ClearRequest {
            since: None,
            history: false,
            site_data: false,
            cache: false,
            downloads: false,
        },
        Box::new(move |result| *seen.borrow_mut() = Some(result)),
    );
    assert_eq!(outcome.borrow_mut().take(), Some(Ok(())));
}

#[gtk4::test]
fn frequent_sites_list_one_recent_page_per_host() {
    let f = Fixture::new();
    for index in 0..12 {
        let page = format!("https://site{index}.example.test/");
        f.browser.history.add_visit(&page, Some("Site")).unwrap();
        let other = format!("https://site{index}.example.test/other");
        f.browser.history.add_visit(&other, Some("Other")).unwrap();
    }
    let sites = f.browser.frequent_sites();
    assert_eq!(sites.len(), 8);
    let hosts: HashSet<String> = sites
        .iter()
        .map(|(url, _)| url::Url::parse(url).unwrap().host_str().unwrap().to_owned())
        .collect();
    assert_eq!(hosts.len(), 8);
}

#[gtk4::test]
fn storage_failures_are_reported_once_until_they_recover() {
    let f = Fixture::new();
    f.browser.report_history_write(Err::<(), _>("disk full"));
    f.browser.report_history_write(Err::<(), _>("disk full"));
    assert_eq!(
        f.toasts(),
        ["History could not be saved. Check disk space and profile permissions."]
    );
    f.browser.report_history_write(Ok::<(), &str>(()));
    f.browser.report_history_write(Err::<(), _>("disk full"));
    assert_eq!(f.toasts().len(), 1);

    // Addresses with credentials, internal pages and files are not visits.
    for uri in ["https://user:pass@example.test/", HISTORY, "file:///tmp/a"] {
        f.browser.record_history(uri, Some("Title"));
    }
    assert!(f.history_is_empty());
    f.browser
        .record_history("https://example.test/", Some("Title"));
    assert!(!f.history_is_empty());
}

#[gtk4::test]
fn https_only_mode_warns_when_a_site_has_no_secure_version() {
    let f = Fixture::new();
    let tab = f.active();
    let view = tab.view().unwrap();
    let insecure = "http://plain.example.com/login";
    let secure = "https://plain.example.com/login";

    // Without an upgrade in progress a failure is an ordinary one.
    assert!(!f.browser.secure_upgrade_failed(&tab, &view, secure));
    view.upgrades.replace(vec![insecure.to_owned()]);
    assert!(
        !f.browser
            .secure_upgrade_failed(&tab, &view, "https://other.example.com/")
    );
    assert!(f.browser.secure_upgrade_failed(&tab, &view, secure));
    assert!(view.failed.get());
    assert_eq!(tab.uri(), insecure);
    assert_eq!(*view.requested.borrow(), insecure);
    assert!(view.upgrades.borrow().is_empty());
    assert_eq!(f.browser.toolbar.omnibar().text(), insecure);
    assert!(f.browser.insecure_allowed.borrow().is_empty());

    // With the mode off, and for local addresses, loads are left alone.
    assert_eq!(f.browser.https_upgrade(insecure), None);
    f.browser.note_upgrade(&view, insecure);
    assert!(view.upgrades.borrow().is_empty());
    let mut preferences = preferences::current(&f.browser.preferences);
    preferences.https_only = true;
    f.browser
        .preferences
        .borrow_mut()
        .as_mut()
        .unwrap()
        .save(preferences)
        .unwrap();
    assert_eq!(f.browser.https_upgrade(insecure).as_deref(), Some(secure));
    f.browser.note_upgrade(&view, insecure);
    f.browser.note_upgrade(&view, insecure);
    f.browser.note_upgrade(&view, WEB.as_str());
    f.browser.note_upgrade(&view, secure);
    assert_eq!(*view.upgrades.borrow(), [insecure]);
    assert_eq!(f.browser.https_upgrade(WEB.as_str()), None);
    assert_eq!(f.browser.https_upgrade(secure), None);
    f.browser
        .insecure_allowed
        .borrow_mut()
        .insert("plain.example.com".into());
    assert_eq!(f.browser.https_upgrade(insecure), None);
}

#[gtk4::test]
fn the_site_panel_opens_for_web_pages_only() {
    let f = Fixture::new();
    let entry = f.entry();
    let popovers = || {
        let mut count = 0;
        let mut child = entry.first_child();
        while let Some(widget) = child {
            if widget.is::<gtk4::Popover>() && widget.is_visible() {
                count += 1;
            }
            child = widget.next_sibling();
        }
        count
    };
    entry.emit_by_name::<()>("icon-press", &[&gtk4::EntryIconPosition::Primary]);
    assert_eq!(popovers(), 0, "internal pages have no site panel");

    let origin = "http://127.0.0.1:9";
    f.browser
        .set_site_permission(origin, Permission::Microphone, Some(true));
    f.open_failing_page();
    entry.emit_by_name::<()>("icon-press", &[&gtk4::EntryIconPosition::Primary]);
    assert_eq!(popovers(), 1);
    let mut child = entry.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if let Some(popover) = widget.downcast_ref::<gtk4::Popover>() {
            popover.popdown();
        }
    }
    settle();
    assert_eq!(popovers(), 0);
}

#[gtk4::test]
fn permission_questions_show_a_bar_and_answers_are_remembered_for_the_site() {
    let f = Fixture::new();
    let tab = f.active();
    let view = tab.view().unwrap();
    let origin = "http://127.0.0.1:9";
    let address = "http://127.0.0.1:9/ask";
    let titled = |title: &str| view.web.title().as_deref() == Some(title);
    let locate = "<title>asking</title><script>navigator.geolocation.getCurrentPosition(\
                  () => { document.title = 'located' }, () => { document.title = 'refused' })</script>";

    view.web.load_html(locate, Some(address));
    assert!(
        wait_until(WAIT, || view.permissions.revealer.reveals_child()),
        "no question was shown"
    );
    assert_eq!(tab.uri(), address);
    assert_eq!(
        f.browser
            .sites
            .borrow()
            .decision(origin, Permission::Location),
        None
    );
    view.permissions.answer(false);
    assert!(!view.permissions.revealer.reveals_child());
    assert_eq!(
        f.browser
            .sites
            .borrow()
            .decision(origin, Permission::Location),
        Some(false)
    );
    assert!(wait_until(WAIT, || titled("refused")));

    // The remembered answer is given without asking again.
    view.web.load_html(
        &locate.replace("'refused'", "'refused again'"),
        Some(address),
    );
    assert!(wait_until(WAIT, || titled("refused again")));
    assert!(!view.permissions.revealer.reveals_child());

    // A question still open when the page goes away is withdrawn.
    f.browser.reset_site_permissions();
    view.web.load_html(locate, Some(address));
    assert!(wait_until(WAIT, || view
        .permissions
        .revealer
        .reveals_child()));
    f.browser.navigate_active(HISTORY);
    assert!(wait_until(WAIT, || !view
        .permissions
        .revealer
        .reveals_child()));
    assert_eq!(
        f.browser
            .sites
            .borrow()
            .decision(origin, Permission::Location),
        None
    );
    assert!(f.toasts().is_empty());
}

#[gtk4::test]
fn a_full_disk_keeps_saved_data_and_reports_each_failed_write() {
    let f = Fixture::new();
    let kept = "https://example.test/kept";
    f.browser.history.add_visit(kept, Some("Kept")).unwrap();
    f.browser
        .bookmarks
        .add_bookmark(kept, Some("Kept"))
        .unwrap();
    // Addresses longer than a database page need new pages.
    let site = crate::test_support::Server::start(|_| {
        crate::test_support::page("Long", &[], "<p>long</p>")
    });
    let full = |full: bool| {
        f.browser.history.simulate_full_disk(full).unwrap();
        f.browser.bookmarks.simulate_full_disk(full).unwrap();
        f.vault.simulate_full_disk(full).unwrap();
    };
    let saw = |message: &str| {
        wait_until(WAIT, || {
            f.browser
                .toasts
                .borrow()
                .iter()
                .any(|toast| toast == message)
        })
    };
    let page = format!("{}/long?{}", site.base, "q".repeat(12_000));
    full(true);

    // The visit of a loaded page cannot be recorded.
    let tab = f.load(&page, "Long");
    assert!(saw(
        "History could not be saved. Check disk space and profile permissions."
    ));
    // Nor can the page be bookmarked; the star stays hollow.
    f.browser.toggle_bookmark();
    assert!(saw(
        "Could not change bookmark. Check disk space and profile permissions."
    ));
    assert_eq!(f.star(), Some(false));
    // Nor can the session with new tabs be saved.
    let address = |n: usize| format!("http://127.0.0.1:9/{n}?{}", "q".repeat(3_000));
    for n in 0..4 {
        f.browser.new_tab(WorkspaceId::Main, &address(n), false);
    }
    assert!(saw(
        "Session changes could not be saved. Check disk space and profile permissions."
    ));
    f.toasts();
    // The browser keeps working, and what was saved before is intact.
    assert_eq!(tab.uri(), page);
    assert!(f.history_urls().contains(&kept.to_owned()));
    assert!(f.browser.bookmarks.is_bookmarked(kept).unwrap());
    assert!(!f.browser.bookmarks.is_bookmarked(&page).unwrap());
    assert!(!f.saved_session().unwrap_or_default().contains(&address(0)));

    // With space again, the databases are intact and writes succeed.
    full(false);
    f.browser.toggle_bookmark();
    assert_eq!(f.toasts(), ["Bookmark saved"]);
    assert!(f.browser.bookmarks.is_bookmarked(&page).unwrap());
    f.browser.record_history(&page, Some("Long"));
    assert!(f.history_urls().contains(&page));
    f.browser.new_tab(WorkspaceId::Main, &address(4), false);
    assert!(
        wait_until(WAIT, || f
            .saved_session()
            .is_some_and(|saved| saved.contains(&address(4)))),
        "the session was not saved again"
    );
    assert!(f.toasts().is_empty());
}

impl Fixture {
    /// Loads `uri` in the active tab and waits until the page finished.
    pub(super) fn load(&self, uri: &str, title: &str) -> Rc<Tab> {
        let failed = |tab: &Tab| tab.view().is_some_and(|view| view.failed.get());
        // A loopback connection can fail once on a busy CI runner (found
        // on 2026-11-29): the load is then tried again, twice at most.
        for attempt in 0..3 {
            if let Some(view) = self.active().view() {
                // The flag is cleared only when the next load starts, so a
                // retry would otherwise see the last failure at once.
                view.failed.set(false);
            }
            self.browser.navigate_active(uri);
            let tab = self.active();
            let loaded =
                || tab.title() == title && tab.view().is_some_and(|view| !view.web.is_loading());
            // A load can also stall on a loaded machine without failing
            // (found on 2026-12-11): it is stopped and tried again too.
            let settled = wait_until(WAIT, || loaded() || failed(&tab));
            if loaded() {
                return tab;
            }
            if !settled && let Some(view) = tab.view() {
                view.web.stop_loading();
            }
            eprintln!(
                "{uri} did not load as {title:?} (attempt {}): {:?}",
                attempt + 1,
                tab.title()
            );
        }
        panic!("{uri} failed to load three times");
    }

    pub(super) fn history_urls(&self) -> Vec<String> {
        self.browser
            .history
            .recent(100)
            .unwrap()
            .into_iter()
            .map(|(url, _)| url)
            .collect()
    }
}

/// A site that sets a cookie on every page and names the page in its title.
fn cookie_site() -> crate::test_support::Server {
    crate::test_support::Server::start(|head| {
        let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
        crate::test_support::page(
            &format!("Site {path}"),
            &["Set-Cookie: visit=1; Path=/"],
            "<p>hello</p>",
        )
    })
}

#[gtk4::test]
fn private_tabs_keep_no_history_cookies_zoom_or_session_entry() {
    use crate::test_support::header;
    let f = Fixture::new();
    let site = cookie_site();
    let main = WorkspaceId::Main;
    let page = |path: &str| format!("{}{path}", site.base);
    let cookie_of = |path: &str| -> Vec<Option<String>> {
        site.requests_for(path)
            .iter()
            .map(|head| header(head, "Cookie").map(str::to_owned))
            .collect()
    };

    // An ordinary tab: the visit is recorded and the cookie is kept.
    f.load(&page("/open"), "Site /open");
    f.load(&page("/open-again"), "Site /open-again");
    assert_eq!(f.history_urls().len(), 2);
    assert_eq!(cookie_of("/open-again"), [Some("visit=1".to_owned())]);
    assert!(!f.browser.toolbar.omnibar().is_private());
    assert!(f.browser.private_network.borrow().is_none());

    f.browser.command("new_private_tab");
    let private = f.active();
    assert!(private.private);
    assert_eq!(private.title(), "Private Tab");
    assert_eq!(private.uri(), HOME_URI);
    assert!(f.browser.toolbar.omnibar().is_private());
    assert!(f.browser.private_network.borrow().is_some());

    // The private tab has its own cookie jar, empty at first.
    f.load(&page("/secret"), "Site /secret");
    assert_eq!(cookie_of("/secret"), [None]);
    f.load(&page("/secret-again"), "Site /secret-again");
    assert_eq!(cookie_of("/secret-again"), [Some("visit=1".to_owned())]);
    assert_eq!(f.history_urls().len(), 2, "{:?}", f.history_urls());
    assert!(f.history_urls().iter().all(|url| !url.contains("secret")));

    // Zoom works but is not remembered for the site.
    f.browser.command("zoom_in");
    assert!((private.view().unwrap().web.zoom_level() - 1.1).abs() < 1e-6);
    assert_eq!(f.browser.zoom_levels.borrow().get("127.0.0.1"), None);

    // Copies and links opened from a private tab stay private.
    f.browser.command("duplicate_tab");
    assert!(f.active().private);
    assert_ne!(f.active().id, private.id);
    assert_eq!(f.browser.private_tab_ids().len(), 2);
    f.browser.command("previous_tab");
    f.browser.command("previous_tab");
    assert!(!f.active().private);
    assert!(!f.browser.toolbar.omnibar().is_private());

    // The session written to disk never names a private tab.
    f.browser.save_snapshot();
    assert!(wait_until(WAIT, || {
        f.saved_session()
            .is_some_and(|text| text.contains("/open-again"))
    }));
    let saved = f.saved_session().unwrap();
    assert!(!saved.contains("secret"), "{saved}");

    // Closing the private tabs ends their session; they cannot be reopened.
    f.browser.command("close_private_tabs");
    assert_eq!(f.toasts(), ["Closed 2 private tabs"]);
    assert!(f.browser.private_network.borrow().is_none());
    assert!(f.browser.closed.borrow().is_empty());
    assert_eq!(f.uris(main), [page("/open-again")]);
    f.browser.command("reopen_tab");
    assert_eq!(f.uris(main).len(), 1);
    f.browser.command("close_private_tabs");
    assert_eq!(f.toasts(), ["No private tabs are open."]);

    // A later private tab starts without the earlier private cookie.
    f.browser.command("new_private_tab");
    f.load(&page("/later"), "Site /later");
    assert_eq!(cookie_of("/later"), [None]);
    f.browser.command("close_tab");
    assert!(f.browser.private_network.borrow().is_none());

    // The ordinary cookie jar was never touched by the private tabs.
    f.load(&page("/open-third"), "Site /open-third");
    assert_eq!(cookie_of("/open-third"), [Some("visit=1".to_owned())]);
    drop(private);
}

#[gtk4::test]
fn private_tabs_do_not_remember_permission_answers() {
    let f = Fixture::new();
    f.browser.command("new_private_tab");
    let tab = f.active();
    let view = tab.view().unwrap();
    let origin = "http://127.0.0.1:9";
    let locate = "<title>asking</title><script>navigator.geolocation.getCurrentPosition(\
                  () => { document.title = 'located' }, () => { document.title = 'refused' })</script>";
    view.web.load_html(locate, Some("http://127.0.0.1:9/ask"));
    assert!(wait_until(WAIT, || view
        .permissions
        .revealer
        .reveals_child()));
    view.permissions.answer(false);
    assert!(wait_until(WAIT, || view.web.title().as_deref() == Some("refused")));
    assert_eq!(
        f.browser
            .sites
            .borrow()
            .decision(origin, Permission::Location),
        None
    );
    assert!(f.browser.sites.borrow().permissions().is_empty());
    assert!(f.history_is_empty());
}

/// Lets the page run for a moment, then reports its title.
fn title_after_settling(view: &TabView) -> Option<String> {
    let until = std::time::Instant::now() + Duration::from_millis(400);
    wait_until(Duration::from_secs(2), || std::time::Instant::now() > until);
    view.web.title().map(|title| title.to_string())
}

#[gtk4::test]
fn a_hostile_page_cannot_reach_browser_pages_files_or_other_applications() {
    let f = Fixture::new();
    let kept = "https://example.test/keep";
    f.browser.history.add_visit(kept, Some("Keep")).unwrap();
    f.browser
        .bookmarks
        .add_bookmark(kept, Some("Keep"))
        .unwrap();
    let encoded: String = url::form_urlencoded::byte_serialize(kept.as_bytes()).collect();
    let address = "http://127.0.0.1:9/hostile";
    let html = format!(
        r#"<title>hostile</title>
<iframe src="bitter://history/delete?url={encoded}"></iframe>
<iframe src="file:///etc/passwd"></iframe>
<a id="link" href="bitter://bookmarks/delete?url={encoded}">x</a>
<script>
const targets = [
  "bitter://history/delete?url={encoded}",
  "bitter://bookmarks/delete?url={encoded}",
  "bitter://settings",
  "file:///etc/passwd",
  "mailto:someone@example.test",
  "about:config",
  "vbscript:x",
];
let index = 0;
function next() {{
  if (index < targets.length) {{
    try {{ location.href = targets[index++]; }} catch (error) {{}}
    setTimeout(next, 60);
  }} else {{
    document.getElementById("link").click();
    setTimeout(() => {{ document.title = "survived"; }}, 120);
  }}
}}
next();
</script>"#
    );
    let tab = f.active();
    let view = tab.view().unwrap();
    view.web.load_html(&html, Some(address));
    assert!(
        wait_until(WAIT, || view.web.title().as_deref() == Some("survived")),
        "the page was navigated away: {:?} at {:?}",
        view.web.title(),
        view.web.uri()
    );
    assert_eq!(view.web.uri().as_deref(), Some(address));
    assert_eq!(tab.uri(), address);
    assert!(f.history_urls().contains(&kept.to_owned()));
    assert!(f.browser.bookmarks.is_bookmarked(kept).unwrap());
    assert!(
        f.window.window.visible_dialog().is_none(),
        "no question without a click"
    );
    // Scripts get no notices: only a refused click is answered.
    assert!(f.toasts().is_empty());
}

#[gtk4::test]
fn server_redirects_cannot_reach_files_browser_pages_or_other_applications() {
    let f = Fixture::new();
    let kept = "https://example.test/keep";
    f.browser.history.add_visit(kept, Some("Keep")).unwrap();
    f.browser
        .bookmarks
        .add_bookmark(kept, Some("Keep"))
        .unwrap();
    let encoded: String = url::form_urlencoded::byte_serialize(kept.as_bytes()).collect();
    // Each chain passes through the site before it points away from the web.
    let targets = [
        ("file", "file:///etc/passwd".to_owned()),
        ("history", format!("bitter://history/delete?url={encoded}")),
        (
            "bookmarks",
            format!("bitter://bookmarks/delete?url={encoded}"),
        ),
        ("settings", "bitter://settings".to_owned()),
        ("mailto", "mailto:someone@example.test".to_owned()),
        ("about", "about:config".to_owned()),
        ("script", "vbscript:x".to_owned()),
        (
            "javascript",
            "javascript:document.title='hijacked'".to_owned(),
        ),
        ("data", "data:text/html,<title>hijacked</title>".to_owned()),
    ];
    let routes: std::collections::HashMap<String, String> = targets
        .iter()
        .map(|(name, target)| (format!("/{name}/2"), target.clone()))
        .collect();
    let site = crate::test_support::Server::start(move |head| {
        let path = head.split(' ').nth(1).unwrap_or("/");
        let location = match path.strip_suffix("/1") {
            // The first hop stays on the site, with another status code.
            Some(name) => format!("{name}/2"),
            None => match routes.get(path) {
                Some(target) => target.clone(),
                None => {
                    return crate::test_support::page("Start", &[], "<p>start</p>");
                }
            },
        };
        let status = if path.ends_with("/1") {
            "301 Moved Permanently"
        } else {
            "302 Found"
        };
        format!(
            "HTTP/1.1 {status}\r\nLocation: {location}\r\nContent-Length: 0\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n\r\n"
        )
        .into_bytes()
    });
    let start = format!("{}/start", site.base);
    let tab = f.load(&start, "Start");
    let view = tab.view().unwrap();
    for (name, target) in &targets {
        let first = format!("/{name}/1");
        let second = format!("/{name}/2");
        f.browser.navigate_active(&format!("{}{first}", site.base));
        assert!(
            wait_until(WAIT, || !site.requests_for(&second).is_empty()),
            "the chain for {name} was not followed"
        );
        // The problem page names the site, never the refused address, and
        // trying again asks the site again. The engine refuses some hops
        // itself and reports the site's page as failed, the browser refuses
        // the others; on CI runners a redirect to `file:` made the web
        // process end instead (found on 2026-12-10), at the first address.
        let address = format!("{}{second}", site.base);
        let on_site = |uri: &str| uri == address || uri == format!("{}{first}", site.base);
        let blocked = || view.problem_title().is_some() && on_site(&tab.uri());
        assert!(
            wait_until(WAIT, blocked),
            "{name}: the tab shows {:?} ({:?})",
            tab.uri(),
            view.problem_title()
        );
        assert!(on_site(&view.requested.borrow()), "{name}");
        let shown = f.browser.toolbar.omnibar().text();
        assert!(on_site(&shown), "{name}: the address bar shows {shown:?}");
        assert_ne!(view.web.title().as_deref(), Some("hijacked"), "{name}");
        assert!(
            f.window.window.visible_dialog().is_none(),
            "{name} asked to open another application"
        );
        let asked = || site.requests_for(&first).len() + site.requests_for(&second).len();
        let before = asked();
        f.browser.command("reload");
        assert!(
            wait_until(WAIT, || asked() > before),
            "{name}: trying again did not ask the site"
        );
        assert!(
            wait_until(WAIT, blocked),
            "{name}: the retry was not blocked"
        );
        let saved = f.saved_session().unwrap_or_default();
        assert!(
            !saved.contains(target.as_str()) && !saved.contains("file:"),
            "{name}: the session remembers the refused address"
        );
    }
    assert!(f.history_urls().contains(&kept.to_owned()));
    assert!(f.browser.bookmarks.is_bookmarked(kept).unwrap());
    // Refused redirects are not the user's own clicks: no notices.
    assert!(f.toasts().is_empty());
}

#[gtk4::test]
fn another_application_is_opened_only_after_a_question() {
    let f = Fixture::new();
    let window = &f.window.window;
    f.browser.confirm_external(
        "https://shop.example.test/contact",
        "mailto:sales@example.test?subject=Hi",
    );
    assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
    let dialog = window
        .visible_dialog()
        .unwrap()
        .downcast::<adw::AlertDialog>()
        .unwrap();
    assert_eq!(
        dialog.heading().as_deref(),
        Some("Open in another application?")
    );
    let body = dialog.body();
    assert!(body.contains("shop.example.test"), "{body}");
    assert!(body.contains("“mailto”"), "{body}");
    assert!(
        body.contains("mailto:sales@example.test?subject=Hi"),
        "{body}"
    );
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    assert_eq!(dialog.close_response(), "cancel");
    // A second request while the question is open is dropped.
    f.browser
        .confirm_external("https://shop.example.test/", "tel:123");
    assert_eq!(window.visible_dialog().unwrap(), dialog);
    f.close_dialog();

    // A page without a host is named generically, and long links are cut.
    let long = format!("magnet:?xt={}", "a".repeat(600));
    f.browser.confirm_external("about:blank", &long);
    assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
    let dialog = window
        .visible_dialog()
        .unwrap()
        .downcast::<adw::AlertDialog>()
        .unwrap();
    let body = dialog.body();
    assert!(
        body.starts_with("This page wants to open a “magnet” link:"),
        "{body}"
    );
    assert!(body.ends_with('…'));
    assert!(body.chars().count() < 260);
    f.close_dialog();
}

#[gtk4::test]
fn hostile_titles_and_addresses_cannot_script_internal_pages() {
    let f = Fixture::new();
    let attacks = [
        "</title><script>document.title='pwned'</script>",
        "<img src=x onerror=\"document.title='pwned'\">",
        "\"><svg onload=\"document.title='pwned'\">",
        "<base href=\"https://evil.example.test/\"><meta http-equiv=refresh content=\"0;url=https://evil.example.test/\">",
    ];
    for (index, attack) in attacks.iter().enumerate() {
        let page =
            format!("https://site{index}.example.test/?q=<script>document.title='pwned'</script>");
        f.browser.history.add_visit(&page, Some(attack)).unwrap();
        f.browser
            .bookmarks
            .add_bookmark(&page, Some(attack))
            .unwrap();
    }
    for (command, title) in [
        ("history", "History"),
        ("bookmarks", "Bookmarks"),
        ("home", "New Tab"),
    ] {
        f.browser.command(command);
        let tab = f.active();
        let view = tab.view().unwrap();
        assert!(wait_until(WAIT, || !view.web.is_loading()
            && view.web.title().as_deref() == Some(title)));
        assert_eq!(
            title_after_settling(&view).as_deref(),
            Some(title),
            "{command}"
        );
        assert_eq!(tab.title(), title);
        assert!(tab.uri().starts_with("bitter://"), "{}", tab.uri());
    }
}

#[gtk4::test]
fn a_bookmark_address_can_be_edited_without_taking_another_bookmark() {
    let f = Fixture::new();
    let window = &f.window.window;
    let (first, second) = (
        "https://first.example.test/",
        "https://second.example.test/",
    );
    f.browser
        .bookmarks
        .add_bookmark(first, Some("First"))
        .unwrap();
    f.browser
        .bookmarks
        .add_bookmark(second, Some("Second"))
        .unwrap();
    f.browser.command("bookmarks");
    let open = || {
        f.browser.edit_bookmark(first);
        assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
        window
            .visible_dialog()
            .unwrap()
            .downcast::<adw::AlertDialog>()
            .unwrap()
    };

    // Only a web address without credentials can be saved.
    let dialog = open();
    let (title, address) = bookmark_fields(&dialog);
    assert_eq!(
        (title.text().as_str(), address.text().as_str()),
        ("First", first)
    );
    for rejected in [
        "",
        "first.example.test",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "bitter://history",
        "https://user:secret@first.example.test/",
    ] {
        address.set_text(rejected);
        assert!(!dialog.is_response_enabled("save"), "{rejected}");
        assert!(address.has_css_class("error"), "{rejected}");
    }

    // Another bookmark's address is refused and nothing changes.
    address.set_text(second);
    assert!(dialog.is_response_enabled("save"));
    assert!(!address.has_css_class("error"));
    respond(&dialog, "save");
    assert_eq!(f.toasts(), ["Another bookmark already has this address."]);
    assert_eq!(
        f.browser.bookmarks.title(first).unwrap().as_deref(),
        Some("First")
    );
    assert_eq!(
        f.browser.bookmarks.title(second).unwrap().as_deref(),
        Some("Second")
    );
    f.close_dialog();

    let dialog = open();
    let (title, address) = bookmark_fields(&dialog);
    title.set_text("Moved");
    address.set_text("  https://first.example.test/moved  ");
    respond(&dialog, "save");
    assert_eq!(f.toasts(), ["Bookmark updated"]);
    assert!(!f.browser.bookmarks.is_bookmarked(first).unwrap());
    assert_eq!(
        f.browser
            .bookmarks
            .title("https://first.example.test/moved")
            .unwrap()
            .as_deref(),
        Some("Moved")
    );
    f.close_dialog();

    // The old address is no longer a bookmark to edit.
    f.browser.edit_bookmark(first);
    assert_eq!(f.toasts(), ["Bookmark this page before editing it."]);
    assert!(window.visible_dialog().is_none());
    assert_eq!(f.active().uri(), BOOKMARKS);
}

/// The HTML of the page in `web`.
fn page_text(web: &webkit6::WebView) -> String {
    evaluated(web, "document.documentElement.outerHTML")
}

/// What `script` gives in the page, as text.
pub(super) fn evaluated(web: &webkit6::WebView, script: &str) -> String {
    let text: Rc<RefCell<Option<String>>> = Rc::default();
    let slot = text.clone();
    web.evaluate_javascript(
        script,
        None,
        None,
        gtk4::gio::Cancellable::NONE,
        move |result| {
            slot.replace(Some(
                result.map_or_else(|_| String::new(), |value| value.to_str().to_string()),
            ));
        },
    );
    assert!(wait_until(WAIT, || text.borrow().is_some()));
    text.take().unwrap()
}

#[gtk4::test]
fn bookmarks_and_history_are_exported_and_imported_through_files() {
    use crate::preferences::{BackupPreview, ExportKind};
    let f = Fixture::new();
    let hooks = f.browser.hooks();
    let dir = tempfile::tempdir().unwrap();
    f.browser
        .bookmarks
        .add_bookmark("https://a.example.test/", Some("A & <b>"))
        .unwrap();
    f.browser
        .bookmarks
        .add_bookmark("https://b.example.test/", None)
        .unwrap();
    f.browser
        .history
        .add_visit("https://a.example.test/read", Some("Read"))
        .unwrap();

    let html = dir.path().join("bookmarks.html");
    assert_eq!(
        hooks.export(ExportKind::Bookmarks, &html).unwrap(),
        "Exported 2 bookmarks"
    );
    let text = std::fs::read_to_string(&html).unwrap();
    assert!(text.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
    assert!(text.contains("A &amp; &lt;b&gt;"));
    let json = dir.path().join("backup.json");
    assert_eq!(
        hooks.export(ExportKind::Backup, &json).unwrap(),
        "Exported 2 bookmarks and 1 history entry"
    );
    assert!(
        hooks
            .export(ExportKind::Backup, &dir.path().join("missing/x.json"))
            .is_err()
    );

    // A second, empty profile takes both files.
    drop(f);
    let f = Fixture::new();
    let hooks = f.browser.hooks();
    f.browser.command("bookmarks");
    f.browser
        .bookmarks
        .add_bookmark("https://b.example.test/", Some("Mine"))
        .unwrap();
    assert_eq!(
        hooks.preview_backup(&html).unwrap(),
        BackupPreview {
            bookmarks: 2,
            history: 0,
            skipped: 0
        }
    );
    assert_eq!(
        hooks.import_backup(&html).unwrap(),
        "Imported 1 bookmark; 1 already here"
    );
    assert_eq!(
        f.browser
            .bookmarks
            .title("https://a.example.test/")
            .unwrap()
            .as_deref(),
        Some("A & <b>")
    );
    assert_eq!(
        f.browser
            .bookmarks
            .title("https://b.example.test/")
            .unwrap()
            .as_deref(),
        Some("Mine"),
        "an import never changes a bookmark that exists"
    );
    assert_eq!(
        hooks.preview_backup(&json).unwrap(),
        BackupPreview {
            bookmarks: 2,
            history: 1,
            skipped: 0
        }
    );
    assert_eq!(
        hooks.import_backup(&json).unwrap(),
        "Imported 0 bookmarks and 1 history entry; 2 already here"
    );
    assert_eq!(f.history_urls(), ["https://a.example.test/read"]);

    // Unreadable and hostile files are refused or cleaned.
    let junk = dir.path().join("junk.bin");
    std::fs::write(&junk, [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(
        hooks.preview_backup(&junk).unwrap_err(),
        "the file is not text in UTF-8"
    );
    assert_eq!(
        hooks.import_backup(&junk).unwrap_err(),
        "the file is not text in UTF-8"
    );
    assert!(
        hooks
            .preview_backup(&dir.path().join("missing.html"))
            .is_err()
    );
    let hostile = dir.path().join("hostile.html");
    std::fs::write(
        &hostile,
        r#"<DL><DT><A HREF="javascript:alert(1)">x</A>
<DT><A HREF="bitter://history/delete?url=x">y</A>
<DT><A HREF="https://ok.example.test/">&lt;script&gt;alert(1)&lt;/script&gt;</A></DL>"#,
    )
    .unwrap();
    assert_eq!(
        hooks.preview_backup(&hostile).unwrap(),
        BackupPreview {
            bookmarks: 1,
            history: 0,
            skipped: 2
        }
    );
    assert_eq!(
        hooks.import_backup(&hostile).unwrap(),
        "Imported 1 bookmark"
    );
    // WebKit can publish the title after the loading flag clears.
    let tab = f.active();
    let view = tab.view().unwrap();
    assert!(
        wait_until(WAIT, || {
            !view.web.is_loading() && view.web.title().as_deref() == Some("Bookmarks")
        }),
        "Bookmarks page did not settle: URI {:?}, title {:?}",
        view.web.uri(),
        view.web.title()
    );
    // The page was still loading when the lists changed: it is written once
    // more after that, with what the last import added.
    assert!(wait_until(WAIT, || !view.refresh_due.get() && !view.web.is_loading()));
    assert!(
        wait_until(WAIT, || page_text(&view.web)
            .contains("https://ok.example.test/")),
        "the page does not list what was imported"
    );
}

#[gtk4::test]
fn pages_that_fail_offline_reload_when_the_connection_returns() {
    let f = Fixture::new();
    f.browser.online.set(false);
    let tab = f.open_failing_page();
    let view = tab.view().unwrap();
    assert!(view.retry_online.get());
    assert_eq!(tab.uri(), WEB.as_str());

    // A second tab fails offline too, then goes to the background.
    let second = WEB.replace("/page", "/other");
    f.browser.new_tab(WorkspaceId::Main, &second, true);
    let other = f.active();
    assert!(wait_until(WAIT, || other
        .view()
        .is_some_and(|view| view.failed.get())));
    assert!(other.view().unwrap().retry_online.get());
    f.browser.command("previous_tab");
    assert!(f.toasts().is_empty());

    // Still offline: nothing is retried, also on a repeated notice.
    f.browser.network_changed(false);
    assert!(view.retry_online.get());

    // Back online: the page in view is reloaded at once.
    f.browser.network_changed(true);
    assert_eq!(f.toasts(), ["Back online. Reloading the page."]);
    assert!(!view.retry_online.get(), "the retry started a new load");
    assert!(wait_until(WAIT, || view.failed.get()));
    // Online, the same failure is an ordinary one and is not retried again.
    assert!(!view.retry_online.get());
    f.browser.network_changed(true);
    assert!(f.toasts().is_empty());

    // The background tab is retried when it is selected.
    let background = other.view().unwrap();
    assert!(background.retry_online.get());
    f.browser.command("next_tab");
    assert!(!background.retry_online.get());
    assert!(wait_until(WAIT, || background.failed.get()));
    assert!(f.toasts().is_empty());
}

#[gtk4::test]
fn a_crashed_page_shows_a_recovery_page_and_reloads() {
    let f = Fixture::new();
    f.browser.command("history");
    let tab = f.active();
    let view = tab.view().unwrap();
    assert!(wait_until(WAIT, || !view.web.is_loading()
        && view.web.title().as_deref() == Some("History")));

    // The address bar may show where the page was going, such as a
    // redirect target the engine refused (found on a CI runner).
    f.browser.toolbar.omnibar().set_text("file:///etc/passwd");
    view.web.terminate_web_process();
    assert!(
        wait_until(WAIT, || view.failed.get()),
        "the crash was not reported"
    );
    assert_eq!(*view.requested.borrow(), HISTORY);
    assert_eq!(tab.uri(), HISTORY);
    assert_eq!(f.browser.toolbar.omnibar().text(), HISTORY);
    assert!(!view.retry_online.get());

    // Reload brings the page back in the same tab.
    f.browser.command("reload");
    assert!(wait_until(WAIT, || !view.failed.get()
        && !view.web.is_loading()
        && view.web.title().as_deref() == Some("History")));
    assert_eq!(f.uris(WorkspaceId::Main), [HISTORY]);
}

#[gtk4::test]
fn a_profile_that_cannot_be_written_reports_each_failed_change() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let data = f.profile.database_dir().to_owned();
    let lock = |mode: u32| {
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    f.open_failing_page();
    lock(0o500);
    if std::fs::write(data.join("probe"), b"x").is_ok() {
        // Privileged users ignore directory permissions; nothing to test.
        let _ = std::fs::remove_file(data.join("probe"));
        lock(0o700);
        return;
    }

    let origin = "https://meet.example.test";
    f.browser
        .set_site_permission(origin, Permission::Camera, Some(true));
    assert_eq!(
        f.toasts(),
        ["Could not save the permission. Check disk space and profile permissions."]
    );
    f.browser.reset_site_permissions();
    assert_eq!(
        f.toasts(),
        ["Could not reset permissions. Check disk space and profile permissions."]
    );
    f.browser.set_unblocked("news.example.test", true);
    assert_eq!(
        f.toasts(),
        ["Could not save the change. Check disk space and profile permissions."]
    );
    // The page keeps working: zoom changes, only remembering it fails.
    f.browser.command("zoom_in");
    let web = f.active().view().unwrap().web.clone();
    assert!((web.zoom_level() - 1.1).abs() < 1e-6);

    lock(0o700);
    // After the directory is writable again, changes are saved.
    f.browser
        .set_site_permission(origin, Permission::Camera, Some(true));
    assert!(f.toasts().is_empty());
    assert_eq!(
        f.browser
            .sites
            .borrow()
            .decision(origin, Permission::Camera),
        Some(true)
    );
}

#[gtk4::test]
fn the_manual_proxy_carries_ordinary_and_private_tabs_and_can_be_bypassed() {
    use bitter_core::config::{ManualProxy, ProxyMode};
    let f = Fixture::new();
    let proxy = crate::test_support::Server::start(|_| {
        crate::test_support::page("Via proxy", &[], "<p>proxied</p>")
    });
    let site = crate::test_support::Server::start(|_| {
        crate::test_support::page("Direct", &[], "<p>direct</p>")
    });
    let use_proxy = |mode: ProxyMode, ignore: &str| {
        let preferences = Preferences {
            proxy: mode,
            ..Preferences::default()
        };
        let manual = ManualProxy::parse(&proxy.base, ignore).unwrap();
        f.browser
            .preferences
            .borrow_mut()
            .as_mut()
            .unwrap()
            .save_with_proxy(preferences, manual)
            .unwrap();
        f.browser.apply_preferences(preferences);
    };
    let first_lines = |server: &crate::test_support::Server| -> Vec<String> {
        server
            .requests()
            .iter()
            .filter_map(|head| head.lines().next().map(str::to_owned))
            .filter(|line| !line.contains("favicon"))
            .collect()
    };

    // A name that does not exist anywhere is answered by the proxy.
    use_proxy(ProxyMode::Manual, "");
    f.load("http://proxied.example.test/page", "Via proxy");
    assert_eq!(
        first_lines(&proxy),
        ["GET http://proxied.example.test/page HTTP/1.1"]
    );
    // Private tabs use the same proxy.
    f.browser.command("new_private_tab");
    f.load("http://private.example.test/secret", "Via proxy");
    assert_eq!(
        first_lines(&proxy).last().map(String::as_str),
        Some("GET http://private.example.test/secret HTTP/1.1")
    );
    f.browser.command("close_tab");
    let through_proxy = first_lines(&proxy).len();

    // A host on the exception list is reached without the proxy.
    use_proxy(ProxyMode::Manual, "127.0.0.1");
    f.load(&format!("{}/bypass", site.base), "Direct");
    assert_eq!(first_lines(&site), ["GET /bypass HTTP/1.1"]);
    assert_eq!(first_lines(&proxy).len(), through_proxy);

    // "No proxy" ignores the stored address.
    use_proxy(ProxyMode::Direct, "");
    f.load(&format!("{}/direct", site.base), "Direct");
    assert_eq!(
        first_lines(&site).last().map(String::as_str),
        Some("GET /direct HTTP/1.1")
    );
    assert_eq!(first_lines(&proxy).len(), through_proxy);
    assert!(site.port() > 0);
}

#[gtk4::test]
fn cookies_are_kept_on_disk_for_the_next_start() {
    use crate::test_support::{Server, page};
    let f = Fixture::new();
    let site = Server::start(|_| {
        page(
            "signed in",
            &["Set-Cookie: session_mark=kept; Max-Age=3600; Path=/"],
            "<p>in</p>",
        )
    });
    f.load(&format!("{}/", site.base), "signed in");
    // The engine keeps cookies in memory only unless it is given a file
    // (found on 2026-12-09: every sign-in ended with the browser).
    let file = std::path::Path::new(f.profile.web_data_dir()).join(super::COOKIES_FILE);
    assert!(
        wait_until(WAIT, || std::fs::read(&file).is_ok_and(|bytes| bytes
            .windows(12)
            .any(|part| part == b"session_mark"))),
        "{} does not hold the cookie",
        file.display()
    );
}

#[gtk4::test]
fn third_party_cookies_follow_the_preference_and_first_party_ones_are_kept() {
    use crate::test_support::{Server, header, page, response};
    let f = Fixture::new();
    // The embedded site answers images with a cookie named after the
    // request, and pages (`/check…`) without one.
    let tracker = Server::start(|head| {
        let path = head.split(' ').nth(1).unwrap_or("/");
        // The site icon the browser asks for by itself sets no cookie.
        if path.starts_with("/check") || path == "/favicon.ico" {
            return page("checked", &[], "<p>tracker</p>");
        }
        let mark = path.trim_start_matches('/').to_owned();
        response(
            "image/svg+xml",
            &[&format!("Set-Cookie: tp={mark}; Path=/")],
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>"#,
        )
    });
    // "localhost" and "127.0.0.1" are different sites for the cookie policy.
    let embedded = format!("http://localhost:{}", tracker.port());
    let page_site = {
        let embedded = embedded.clone();
        Server::start(move |head| {
            let path = head
                .split(' ')
                .nth(1)
                .unwrap_or("/")
                .trim_start_matches('/');
            page(
                "embedding",
                &["Set-Cookie: fp=1; Path=/"],
                &format!(
                    r#"<script>
const image = new Image();
image.onload = () => {{ document.title = "done {path}"; }};
image.src = "{embedded}/{path}";
</script>"#
                ),
            )
        })
    };
    let cookie = |server: &Server, path: &str| -> Option<String> {
        let requests = server.requests_for(path);
        assert_eq!(requests.len(), 1, "{path}: {requests:?}");
        header(&requests[0], "Cookie").map(str::to_owned)
    };
    let apply = |block: bool| {
        f.browser.apply_preferences(Preferences {
            block_third_party_cookies: block,
            prevent_tracking: block,
            ..Preferences::default()
        });
    };
    // What the embedded site has stored shows when it is visited directly.
    let stored = |check: &str| -> Option<String> {
        f.load(&format!("{embedded}/{check}"), "checked");
        cookie(&tracker, &format!("/{check}"))
    };

    // Blocking (the default): the embedded site's cookie is never stored.
    apply(true);
    f.load(&format!("{}/blocked", page_site.base), "done blocked");
    assert_eq!(cookie(&tracker, "/blocked"), None);
    assert_eq!(stored("check-blocked"), None);
    // The page's own cookie is kept in either mode.
    f.load(&format!("{}/again", page_site.base), "done again");
    assert_eq!(cookie(&page_site, "/again").as_deref(), Some("fp=1"));
    assert_eq!(stored("check-again"), None);

    // Allowed: the cookie the embedded site set is stored for it.
    apply(false);
    f.load(&format!("{}/allowed", page_site.base), "done allowed");
    assert_eq!(stored("check-allowed").as_deref(), Some("tp=allowed"));
    assert_eq!(cookie(&page_site, "/allowed").as_deref(), Some("fp=1"));

    // Blocking again: the embedded site cannot replace its cookie.
    apply(true);
    f.load(&format!("{}/reblocked", page_site.base), "done reblocked");
    assert_eq!(stored("check-reblocked").as_deref(), Some("tp=allowed"));
}

impl Fixture {
    /// The sidebar rows of a workspace as the user sees them: folder
    /// headers as `[name]`, tabs by their address, hidden rows left out.
    pub(super) fn sidebar(&self, workspace: WorkspaceId) -> Vec<String> {
        let all = self.browser.workspaces.borrow();
        let group = &all[workspace.index()];
        self.browser
            .sidebar
            .tab_list()
            .visible_rows(workspace)
            .into_iter()
            .map(|row| match row.strip_prefix("folder:") {
                Some(folder) => {
                    let name = group
                        .folders
                        .iter()
                        .find(|known| known.id == folder)
                        .map_or("?", |known| known.name.as_str());
                    format!("[{name}]")
                }
                None => group
                    .tabs
                    .iter()
                    .find(|tab| tab.id == row)
                    .map_or_else(|| "?".to_owned(), |tab| tab.uri()),
            })
            .collect()
    }

    pub(super) fn tab_id(&self, workspace: WorkspaceId, index: usize) -> String {
        self.browser.workspaces.borrow()[workspace.index()].tabs[index]
            .id
            .clone()
    }

    /// Types a name into the open naming dialog and saves it.
    pub(super) fn answer_name(&self, name: &str) {
        self.answer_appearance(name, None, None);
    }

    fn answer_appearance(&self, name: &str, icon: Option<&str>, color: Option<FolderColor>) {
        let window = &self.window.window;
        assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
        let dialog = window
            .visible_dialog()
            .unwrap()
            .downcast::<adw::AlertDialog>()
            .unwrap();
        fn named(widget: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
            if widget.widget_name() == name {
                return Some(widget.clone());
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                if let Some(found) = named(&current, name) {
                    return Some(found);
                }
                child = current.next_sibling();
            }
            None
        }
        let fields = dialog.extra_child().unwrap();
        named(&fields, "name-field")
            .unwrap()
            .downcast::<adw::EntryRow>()
            .unwrap()
            .set_text(name);
        if let Some(icon) = icon {
            named(&fields, "icon-field")
                .unwrap()
                .downcast::<adw::EntryRow>()
                .unwrap()
                .set_text(icon);
        }
        if let Some(color) = color {
            named(&fields, "color-field")
                .unwrap()
                .downcast::<adw::ComboRow>()
                .unwrap()
                .set_selected(
                    FolderColor::ALL
                        .iter()
                        .position(|value| *value == color)
                        .unwrap() as u32,
                );
        }
        if name.trim().is_empty() {
            assert!(!dialog.is_response_enabled("save"));
        } else {
            respond(&dialog, "save");
        }
        self.close_dialog();
    }
}

const SITE_A: &str = "http://127.0.0.1:9/a";
const SITE_B: &str = "http://127.0.0.1:9/b";
const SITE_C: &str = "http://127.0.0.1:9/c";

#[gtk4::test]
fn folders_group_tabs_collapse_and_keep_their_order() {
    let f = Fixture::new();
    let main = WorkspaceId::Main;
    for uri in [SITE_A, SITE_B, SITE_C] {
        f.browser.new_tab(main, uri, false);
    }
    assert_eq!(f.sidebar(main), [HOME_URI, SITE_A, SITE_B, SITE_C]);

    // A folder made from a tab's menu takes that tab.
    let b = f.tab_id(main, 2);
    f.browser.tab_command("tab_new_folder", &b);
    f.answer_name("  Work  ");
    assert_eq!(
        f.sidebar(main),
        ["[Work]", SITE_B, HOME_URI, SITE_A, SITE_C]
    );
    let work = f.browser.workspaces.borrow()[0].folders[0].id.clone();
    // The page in view did not change while the list was rearranged.
    assert_eq!(f.active().uri(), HOME_URI);

    // An empty name makes no folder; an empty folder is still shown.
    f.browser.command("new_folder");
    f.answer_name("   ");
    assert_eq!(f.browser.workspaces.borrow()[0].folders.len(), 1);
    f.browser.command("new_folder");
    f.answer_name("Later");
    assert_eq!(
        f.sidebar(main),
        ["[Work]", SITE_B, "[Later]", HOME_URI, SITE_A, SITE_C]
    );

    // Tabs move into a folder through the window action of their menu.
    let c = f.tab_id(main, 3);
    assert!(activate(
        &f.window.window,
        "win.tab_to_folder",
        format!("{c}\n{work}").to_variant()
    ));
    assert_eq!(
        f.sidebar(main),
        ["[Work]", SITE_B, SITE_C, "[Later]", HOME_URI, SITE_A]
    );
    // A folder of another workspace, or one that is gone, changes nothing.
    f.browser.move_tab_to_folder(&c, Some("f-missing"));
    f.browser.move_tab_to_folder("unknown-tab", Some(&work));
    assert_eq!(f.sidebar(main)[..3], ["[Work]", SITE_B, SITE_C]);

    // Moving a tab stays inside its folder.
    f.browser.select_id(&c);
    f.browser.command("move_right");
    assert_eq!(f.sidebar(main)[..3], ["[Work]", SITE_B, SITE_C]);
    f.browser.command("move_left");
    assert_eq!(f.sidebar(main)[..3], ["[Work]", SITE_C, SITE_B]);
    f.browser.command("move_left");
    assert_eq!(f.sidebar(main)[..3], ["[Work]", SITE_C, SITE_B]);

    // A copy and a new tab of the folder open inside it.
    f.browser.command("duplicate_tab");
    assert_eq!(f.sidebar(main)[..4], ["[Work]", SITE_C, SITE_C, SITE_B]);
    f.browser.command("close_tab");
    assert!(activate(
        &f.window.window,
        "win.folder_new_tab",
        work.to_variant()
    ));
    assert_eq!(f.sidebar(main)[..4], ["[Work]", SITE_C, SITE_B, HOME_URI]);
    assert_eq!(f.active().folder().as_deref(), Some(work.as_str()));
    f.browser.command("close_tab");

    // Collapsed, a folder hides its tabs except the one in view, and
    // switching tabs steps over the hidden ones.
    f.browser.select_id(&b);
    f.browser.toggle_folder(main, &work);
    assert_eq!(
        f.sidebar(main),
        ["[Work]", SITE_B, "[Later]", HOME_URI, SITE_A]
    );
    f.browser.command("next_tab");
    assert_eq!(f.active().uri(), HOME_URI);
    assert_eq!(f.sidebar(main), ["[Work]", "[Later]", HOME_URI, SITE_A]);
    f.browser.command("previous_tab");
    assert_eq!(f.active().uri(), SITE_A, "the folder's tabs are skipped");
    f.browser.toggle_folder(main, "f-missing");
    f.browser.toggle_folder(main, &work);
    assert_eq!(f.sidebar(main)[..3], ["[Work]", SITE_C, SITE_B]);

    // Out of the folder (the tab stays above the other loose tabs), to
    // the other workspace, and renaming.
    f.browser.tab_command("tab_leave_folder", &c);
    assert_eq!(
        f.sidebar(main),
        ["[Work]", SITE_B, "[Later]", SITE_C, HOME_URI, SITE_A]
    );
    f.browser.move_to_other_workspace(&b);
    assert_eq!(f.sidebar(WorkspaceId::Second), [SITE_B]);
    assert_eq!(f.active().folder(), None, "folders belong to one workspace");
    f.toasts();
    f.browser.command("workspace_main");
    assert!(activate(
        &f.window.window,
        "win.folder_customize",
        work.to_variant()
    ));
    f.answer_name("Projects");
    assert_eq!(f.sidebar(main)[0], "[Projects]");

    // Deleting a folder keeps its tabs.
    let a = f.tab_id(main, 2);
    assert_eq!(f.uris(main)[2], SITE_A);
    f.browser.move_tab_to_folder(&a, Some(&work));
    assert!(activate(
        &f.window.window,
        "win.folder_delete",
        work.to_variant()
    ));
    assert_eq!(f.toasts(), ["Folder deleted; its tab stays open"]);
    assert_eq!(f.sidebar(main), ["[Later]", SITE_A, SITE_C, HOME_URI]);
    let later = f.browser.workspaces.borrow()[0].folders[0].id.clone();
    f.browser.delete_folder(&later);
    assert_eq!(f.toasts(), ["Folder deleted"]);
    f.browser.delete_folder(&later);
    f.browser.folder_command("folder_customize", &later);
    f.browser.folder_command("folder_new_tab", &later);
    assert_eq!(f.sidebar(main), [SITE_A, SITE_C, HOME_URI]);

    // The number of folders is limited.
    for index in 0..MAX_FOLDERS {
        assert!(
            f.browser
                .add_folder(main, &format!("F{index}"), None, FolderColor::Neutral)
                .is_some()
        );
    }
    assert!(
        f.browser
            .add_folder(main, "One more", None, FolderColor::Neutral)
            .is_none()
    );
    assert_eq!(
        f.toasts(),
        ["This workspace has reached its 50-folder limit."]
    );
}

#[gtk4::test]
fn pins_open_or_switch_to_their_site_and_can_be_reordered_and_removed() {
    let f = Fixture::new();
    let main = WorkspaceId::Main;
    let pins = || -> Vec<String> {
        f.browser
            .pins
            .borrow()
            .iter()
            .map(|pin| pin.uri.clone())
            .collect()
    };
    assert!(!f.browser.sidebar.pins().widget().is_visible());

    // Only web pages can be pinned.
    f.browser.command("pin_tab");
    assert_eq!(f.toasts(), ["Open a web page to pin it."]);
    f.open_failing_page();
    f.browser.command("pin_tab");
    assert_eq!(f.toasts(), ["Pinned to quick access"]);
    assert_eq!(pins(), [WEB.as_str()]);
    assert!(f.browser.sidebar.pins().widget().is_visible());
    assert_eq!(
        f.browser.sidebar.pins().tooltips(),
        [format!("{0}\n{0}", WEB.as_str())]
    );
    // The same command removes the pin of the page in view.
    f.browser.command("pin_tab");
    assert_eq!(f.toasts(), ["Pin removed"]);
    assert!(pins().is_empty());

    // Pin three sites from their tabs' menus.
    for uri in [
        "http://one.example.test/",
        "http://two.example.test/",
        "http://www.three.example.test/x",
    ] {
        f.browser.new_tab(main, uri, false);
        let last = f.uris(main).len() - 1;
        f.browser.tab_command("tab_pin", &f.tab_id(main, last));
    }
    f.toasts();
    assert_eq!(pins().len(), 3);

    // A click goes to the tab already on that site…
    f.browser.sidebar.pins().click(1);
    assert_eq!(f.active().uri(), "http://two.example.test/");
    assert_eq!(f.uris(main).len(), 4);
    // …also when the tab is on another page of the site, with or
    // without `www.`…
    f.browser.workspaces.borrow()[0].tabs[3].update("http://three.example.test/other", "Other");
    f.browser.open_pin(2, false);
    assert_eq!(f.selected(main), 3);
    assert_eq!(f.uris(main).len(), 4);
    // …and opens a tab when there is none, or when a new tab is asked for.
    f.browser.command("workspace_second");
    f.browser.open_pin(0, false);
    assert_eq!(
        f.uris(WorkspaceId::Second),
        [HOME_URI, "http://one.example.test/"]
    );
    assert!(activate(
        &f.window.window,
        "win.pin_open_new_tab",
        0i32.to_variant()
    ));
    assert_eq!(f.uris(WorkspaceId::Second).len(), 3);
    f.browser.open_pin(9, false);

    assert!(activate(
        &f.window.window,
        "win.pin_move_later",
        0i32.to_variant()
    ));
    assert_eq!(
        pins(),
        [
            "http://two.example.test/",
            "http://one.example.test/",
            "http://www.three.example.test/x"
        ]
    );
    assert!(activate(
        &f.window.window,
        "win.pin_move_earlier",
        2i32.to_variant()
    ));
    assert!(activate(
        &f.window.window,
        "win.pin_move_earlier",
        0i32.to_variant()
    ));
    assert!(activate(
        &f.window.window,
        "win.pin_move_later",
        2i32.to_variant()
    ));
    assert_eq!(pins()[1], "http://www.three.example.test/x");
    assert!(activate(
        &f.window.window,
        "win.pin_remove",
        1i32.to_variant()
    ));
    assert_eq!(f.toasts(), ["Pin removed"]);
    assert!(activate(
        &f.window.window,
        "win.pin_remove",
        7i32.to_variant()
    ));
    assert_eq!(
        pins(),
        ["http://two.example.test/", "http://one.example.test/"]
    );

    // Quick access has a limit.
    f.browser.pins.borrow_mut().clear();
    for index in 0..MAX_PINS {
        let pin = SavedPin::new(&format!("http://pin{index}.example.test/"), "Pin").unwrap();
        f.browser.pins.borrow_mut().push(pin);
    }
    f.browser.command("workspace_main");
    f.browser.select_position(1);
    f.browser.command("pin_tab");
    assert_eq!(f.toasts(), ["Quick access is full. Remove a pin first."]);
    assert_eq!(pins().len(), MAX_PINS);
}

/// Moving or removing a pin rebuilds the grid of pins while the pin's
/// menu is open. The menu stays where it was until it closes, then leaves
/// the sidebar (f8324ca: it used to belong to the pin's button, and went
/// with it).
#[gtk4::test]
fn a_pin_menu_stays_open_while_the_pins_are_moved_or_removed() {
    let f = Fixture::new();
    for (uri, title) in [(SITE_A, "A"), (SITE_B, "B"), (SITE_C, "C")] {
        f.browser
            .pins
            .borrow_mut()
            .push(SavedPin::new(uri, title).unwrap());
    }
    f.browser.sync_pins();
    settle();
    let pins = f.browser.sidebar.pins();
    let uris = || -> Vec<String> {
        f.browser
            .pins
            .borrow()
            .iter()
            .map(|pin| pin.uri.clone())
            .collect()
    };
    let open = |index: usize| {
        pins.open_menu(index);
        settle();
        let menus = pins.open_menus();
        assert_eq!(menus.len(), 1, "one menu for pin {index}");
        assert!(menus[0].is_visible());
        menus[0].clone()
    };

    // The pin moves while its menu is open.
    let menu = open(1);
    assert!(activate(
        &f.window.window,
        "win.pin_move_earlier",
        1i32.to_variant()
    ));
    settle();
    assert_eq!(uris(), [SITE_B, SITE_A, SITE_C]);
    assert_eq!(
        pins.open_menus(),
        std::slice::from_ref(&menu),
        "the menu went with the pin"
    );
    assert!(menu.is_visible());
    // Closed, it leaves the sidebar.
    menu.popdown();
    settle();
    assert!(pins.open_menus().is_empty());

    // The same when the pin is removed.
    let menu = open(2);
    assert!(activate(
        &f.window.window,
        "win.pin_remove",
        2i32.to_variant()
    ));
    settle();
    f.toasts();
    assert_eq!(uris(), [SITE_B, SITE_A]);
    assert_eq!(
        pins.open_menus(),
        std::slice::from_ref(&menu),
        "the menu went with the pin"
    );
    assert!(menu.is_visible());
    menu.popdown();
    settle();
    assert!(pins.open_menus().is_empty());
}

#[gtk4::test]
fn folders_and_pins_come_back_after_the_window_is_reopened() {
    let f = Fixture::new();
    let main = WorkspaceId::Main;
    for uri in [SITE_A, SITE_B, SITE_C] {
        f.browser.new_tab(main, uri, false);
    }
    let work = f
        .browser
        .add_folder(main, "Work", None, FolderColor::Neutral)
        .unwrap();
    let empty = f
        .browser
        .add_folder(main, "Empty, kept", None, FolderColor::Neutral)
        .unwrap();
    let reading = f
        .browser
        .add_folder(WorkspaceId::Second, "Reading", None, FolderColor::Neutral)
        .unwrap();
    for index in [2, 3] {
        f.browser
            .move_tab_to_folder(&f.tab_id(main, index), Some(&work));
    }
    f.browser.toggle_folder(main, &empty);
    f.browser.new_tab(WorkspaceId::Second, SITE_A, false);
    f.browser
        .move_tab_to_folder(&f.tab_id(WorkspaceId::Second, 0), Some(&reading));
    f.browser.toggle_folder(WorkspaceId::Second, &reading);
    for (uri, title) in [
        ("http://mail.example.test/", "Mail"),
        ("http://chat.example.test/", "Chat"),
    ] {
        f.browser
            .pins
            .borrow_mut()
            .push(SavedPin::new(uri, title).unwrap());
    }
    f.browser.sync_pins();
    assert!(activate(
        &f.window.window,
        "win.folder_customize",
        work.to_variant()
    ));
    f.answer_appearance("Work", Some("🧭"), Some(FolderColor::Violet));
    assert!(activate(
        &f.window.window,
        "win.folder_pin",
        work.to_variant()
    ));
    assert!(activate(
        &f.window.window,
        "win.pin_customize",
        0i32.to_variant()
    ));
    f.answer_appearance("Mail", Some("📫"), None);
    f.browser.select_position(2);
    let before = f.sidebar(main);
    assert_eq!(
        before,
        ["[Work]", SITE_B, SITE_C, "[Empty, kept]", HOME_URI, SITE_A]
    );
    f.window.window.close();

    // What is on disk says nothing readable: it is in the encrypted vault.
    let stored = session::load_from(&f.vault.store("session.json")).unwrap();
    assert_eq!(stored.pins.len(), 2);
    assert_eq!(stored.pins[0].icon.as_deref(), Some("📫"));
    let folder = &stored.workspaces[0].folders[0];
    assert!(folder.pinned);
    assert_eq!(folder.icon.as_deref(), Some("🧭"));
    assert_eq!(folder.color, FolderColor::Violet);
    assert_eq!(stored.workspaces[0].folders.len(), 2);
    assert_eq!(
        stored.workspaces[0].tabs[0].folder.as_deref(),
        Some(work.as_str())
    );
    let raw = std::fs::read(f.profile.vault_db()).unwrap();
    for text in ["Work", "mail.example.test", "127.0.0.1:9"] {
        assert!(
            !raw.windows(text.len())
                .any(|window| window == text.as_bytes()),
            "{text} is readable in the vault file"
        );
    }

    // A new window on the same profile restores all of it.
    let again = f.reopen();
    assert_eq!(again.sidebar(main), before);
    assert_eq!(again.active().uri(), SITE_C);
    assert_eq!(again.selected(main), 1);
    assert!(activate(
        &again.window.window,
        "win.folder_open_all",
        work.to_variant()
    ));
    assert_eq!(again.active().uri(), SITE_B);
    assert!(
        again.browser.workspaces.borrow()[0].tabs[..2]
            .iter()
            .all(|tab| tab.view().is_some())
    );
    // The collapsed folders are still collapsed, the empty one still
    // there. A collapsed folder shows only its workspace's selected tab.
    assert_eq!(again.sidebar(WorkspaceId::Second), ["[Reading]", SITE_A]);
    {
        let all = again.browser.workspaces.borrow();
        assert!(all[0].folders[1].collapsed && all[0].folders[1].name == "Empty, kept");
        assert!(all[1].folders[0].collapsed);
        assert_eq!(all[1].tabs[0].folder().as_deref(), Some(reading.as_str()));
    }
    assert_eq!(
        again.browser.sidebar.pins().tooltips(),
        [
            "Mail\nhttp://mail.example.test/",
            "Chat\nhttp://chat.example.test/"
        ]
    );
    assert_eq!(
        again.browser.sidebar.profile_label().as_deref(),
        Some("Default")
    );
}

/// A tab on a local file is saved with its address and restored, as in
/// Firefox. Like any restored tab it loads when it is first shown. A
/// private tab on the same file is not saved. When the file is gone, the
/// tab keeps its address and shows the usual page for a failed load.
#[gtk4::test]
fn a_tab_on_a_local_file_is_restored() {
    let f = Fixture::new();
    let main = WorkspaceId::Main;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("local-notes.html");
    std::fs::write(&file, "<title>Local notes</title><p>Kept on disk</p>").unwrap();
    let uri = url::Url::from_file_path(&file).unwrap().to_string();
    let notes = f.load(&uri, "Local notes");
    // WebKit can report the title after Finished. Check the persisted
    // snapshot before a tab switch or shutdown can incidentally save it.
    let web = notes.view().unwrap().web.clone();
    web.evaluate_javascript(
        "document.title = 'Late title'",
        None,
        None,
        None::<&gio::Cancellable>,
        |_| {},
    );
    assert!(wait_until(WAIT, || f
        .saved_session()
        .is_some_and(|s| s.contains("Late title"))));
    web.evaluate_javascript(
        "document.title = 'Local notes'",
        None,
        None,
        None::<&gio::Cancellable>,
        |_| {},
    );
    assert!(wait_until(WAIT, || notes.title() == "Local notes"));
    f.browser.command("new_private_tab");
    f.load(&uri, "Local notes");
    // The last tab shown is a web page, so the file's tab is restored
    // without a view. The page's port refuses at once: a load to port 9
    // never ends on a CI runner and was saved as a new tab.
    f.browser.new_tab(main, &WEB, true);
    assert_eq!(f.uris(main).iter().filter(|tab| **tab == uri).count(), 2);

    let again = f.reopen();
    assert_eq!(again.uris(main), [uri.as_str(), WEB.as_str()]);
    let restored = again.browser.workspaces.borrow()[main.index()].tabs[0].clone();
    assert_eq!(restored.title(), "Local notes");
    assert!(
        restored.view().is_none(),
        "the file loaded before it was shown"
    );
    assert!(again.toasts().is_empty());
    let text = again.saved_session().unwrap();
    assert!(text.contains(&uri), "{text}");

    again.browser.select(main, 0);
    assert!(
        wait_until(WAIT, || restored.view().is_some_and(|view| {
            !view.web.is_loading() && view.web.uri().as_deref() == Some(uri.as_str())
        }) && restored.title() == "Local notes"),
        "the restored file did not load: {:?}",
        restored.title()
    );
    assert_eq!(again.problem(), None);

    // The file is gone at the next start: the tab shows why it is empty.
    // Closing the second window saves the file's tab as the selected one.
    std::fs::remove_file(&file).unwrap();
    drop(again);
    let last = f.reopen();
    assert_eq!(last.uris(main), [uri.as_str(), WEB.as_str()]);
    assert_eq!(last.active().uri(), uri);
    assert!(
        wait_until(WAIT, || last.problem().is_some()),
        "a missing file showed no problem page"
    );
    assert_eq!(
        last.problem(),
        Some((
            "Could not load this page".to_owned(),
            "Check your connection and try again.".to_owned()
        ))
    );
    assert_eq!(last.active().uri(), uri);
    // The tab keeps its address for the next start.
    last.window.window.close();
    settle();
    let stored = session::load_from(&last.vault.store("session.json")).unwrap();
    assert_eq!(stored.workspaces[main.index()].tabs[0].uri, uri);
}

#[gtk4::test]
fn pinned_folders_keep_their_tabs_when_ordinary_restore_is_off() {
    let f = Fixture::prepared(|profile| {
        let mut pinned = SavedFolder::new("f-work", "Work", true).unwrap();
        pinned.pinned = true;
        let loose = SavedFolder::new("f-loose", "Loose", false).unwrap();
        session::save(
            &profile.data_dir().join("session.json"),
            Session {
                workspace: WorkspaceId::Main,
                workspaces: [
                    SavedWorkspace {
                        selected: 0,
                        folders: vec![pinned, loose],
                        tabs: vec![
                            SavedTab::new(HOME_URI, ""),
                            SavedTab::new(HISTORY, "History").in_folder(Some("f-work")),
                            SavedTab::new(BOOKMARKS, "Bookmarks").in_folder(Some("f-work")),
                            SavedTab::new(WEB.as_str(), "Loose").in_folder(Some("f-loose")),
                        ],
                        split: None,
                    },
                    SavedWorkspace::default(),
                    Default::default(),
                    Default::default(),
                    Default::default(),
                ],
                pins: vec![SavedPin::new(WEB.as_str(), "Pin").unwrap()],
            },
        )
        .unwrap();
        ConfigStore::open(profile.config_path())
            .unwrap()
            .save(Preferences {
                restore_session: false,
                ..Preferences::default()
            })
            .unwrap();
    });
    let main = WorkspaceId::Main;
    assert_eq!(f.uris(main), [HISTORY, BOOKMARKS]);
    assert_eq!(f.sidebar(main), ["[Work]", HISTORY]);
    assert_eq!(f.browser.pins.borrow().len(), 1);
    assert!(activate(
        &f.window.window,
        "win.folder_open_all",
        "f-work".to_variant()
    ));
    assert_eq!(f.sidebar(main), ["[Work]", HISTORY, BOOKMARKS]);
    assert!(f.browser.new_tab_in(main, WEB.as_str(), true, true));
    let private = f.active();
    f.browser.toggle_pin(&private);
    assert_eq!(f.browser.pins.borrow().len(), 1);
    f.browser.move_tab_to_folder(&private.id, Some("f-work"));
    f.browser.new_tab(main, WEB.as_str(), false);
    f.window.window.close();
    let stored = session::load_from(&f.vault.store("session.json")).unwrap();
    assert_eq!(
        stored.workspaces[0]
            .tabs
            .iter()
            .map(|tab| tab.uri.as_str())
            .collect::<Vec<_>>(),
        [HISTORY, BOOKMARKS]
    );
    assert_eq!(stored.workspaces[0].folders.len(), 1);
    assert_eq!(stored.pins.len(), 1);
}

/// Of two internal pages written one right after the other in a new tab,
/// the engine could cancel both: the tab stayed blank, without an address.
#[gtk4::test]
fn an_internal_page_asked_for_while_another_is_written_opens_after_it() {
    let shows = |tab: &Tab, view: &TabView, uri: &str, title: &str| {
        wait_until(WAIT, || {
            !view.web.is_loading()
                && view.web.uri().as_deref() == Some(uri)
                && view.web.title().as_deref() == Some(title)
                && tab.uri() == uri
                && tab.title() == title
        })
    };
    // At the start of the New Tab page, and at later moments of it.
    for gap in [0, 5, 10, 20, 40, 80, 160] {
        let f = Fixture::new();
        let tab = f.active();
        let view = tab.view().unwrap();
        wait_until(Duration::from_millis(gap), || false);
        f.browser.command("history");
        f.browser.command("bookmarks");
        assert_eq!(
            (tab.uri(), tab.title()),
            (BOOKMARKS.into(), "Bookmarks".into())
        );
        assert_eq!(view.next_page.borrow().as_deref(), Some(BOOKMARKS));
        assert_eq!(f.browser.toolbar.omnibar().text(), BOOKMARKS);
        // Asking for it again changes nothing.
        f.browser.command("refresh");
        assert_eq!(tab.uri(), BOOKMARKS);
        assert!(
            shows(&tab, &view, BOOKMARKS, "Bookmarks"),
            "after {gap} ms: tab {:?}, page {:?}",
            tab.uri(),
            view.web.uri()
        );
        assert!(view.next_page.borrow().is_none() && !view.failed.get());
        assert!(page_text(&view.web).contains("<title>Bookmarks</title>"));
    }

    // A web address takes the place of the page that waits.
    let server = cookie_site();
    let site = format!("{}/next", server.base);
    let f = Fixture::new();
    let tab = f.active();
    let view = tab.view().unwrap();
    f.browser.command("history");
    f.browser.command("bookmarks");
    f.browser.navigate_active(&site);
    assert!(view.next_page.borrow().is_none());
    assert!(shows(&tab, &view, &site, "Site /next"));
}

/// Stopping the first load of a new tab leaves the engine without an
/// address. The tab keeps its own, so Reload opens the page.
#[gtk4::test]
fn a_new_tab_stopped_before_its_page_arrives_keeps_its_address() {
    let f = Fixture::new();
    let tab = f.active();
    let view = tab.view().unwrap();
    f.browser.command("history");
    assert!(view.web.is_loading());
    f.browser.command("bookmarks");
    assert!(view.next_page.borrow().is_some());
    // Reload stops a load that is under way.
    f.browser.command("reload");
    assert!(
        view.next_page.borrow().is_none(),
        "nothing opens after a stop"
    );
    assert!(wait_until(WAIT, || !view.web.is_loading()));
    settle();
    assert!(
        tab.uri().starts_with("bitter://"),
        "address {:?}",
        tab.uri()
    );
    f.browser.command("reload");
    let title = Tab::internal_title(&tab.uri(), false).unwrap();
    assert!(
        wait_until(WAIT, || !view.web.is_loading()
            && view.web.title().as_deref() == Some(title)),
        "the page did not open: tab {:?}, page {:?}",
        tab.uri(),
        view.web.uri()
    );
}
