//! Tabs that pages open, the selection of each workspace and where the
//! keyboard is while tabs change (UI-02). Closing, reordering and moving
//! tabs are in `browser_tests`.

use super::browser_tests::{Fixture, WAIT, evaluated};
use super::*;
use crate::test_support::{Server, page, settle, wait_until};

const MAIN: WorkspaceId = WorkspaceId::Main;

/// A site whose pages have their path as the title.
fn site() -> Server {
    Server::start(|head| {
        let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
        page(&path, &[], "<h1>Page</h1>")
    })
}

impl Fixture {
    /// Has the page of the active tab open `uri` and waits for its tab.
    fn pop_up(&self, uri: &str) -> Rc<Tab> {
        let before = self.browser.workspaces.borrow()[self.browser.workspace.get().index()]
            .tabs
            .len();
        let opener = self.active();
        evaluated(
            &opener.view().unwrap().web,
            &format!("window.popup = window.open('{uri}'); String(popup !== null)"),
        );
        assert!(
            wait_until(WAIT, || self.active().id != opener.id
                && self.active().uri() == uri
                && self.active().title() == uri[uri.rfind("/pop").unwrap()..]),
            "no pop-up of {uri}: {:?}, active {:?} {:?}",
            self.uris(self.browser.workspace.get()),
            self.active().uri(),
            self.active().title()
        );
        let tabs = self.browser.workspaces.borrow()[self.browser.workspace.get().index()]
            .tabs
            .len();
        assert_eq!(tabs, before + 1, "one pop-up is one tab");
        self.active()
    }

    /// Closes the active tab from its own page and waits until it is gone.
    fn close_from_script(&self) {
        let tab = self.active();
        tab.view().unwrap().web.evaluate_javascript(
            "window.close()",
            None,
            None,
            gio::Cancellable::NONE,
            |_| {},
        );
        assert!(
            wait_until(WAIT, || self.browser.tab_position(&tab.id).is_none()),
            "window.close() left the tab open"
        );
        settle();
    }

    /// The tab whose row in the list has the keyboard.
    fn focused_row(&self) -> Option<String> {
        self.focus()?
            .downcast::<gtk4::ListBoxRow>()
            .ok()
            .map(|row| row.widget_name().to_string())
    }
}

#[gtk4::test]
fn a_pop_up_opens_beside_its_page_and_closes_back_to_it() {
    let f = Fixture::new();
    let server = site();
    f.browser.new_tab(MAIN, "bitter://history", false);
    f.load(&format!("{}/opener", server.base), "/opener");
    let opener = f.active();
    let uri = format!("{}/pop", server.base);
    let popup = f.pop_up(&uri);
    assert_eq!(
        f.uris(MAIN),
        [opener.uri(), uri, "bitter://history".to_owned()],
        "the pop-up is next to its page, before the other tabs"
    );
    assert!(!popup.private);
    assert!(f.page_has_focus());
    // The two pages can talk, which sign-in and payment pop-ups need.
    let web = popup.view().unwrap().web.clone();
    assert_eq!(evaluated(&web, "opener.document.title"), "/opener");

    f.close_from_script();
    assert_eq!(f.active().id, opener.id);
    assert_eq!(f.uris(MAIN).len(), 2);
    assert!(f.page_has_focus());

    // With its page gone, a pop-up closes to the nearest tab.
    f.pop_up(&format!("{}/pop2", server.base));
    f.browser.close(&opener.id);
    f.close_from_script();
    assert_eq!(f.uris(MAIN), ["bitter://history"]);
    assert_eq!(f.active().uri(), "bitter://history");
}

#[gtk4::test]
fn a_pop_up_keeps_the_folder_and_the_privacy_of_its_page() {
    let f = Fixture::new();
    let server = site();
    f.load(&format!("{}/opener", server.base), "/opener");
    f.browser.new_tab(MAIN, "bitter://history", false);
    f.browser.tab_command("tab_new_folder", &f.active().id);
    f.answer_name("Work");
    let popup = f.pop_up(&format!("{}/pop", server.base));
    assert!(popup.folder().is_some());
    assert_eq!(
        f.browser
            .tab_position(&popup.id)
            .map(|(_, position)| position),
        Some(1)
    );

    f.browser.command("new_private_tab");
    f.load(&format!("{}/private", server.base), "/private");
    let popup = f.pop_up(&format!("{}/pop-private", server.base));
    assert!(popup.private, "a private page opened an ordinary tab");
    let saved = f.saved_session().unwrap_or_default();
    assert!(!saved.contains("private"), "{saved}");
}

#[gtk4::test]
fn a_page_cannot_open_a_tab_in_a_full_workspace() {
    let f = Fixture::new();
    let server = site();
    f.load(&format!("{}/opener", server.base), "/opener");
    for _ in 1..MAX_TABS {
        assert!(f.browser.new_tab(MAIN, "bitter://history", false));
    }
    let web = f.active().view().unwrap().web.clone();
    assert_eq!(
        evaluated(&web, "String(window.open('/pop') === null)"),
        "true"
    );
    assert_eq!(
        f.toasts(),
        ["A page tried to open a tab, but this workspace has 100 tabs."]
    );
    assert_eq!(f.uris(MAIN).len(), MAX_TABS);
    assert_eq!(f.active().title(), "/opener");
}

#[gtk4::test]
fn each_workspace_keeps_its_selected_tab_and_takes_the_keyboard() {
    let f = Fixture::new();
    let second = WorkspaceId::Second;
    f.browser.new_tab(MAIN, "bitter://history", true);
    f.browser.new_tab(MAIN, "bitter://bookmarks", false);
    f.browser.command("workspace_second");
    f.browser.new_tab(second, "bitter://bookmarks", true);
    f.browser.new_tab(second, "bitter://history", false);
    for (command, workspace, uri, selected) in [
        ("workspace_main", MAIN, "bitter://history", 1),
        ("workspace_second", second, "bitter://bookmarks", 1),
        ("workspace_main", MAIN, "bitter://history", 1),
    ] {
        f.browser.command(command);
        assert_eq!(f.active().uri(), uri, "{command}");
        assert_eq!(f.selected(workspace), selected, "{command}");
        assert!(f.page_has_focus(), "{command}");
    }
    // A tab closed in a workspace out of sight does not bring it back.
    let id = f.browser.workspaces.borrow()[second.index()].tabs[1]
        .id
        .clone();
    f.browser.close(&id);
    assert_eq!(f.browser.workspace.get(), MAIN);
    assert_eq!(f.active().uri(), "bitter://history");
    assert_eq!(f.uris(second), [HOME_URI, "bitter://history"]);
}

#[gtk4::test]
fn the_keyboard_goes_to_the_address_bar_of_a_new_tab_and_to_the_page_of_a_selected_one() {
    let f = Fixture::new();
    for command in ["new_tab", "new_private_tab"] {
        f.browser.command(command);
        assert!(f.address_has_focus(), "{command}");
    }
    for command in ["next_tab", "previous_tab", "close_tab"] {
        f.browser.command(command);
        assert!(f.page_has_focus(), "{command}");
    }
    f.browser.command("focus_omnibar");
    assert!(f.address_has_focus());
}

/// Before this test, the first arrow key in the tab list selected the next
/// tab and moved the keyboard to its page: the list could only be walked
/// one tab at a time.
#[gtk4::test]
fn arrow_keys_walk_the_tab_list_and_enter_goes_to_the_page() {
    let f = Fixture::new();
    for uri in ["bitter://history", "bitter://bookmarks"] {
        f.browser.new_tab(MAIN, uri, false);
    }
    let ids: Vec<String> = f.browser.workspaces.borrow()[0]
        .tabs
        .iter()
        .map(|tab| tab.id.clone())
        .collect();
    let row = f.browser.sidebar.tab_list().row(&ids[0]).unwrap();
    let list = row.parent().and_downcast::<gtk4::ListBox>().unwrap();
    let press = |lines: i32| {
        list.emit_by_name::<()>(
            "move-cursor",
            &[&gtk4::MovementStep::DisplayLines, &lines, &false, &false],
        );
    };
    assert!(row.grab_focus());
    for (lines, id) in [(1, &ids[1]), (1, &ids[2]), (-1, &ids[1])] {
        press(lines);
        assert_eq!(&f.active().id, id);
        assert_eq!(f.focused_row().as_ref(), Some(id));
    }
    // Enter, Space and a click on the row.
    list.emit_by_name::<()>("activate-cursor-row", &[]);
    assert_eq!(f.active().id, ids[1]);
    assert!(f.page_has_focus());
}
