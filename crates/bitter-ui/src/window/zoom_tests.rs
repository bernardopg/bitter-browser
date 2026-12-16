//! A page that replaces another in the same tab starts at the zoom of the
//! page before. It takes its own site's saved zoom only when the browser
//! hears that it committed, and by then the engine has already started to
//! parse it. This module measures that limit of the engine (see *Engine
//! limits* in `BACKLOG.md`) and the ways around it that were tried. It is
//! a measurement, not a check; run it with
//!
//! ```sh
//! scripts/headless-session.sh -- cargo test -p bitter-ui --locked \
//!   window::zoom_tests -- --ignored --nocapture
//! ```
//!
//! Page A (no saved zoom, so 100%) opens page B, whose host has a saved
//! zoom of 150%. B's first script reads `innerWidth` before anything else
//! runs; A reports every animation frame and `resize` event that sees
//! another width. The two pages are on two sites (`127.0.0.1` and
//! `localhost`), so the engine moves B to a new web process, or on two
//! hosts of one site (`a.example.test` and `b.example.test`, reached
//! through a loopback server acting as the proxy), so both stay in one.

use super::browser_tests::{Fixture, WAIT};
use super::*;
use crate::test_support::{Server, page, wait_until};

/// The zoom saved for B's host. A's host has none.
const SAVED: f64 = 1.5;

/// Once `watch()` runs, reports in its title every frame and `resize`
/// event that sees another width.
const A: &str = r#"<script>
function watch() {
  const settled = innerWidth;
  function frame() {
    if (innerWidth !== settled) document.title = "A frame " + innerWidth;
    requestAnimationFrame(frame);
  }
  addEventListener("resize", () => { document.title = "A resized " + innerWidth; });
  requestAnimationFrame(frame);
}
addEventListener("load", () => setTimeout(() => { document.title = "A"; }, 150));
</script>"#;

/// Puts in its title the width its first script saw, the width after it
/// loaded, and how many `resize` events it had.
const B: &str = r#"<script>
const first = innerWidth;
let resizes = 0;
addEventListener("resize", () => resizes++);
addEventListener("load", () => setTimeout(() => {
  document.title = `B ${first} ${innerWidth} ${resizes}`;
}, 200));
</script>"#;

/// When B's zoom is set.
#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    /// What the browser does: when the load commits.
    Commit,
    /// At the navigation policy, before the engine chooses B's process:
    /// B's zoom is set, the navigation is let go on, and A's is set back.
    Policy,
    /// At the response policy of B's document.
    Response,
}

#[derive(Debug, Default)]
struct Tally {
    /// B's first script saw A's zoom.
    early: usize,
    /// B still showed A's zoom half a second after it loaded, while the
    /// view reported B's.
    stuck: usize,
    /// A had a frame or a `resize` event at another width.
    outgoing: usize,
}

/// Sets the title of the page in `view` with `script` and waits for it.
fn title_from(view: &TabView, script: &str, prefix: &str) -> String {
    view.web
        .evaluate_javascript(script, None, None, gio::Cancellable::NONE, |_| {});
    assert!(wait_until(WAIT, || view
        .web
        .title()
        .is_some_and(|title| title.starts_with(prefix))));
    view.web.title().unwrap().to_string()
}

/// Waits until A shows at `reference` width, when given (A's own zoom
/// can come late too), starts A's watch and returns its width.
fn watch_a(view: &TabView, reference: Option<i64>) -> i64 {
    let mut width = 0;
    let mut probe = 0;
    assert!(
        wait_until(WAIT, || {
            probe += 1;
            let prefix = format!("width{probe} ");
            width = width_in(&title_from(
                view,
                &format!("document.title = '{prefix}' + innerWidth"),
                &prefix,
            ));
            reference.is_none_or(|reference| reference == width)
        }),
        "A stayed at {width}, not {reference:?}"
    );
    title_from(view, "watch(); document.title = 'watching'", "watching");
    width
}

fn width_in(title: &str) -> i64 {
    title.rsplit(' ').next().unwrap().parse().unwrap()
}

/// A window whose network goes through `server` when `same_site`, with
/// B's host's zoom saved.
fn fixture(server: &Server, same_site: bool) -> Fixture {
    let f = Fixture::new();
    let host = if same_site {
        let proxy = webkit6::NetworkProxySettings::new(Some(&server.base), &[]);
        f.browser
            .network
            .set_proxy_settings(webkit6::NetworkProxyMode::Custom, Some(&proxy));
        "b.example.test"
    } else {
        "localhost"
    };
    f.browser.zoom_levels.borrow_mut().set(host, SAVED).unwrap();
    f
}

fn addresses(server: &Server, same_site: bool, round: usize) -> (String, String) {
    if same_site {
        (
            format!("http://a.example.test/a?{round}"),
            format!("http://b.example.test/b?{round}"),
        )
    } else {
        let port = server.port();
        (
            format!("http://127.0.0.1:{port}/a?{round}"),
            format!("http://localhost:{port}/b?{round}"),
        )
    }
}

/// Sets B's zoom at the moment `when` names, besides the browser's own
/// setting at commit.
fn hook(view: &TabView, when: When) {
    view.web.connect_decide_policy(move |web, decision, kind| {
        use webkit6::PolicyDecisionType::*;
        let to_b = |uri: Option<glib::GString>| uri.is_some_and(|uri| uri.contains("/b?"));
        match (when, kind) {
            (When::Policy, NavigationAction) => {
                let Some(action) = decision
                    .downcast_ref::<webkit6::NavigationPolicyDecision>()
                    .and_then(|policy| policy.navigation_action())
                else {
                    return false;
                };
                if !to_b(action.request().and_then(|request| request.uri())) {
                    return false;
                }
                let before = web.zoom_level();
                web.set_zoom_level(SAVED);
                decision.use_();
                web.set_zoom_level(before);
                true
            }
            (When::Response, Response) => {
                if let Some(policy) = decision.downcast_ref::<webkit6::ResponsePolicyDecision>()
                    && policy.is_main_frame_main_resource()
                    && to_b(policy.request().and_then(|request| request.uri()))
                {
                    web.set_zoom_level(SAVED);
                }
                false
            }
            _ => false,
        }
    });
}

fn measure(same_site: bool, when: When, rounds: usize) -> Tally {
    let server = Server::start(|head| {
        if head.lines().next().is_some_and(|line| line.contains("/b?")) {
            page("loading B", &[], B)
        } else {
            page("loading A", &[], A)
        }
    });
    let f = fixture(&server, same_site);
    let mut tally = Tally::default();
    let mut hooked = false;
    // A's width at 100%, from the first round: the tab starts there.
    let mut reference = None;
    for round in 0..rounds {
        let (a, b) = addresses(&server, same_site, round);
        let tab = f.load(&a, "A");
        let view = tab.view().unwrap();
        if !hooked {
            hook(&view, when);
            hooked = true;
        }
        let a_width = watch_a(&view, reference);
        reference = Some(a_width);
        f.browser.navigate_active(&b);
        let mut outgoing = false;
        assert!(
            wait_until(WAIT, || {
                outgoing |= view.web.title().is_some_and(|title| {
                    title.starts_with("A frame") || title.starts_with("A resized")
                });
                tab.title().starts_with("B ")
            }),
            "{b} did not load: {}",
            tab.title()
        );
        let numbers: Vec<i64> = tab
            .title()
            .split(' ')
            .skip(1)
            .map(|n| n.parse().unwrap())
            .collect();
        let until = std::time::Instant::now() + Duration::from_millis(500);
        wait_until(WAIT, || std::time::Instant::now() > until);
        let late = width_in(&title_from(
            &view,
            "document.title = 'late ' + innerWidth",
            "late",
        ));
        let zoomed = (a_width as f64 / SAVED).round() as i64;
        tally.early += usize::from(numbers[0] == a_width);
        tally.stuck +=
            usize::from((late - zoomed).abs() > 1 && (view.web.zoom_level() - SAVED).abs() < 1e-6);
        tally.outgoing += usize::from(outgoing);
        eprintln!(
            "zoom: same site {same_site}, {when:?}, round {round}: A {a_width}, \
             B {numbers:?}, late {late}, outgoing {outgoing}"
        );
    }
    tally
}

/// A's width before and after B answered `204 No Content`, which shows no
/// page, on one site.
fn width_after_no_content(when: When) -> (i64, i64) {
    let server = Server::start(|head| {
        if head.lines().next().is_some_and(|line| line.contains("/b?")) {
            b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
        } else {
            page("loading A", &[], A)
        }
    });
    let f = fixture(&server, true);
    let (a, b) = addresses(&server, true, 0);
    let tab = f.load(&a, "A");
    let view = tab.view().unwrap();
    hook(&view, when);
    let before = watch_a(&view, None);
    f.browser.navigate_active(&b);
    assert!(wait_until(WAIT, || !server
        .requests_for("http://b.example.test/b?0")
        .is_empty()));
    let until = std::time::Instant::now() + Duration::from_millis(800);
    wait_until(WAIT, || std::time::Instant::now() > until);
    assert_eq!(view.web.uri().as_deref(), Some(a.as_str()));
    let after = width_in(&title_from(
        &view,
        "document.title = 'after ' + innerWidth",
        "after",
    ));
    (before, after)
}

#[gtk4::test]
#[ignore = "a measurement of an engine limit, see BACKLOG.md"]
fn a_page_replacing_another_starts_at_the_zoom_of_the_page_before() {
    let rounds = std::env::var("ZOOM_ROUNDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(8);
    let mut report = Vec::new();
    for same_site in [false, true] {
        for when in [When::Commit, When::Policy, When::Response] {
            let tally = measure(same_site, when, rounds);
            report.push(format!(
                "same site {same_site:5}, {when:8?}, {rounds} rounds: {tally:?}"
            ));
        }
    }
    for when in [When::Commit, When::Response] {
        let (before, after) = width_after_no_content(when);
        report.push(format!(
            "204 after A, {when:?}: A {before} before, {after} after"
        ));
    }
    eprintln!("zoom measurement:\n{}", report.join("\n"));
}
