//! What the address bar, Back, Forward, Reload and Stop do on pages of a
//! loopback server: redirects, addresses and titles that a script changes,
//! errors of the server and loads that end early (UI-01).

use super::browser_tests::{Fixture, WAIT, evaluated};
use super::*;
use crate::test_support::{Server, page, settle, wait_until};
use std::sync::{Arc, Condvar, Mutex};

/// An answer with a status of its own.
fn answer(status: &str, headers: &[&str], body: &str) -> Vec<u8> {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for line in headers {
        head.push_str(line);
        head.push_str("\r\n");
    }
    format!(
        "{head}Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// Holds the answers to `/slow` pages until it is opened.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    fn wait(&self) {
        let (open, changed) = &*self.0;
        let open = open.lock().unwrap();
        // Bounded, so that a failed test does not leave the thread behind.
        drop(changed.wait_timeout_while(open, WAIT, |open| !*open));
    }

    fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}

/// A site with a page for each case below.
fn site(gate: &Gate) -> Server {
    let gate = gate.clone();
    Server::start(move |head| {
        let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
        let html = "Content-Type: text/html; charset=utf-8";
        let (route, value) = path[1..].split_once('/').unwrap_or((&path[1..], ""));
        match route {
            // /status/404 has a page, /empty/404 has none.
            "status" => answer(
                &format!("{value} Answer"),
                &[html],
                &format!("<!doctype html><title>Site {value}</title><p>Sorry"),
            ),
            "empty" => answer(&format!("{value} Answer"), &[html], ""),
            // /moved/302 goes to /page/moved.
            "moved" => answer(
                &format!("{value} Answer"),
                &["Location: /page/moved"],
                "<title>Not shown</title>",
            ),
            "slow" => {
                gate.wait();
                page(&format!("Slow {value}"), &[], "<p>Late")
            }
            _ => page(&format!("Page {value}"), &[], "<h1>Page</h1>"),
        }
    })
}

impl Fixture {
    /// Goes to `uri` as the address bar does, and waits for the problem
    /// page. Returns its title and text.
    fn fails(&self, uri: &str) -> (String, String) {
        self.browser.navigate_active(uri);
        self.problem_shown(uri)
    }

    fn problem_shown(&self, what: &str) -> (String, String) {
        let view = self.active().view().unwrap();
        assert!(
            wait_until(WAIT, || view.failed.get() && view.problem_title().is_some()),
            "{what}: no problem page; title {:?}",
            self.active().title()
        );
        (
            view.problem_title().unwrap(),
            view.problem_description().unwrap_or_default(),
        )
    }

    /// Waits until the active tab shows `uri` with `title`, in the tab and
    /// in the address bar, and nothing loads.
    fn at(&self, uri: &str, title: &str) {
        let tab = self.active();
        let view = tab.view().unwrap();
        assert!(
            wait_until(WAIT, || tab.uri() == uri
                && tab.title() == title
                && !view.web.is_loading()
                && view.page_address() == uri
                && self.entry().text() == uri),
            "not at {uri} ({title}): tab {:?} {:?}, page {:?}, engine {:?}, address bar {:?}",
            tab.uri(),
            tab.title(),
            view.page_address(),
            view.web.uri(),
            self.entry().text()
        );
        assert!(!view.failed.get());
        assert_eq!(view.problem_title(), None);
    }

    pub(super) fn focus(&self) -> Option<gtk4::Widget> {
        gtk4::prelude::RootExt::focus(&self.window.window)
    }

    fn has_focus_inside(&self, widget: &impl IsA<gtk4::Widget>) -> bool {
        self.focus().is_some_and(|focus| {
            focus == *widget.upcast_ref::<gtk4::Widget>() || focus.is_ancestor(widget)
        })
    }

    /// Whether keys go to the page of the active tab.
    pub(super) fn page_has_focus(&self) -> bool {
        self.has_focus_inside(&self.active().view().unwrap().web)
    }

    pub(super) fn address_has_focus(&self) -> bool {
        self.has_focus_inside(&self.entry())
    }

    fn can_go(&self) -> (bool, bool) {
        let web = &self.active().view().unwrap().web;
        (web.can_go_back(), web.can_go_forward())
    }
}

#[gtk4::test]
fn back_forward_and_reload_follow_the_pages_of_the_tab() {
    let f = Fixture::new();
    let server = site(&Gate::default());
    let uri = |name: &str| format!("{}/page/{name}", server.base);
    f.load(&uri("one"), "Page one");
    f.load(&uri("two"), "Page two");
    f.load(&uri("three"), "Page three");
    assert!(f.can_go().0 && !f.can_go().1);

    f.browser.command("back");
    f.at(&uri("two"), "Page two");
    f.browser.command("back");
    f.at(&uri("one"), "Page one");
    f.browser.command("forward");
    f.at(&uri("two"), "Page two");
    assert_eq!(f.can_go(), (true, true));

    // Both ways of loading again ask the server and keep the place.
    for command in ["reload", "hard_reload"] {
        let asked = server.requests_for("/page/two").len();
        f.browser.command(command);
        assert!(
            wait_until(WAIT, || server.requests_for("/page/two").len() > asked),
            "{command} did not ask for the page"
        );
        f.at(&uri("two"), "Page two");
        assert_eq!(f.can_go(), (true, true), "{command}");
    }

    // A new page after going back replaces what was ahead.
    f.load(&uri("four"), "Page four");
    assert_eq!(f.can_go(), (true, false));
    f.browser.command("forward");
    settle();
    f.at(&uri("four"), "Page four");
}

#[gtk4::test]
fn a_redirect_leaves_only_the_page_it_ends_at() {
    let f = Fixture::new();
    let server = site(&Gate::default());
    let first = format!("{}/page/first", server.base);
    let landing = format!("{}/page/moved", server.base);
    for status in ["301", "302", "303", "307", "308"] {
        f.load(&first, "Page first");
        let moved = format!("{}/moved/{status}", server.base);
        f.browser.navigate_active(&moved);
        f.at(&landing, "Page moved");
        assert!(
            f.history_urls().contains(&landing) && !f.history_urls().contains(&moved),
            "{status}: {:?}",
            f.history_urls()
        );
        // Back goes to the page before the redirect, not into it again.
        f.browser.command("back");
        f.at(&first, "Page first");
    }
}

#[gtk4::test]
fn the_address_and_the_title_follow_the_scripts_of_the_page() {
    let f = Fixture::new();
    let server = site(&Gate::default());
    let start = format!("{}/page/app", server.base);
    let tab = f.load(&start, "Page app");
    let web = tab.view().unwrap().web.clone();

    evaluated(&web, "document.title = 'Inbox (1)'; ''");
    f.at(&start, "Inbox (1)");
    let title = |uri: &str| {
        let rows = f.browser.history.recent(100).unwrap();
        rows.into_iter()
            .find(|(url, _)| url == uri)
            .map(|(_, title)| title)
    };
    assert_eq!(title(&start).as_deref(), Some("Inbox (1)"));

    let message = format!("{}/page/message?id=7#top", server.base);
    evaluated(
        &web,
        "history.pushState({}, '', '/page/message?id=7#top'); ''",
    );
    f.at(&message, "Inbox (1)");
    evaluated(&web, "document.title = 'Message'; ''");
    f.at(&message, "Message");
    let other = format!("{}/page/other", server.base);
    evaluated(&web, "history.replaceState({}, '', '/page/other'); ''");
    f.at(&other, "Message");

    // The script's pages are places to go back to, and nothing was loaded.
    f.browser.command("back");
    f.at(&start, "Message");
    f.browser.command("forward");
    f.at(&other, "Message");
    assert_eq!(server.requests_for("/page/message?id=7").len(), 0);
    assert_eq!(server.requests_for("/page/other").len(), 0);
}

#[gtk4::test]
fn an_error_of_the_server_shows_the_page_it_sent() {
    let f = Fixture::new();
    let server = site(&Gate::default());
    for status in ["403", "404", "410", "500", "503"] {
        let uri = format!("{}/status/{status}", server.base);
        f.browser.navigate_active(&uri);
        f.at(&uri, &format!("Site {status}"));
    }
}

#[gtk4::test]
fn an_error_of_the_server_without_a_page_is_explained() {
    let f = Fixture::new();
    let server = site(&Gate::default());
    let before = format!("{}/page/before", server.base);
    for (status, title) in [
        ("404", "This page was not found"),
        ("410", "This page was not found"),
        ("403", "The site refused to show this page"),
        ("500", "The site has a problem"),
        ("503", "The site has a problem"),
        ("400", "The site refused to show this page"),
    ] {
        f.load(&before, "Page before");
        let path = format!("/empty/{status}");
        let uri = format!("{}{path}", server.base);
        let (shown, text) = f.fails(&uri);
        assert_eq!(shown, title, "{status}");
        assert!(text.contains(status), "{status}: {text}");
        assert_eq!(f.active().uri(), uri);
        assert_eq!(f.entry().text(), uri);
        assert!(!f.history_urls().contains(&uri), "{status}");

        // Reload asks again, and Back leaves.
        let asked = server.requests_for(&path).len();
        f.browser.command("reload");
        assert!(wait_until(WAIT, || server.requests_for(&path).len() > asked));
        assert_eq!(f.problem_shown(&uri).0, title);
        f.browser.command("back");
        f.at(&before, "Page before");
    }

    // An empty page that is no error is the site's own.
    let empty = format!("{}/empty/200", server.base);
    f.browser.navigate_active(&empty);
    f.at(&empty, &empty);
}

#[gtk4::test]
fn a_page_opened_before_another_arrived_takes_its_place() {
    let f = Fixture::new();
    let gate = Gate::default();
    let server = site(&gate);
    let first = format!("{}/page/first", server.base);
    f.load(&first, "Page first");
    for round in 0..6 {
        let slow = format!("{}/slow/{round}", server.base);
        let next = format!("{}/page/next-{round}", server.base);
        f.browser.navigate_active(&slow);
        // Before the request leaves, and while the site keeps it waiting.
        if round % 2 == 1 {
            assert!(wait_until(WAIT, || {
                !server.requests_for(&format!("/slow/{round}")).is_empty()
                    || f.active().view().unwrap().web.estimated_load_progress() > 0.0
            }));
        }
        f.browser.navigate_active(&next);
        f.at(&next, &format!("Page next-{round}"));
        assert!(
            f.history_urls().contains(&next),
            "round {round}: the page that took over is missing from the history"
        );
        assert!(!f.history_urls().contains(&slow));
    }
    gate.open();
    crate::test_support::wait_until(Duration::from_millis(300), || false);
    let last = format!("{}/page/next-5", server.base);
    f.at(&last, "Page next-5");
}

#[gtk4::test]
fn stopping_a_load_keeps_the_page_and_its_address() {
    let f = Fixture::new();
    let gate = Gate::default();
    let server = site(&gate);
    let first = format!("{}/page/first", server.base);
    let slow = format!("{}/slow/one", server.base);
    let view = f.load(&first, "Page first").view().unwrap();
    // At once, and after the engine began.
    for begun in [false, true] {
        f.browser.navigate_active(&slow);
        assert_eq!(f.active().uri(), slow);
        assert!(view.web.is_loading() && !view.begun.get());
        assert!(wait_until(WAIT, || view.begun.get() || !begun));
        // The page on the screen is still the first one: its address
        // returns.
        f.browser.command("reload");
        f.at(&first, "Page first");
    }
    assert!(!f.history_urls().contains(&slow));
    assert_eq!(f.browser.history.recent(100).unwrap().len(), 1);

    // It is a page like before: its scripts still change its address and
    // its title, and Reload loads it.
    evaluated(
        &view.web,
        "history.pushState({}, '', '/page/part'); document.title = 'Part'; ''",
    );
    f.at(&format!("{}/page/part", server.base), "Part");
    let asked = server.requests_for("/page/part").len();
    f.browser.command("reload");
    assert!(wait_until(WAIT, || server.requests_for("/page/part").len() > asked));
    f.at(&format!("{}/page/part", server.base), "Page part");

    gate.open();
    f.load(&slow, "Slow one");
}

/// The engine names the address the person asked for as soon as the load
/// begins, while the page before is still there and its scripts run.
#[gtk4::test]
fn a_question_belongs_to_the_page_that_asks_and_not_to_where_it_goes() {
    let f = Fixture::new();
    let gate = Gate::default();
    let (page_site, trusted) = (site(&gate), site(&gate));
    f.browser
        .set_site_permission(&trusted.base, Permission::Location, Some(true));
    let tab = f.load(&format!("{}/page/asks", page_site.base), "Page asks");
    let view = tab.view().unwrap();
    let decision = |origin: &str| {
        let sites = f.browser.sites.borrow();
        sites.decision(origin, Permission::Location)
    };
    let ask = "navigator.geolocation.getCurrentPosition(() => {}, () => {}); ''";

    // The person is on the way to a site that may know the location.
    let slow = format!("{}/slow/map", trusted.base);
    f.browser.navigate_active(&slow);
    // Until the engine began: that withdraws an open question.
    assert!(wait_until(WAIT, || !view.arrived.get()));
    assert_eq!(view.web.uri().as_deref(), Some(slow.as_str()));
    evaluated(&view.web, ask);
    assert!(
        wait_until(WAIT, || view.permissions.revealer.reveals_child()),
        "the page used the answer given to another site"
    );
    view.permissions.answer(false);
    assert_eq!(decision(&page_site.base), Some(false));
    assert_eq!(decision(&trusted.base), Some(true));

    // The same after a load was stopped, on a new page: the engine keeps
    // an answer for as long as the page lives.
    f.browser
        .set_site_permission(&page_site.base, Permission::Location, None);
    let again = format!("{}/page/again", page_site.base);
    f.load(&again, "Page again");
    f.browser.navigate_active(&slow);
    assert!(wait_until(WAIT, || !view.arrived.get()));
    f.browser.command("reload");
    f.at(&again, "Page again");
    evaluated(&view.web, ask);
    assert!(
        wait_until(WAIT, || view.permissions.revealer.reveals_child()),
        "the page used the answer given to another site"
    );

    // The question goes away with the page.
    gate.open();
    f.load(&slow, "Slow map");
    assert!(!view.permissions.revealer.reveals_child());
    assert_eq!(decision(&page_site.base), None);
}

#[gtk4::test]
fn the_keyboard_moves_between_the_address_bar_and_the_page() {
    let f = Fixture::new();
    let server = site(&Gate::default());
    let uri = format!("{}/page/one", server.base);
    f.load(&uri, "Page one");
    assert!(f.page_has_focus());

    // Ctrl+L selects the whole address, so that typing replaces it.
    f.browser.command("focus_omnibar");
    assert!(f.address_has_focus());
    let whole = Some((0, i32::try_from(uri.len()).unwrap()));
    assert_eq!(f.entry().selection_bounds(), whole);

    // Escape gives the address back and does not reach the page.
    f.entry().set_text("half an addre");
    let keys = f
        .entry()
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(|controller| controller.ok()?.downcast::<gtk4::EventControllerKey>().ok())
        .collect::<Vec<_>>();
    let escape = glib::translate::IntoGlib::into_glib(gtk4::gdk::Key::Escape);
    let taken = keys.iter().any(|keys| {
        keys.emit_by_name::<bool>(
            "key-pressed",
            &[&escape, &0u32, &gtk4::gdk::ModifierType::empty()],
        )
    });
    assert!(taken);
    assert_eq!(f.entry().text(), uri);
    assert_eq!(f.active().uri(), uri);

    // Enter opens the address and gives the keyboard to its page.
    let next = format!("{}/page/two", server.base);
    f.type_address(&next);
    assert!(f.page_has_focus());
    f.at(&next, "Page two");
}
