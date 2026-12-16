//! A site exception of content blocking ("allow ads on this site") holds
//! for the site a page is on, however the page was reached. A navigation
//! the page itself starts (a link, a script setting `location`) must get
//! the filters of the site it goes to, not those of the page it leaves.
//!
//! `127.0.0.1` and `localhost` are two sites on one loopback server. A
//! test list blocks images under `/ad-pixel` on every site where blocking
//! is on, and the server records which pages asked for theirs; another
//! hides elements, and the pages say which ones they hid.

use super::browser_tests::{Fixture, WAIT};
use super::*;
use crate::content_blocking::Status;
use crate::test_support::{Server, page, wait_until};

/// Asks for an image named after the page, `/ad-pixel-end.gif?QUERY` for
/// `/end?QUERY`, and puts `HOST done` in the title once loaded. Under
/// `/link/TARGET` and `/script/TARGET` it then goes to `TARGET`'s `/end`
/// on the same port, with the same query, by clicking a link or by
/// setting `location`.
const PAGE: &str = r#"<a id="go">next</a>
<script>
const pixel = new Image();
pixel.src = "/ad-pixel" + location.pathname.replaceAll("/", "-") + ".gif" + location.search;
addEventListener("load", () => {
  document.title = location.hostname + " done";
  const [, how, target] = location.pathname.split("/");
  if (!target) {
    return;
  }
  const next = `http://${target}:${location.port}/end${location.search}`;
  setTimeout(() => {
    if (how === "link") {
      const link = document.getElementById("go");
      link.href = next;
      link.click();
    } else {
      location.href = next;
    }
  }, 50);
});
</script>"#;

/// Opens `uri` in the active tab and waits until the page at `last` has
/// loaded. Each `uri` has a query of its own, so an earlier page cannot be
/// taken for this one.
fn open(f: &Fixture, uri: &str, last: &str) {
    f.browser.navigate_active(uri);
    let view = f.active().view().expect("a page");
    assert!(
        wait_until(WAIT, || view.web.uri().as_deref() == Some(last)
            && view
                .web
                .title()
                .is_some_and(|title| title.ends_with(" done"))
            && !view.web.is_loading()),
        "{uri} did not reach {last}: {:?} at {:?}",
        view.web.title(),
        view.web.uri()
    );
}

#[gtk4::test]
fn site_exceptions_follow_the_site_a_page_navigates_to() {
    let f = Fixture::new();
    f.browser
        .blocker
        .install_test_list("[Adblock Plus 2.0]\n/ad-pixel\n");
    assert!(
        wait_until(WAIT, || matches!(
            f.browser.blocker.status(),
            Status::Ready { lists, .. } if !lists.is_empty()
        )),
        "{:?}",
        f.browser.blocker.status()
    );
    let server = Server::start(|_| page("loading", &[], PAGE));
    let port = server.port();
    let mut count = 0;
    let mut at = |host: &str, path: &str| {
        count += 1;
        (format!("http://{host}:{port}{path}?{count}"), count)
    };
    // Whether a page asked for its image: its filters let it through.
    let asked = |image: String| !server.requests_for(&image).is_empty();
    let outcome = |allowed: bool| if allowed { "blocked" } else { "let through" };

    let mut wrong = Vec::new();
    for (unblocked, blocked) in [("127.0.0.1", "localhost"), ("localhost", "127.0.0.1")] {
        f.browser.set_unblocked(blocked, false);
        f.browser.set_unblocked(unblocked, true);
        // Opened by the browser, each site gets its own filters.
        for (host, allowed) in [(unblocked, true), (blocked, false)] {
            let (uri, count) = at(host, "/");
            open(&f, &uri, &uri);
            if asked(format!("/ad-pixel-.gif?{count}")) != allowed {
                let got = outcome(allowed);
                wrong.push(format!("{host} opened by the browser: the image was {got}"));
            }
        }
        // Reached from the other site by the page itself.
        for how in ["link", "script"] {
            for (from, to, allowed) in [(unblocked, blocked, false), (blocked, unblocked, true)] {
                let (uri, count) = at(from, &format!("/{how}/{to}"));
                open(&f, &uri, &format!("http://{to}:{port}/end?{count}"));
                if asked(format!("/ad-pixel-end.gif?{count}")) != allowed {
                    let got = outcome(allowed);
                    wrong.push(format!("{how} from {from} to {to}: the image was {got}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "wrong filters after a page navigation: {wrong:#?}"
    );
}

/// Two elements a test list hides: `.generic-ad` on every site and
/// `.local-ad` on `localhost` only. Once loaded, the title says which of
/// them the page hid, as `HOST hidden|shown hidden|shown done`. Under
/// `/link/TARGET` and `/script/TARGET` it then goes to `TARGET`'s `/end`,
/// as [`PAGE`] does.
const HIDING_PAGE: &str = r#"<div class="generic-ad">generic</div>
<div class="local-ad">local</div>
<a id="go">next</a>
<script>
addEventListener("load", () => {
  const state = (name) =>
    getComputedStyle(document.querySelector(name)).display === "none" ? "hidden" : "shown";
  document.title = `${location.hostname} ${state(".generic-ad")} ${state(".local-ad")} done`;
  const [, how, target] = location.pathname.split("/");
  if (!target) {
    return;
  }
  const next = `http://${target}:${location.port}/end${location.search}`;
  setTimeout(() => {
    if (how === "link") {
      const link = document.getElementById("go");
      link.href = next;
      link.click();
    } else {
      location.href = next;
    }
  }, 50);
});
</script>"#;

/// Waits until element hiding has the site exceptions just set.
fn hiding_ready(f: &Fixture) {
    let ready = Rc::new(Cell::new(false));
    let done = ready.clone();
    f.browser.blocker.when_hiding_ready(move || done.set(true));
    assert!(wait_until(WAIT, || ready.get()), "hiding was not compiled");
}

#[gtk4::test]
fn element_hiding_follows_the_site_a_page_navigates_to() {
    let f = Fixture::new();
    f.browser
        .blocker
        .install_test_list("[Adblock Plus 2.0]\n##.generic-ad\nlocalhost##.local-ad\n");
    assert!(
        wait_until(WAIT, || matches!(
            f.browser.blocker.status(),
            Status::Ready { lists, .. } if !lists.is_empty()
        )),
        "{:?}",
        f.browser.blocker.status()
    );
    let server = Server::start(|_| page("loading", &[], HIDING_PAGE));
    let port = server.port();
    let mut count = 0;
    let mut at = |host: &str, path: &str| {
        count += 1;
        (format!("http://{host}:{port}{path}?{count}"), count)
    };
    let view = || f.active().view().expect("a page");
    // What a page on `host` hides when blocking there is on or off.
    let expected = |host: &str, blocked: bool| {
        let hidden = |yes: bool| if yes { "hidden" } else { "shown" };
        format!(
            "{host} {} {} done",
            hidden(blocked),
            hidden(blocked && host == "localhost")
        )
    };

    let mut wrong = Vec::new();
    for (unblocked, blocked) in [("127.0.0.1", "localhost"), ("localhost", "127.0.0.1")] {
        f.browser.set_unblocked(blocked, false);
        f.browser.set_unblocked(unblocked, true);
        hiding_ready(&f);
        // Opened by the browser, each site gets its own hiding.
        for (host, on) in [(unblocked, false), (blocked, true)] {
            let (uri, _) = at(host, "/");
            open(&f, &uri, &uri);
            let title = view().web.title().unwrap_or_default().to_string();
            if title != expected(host, on) {
                wrong.push(format!("{host} opened by the browser: {title}"));
            }
        }
        // Reached from the other site by the page itself.
        for how in ["link", "script"] {
            for (from, to, on) in [(unblocked, blocked, true), (blocked, unblocked, false)] {
                let (uri, count) = at(from, &format!("/{how}/{to}"));
                let last = format!("http://{to}:{port}/end?{count}");
                open(&f, &uri, &last);
                let title = view().web.title().unwrap_or_default().to_string();
                if title != expected(to, on) {
                    wrong.push(format!("{how} from {from} to {to}: {title}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "wrong element hiding after a page navigation: {wrong:#?}"
    );
}
