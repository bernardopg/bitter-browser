//! HTTPS-only mode decides the upgrade before the request: a page asked
//! for over plain HTTP never reaches the network as one, whichever way it
//! was opened. Every test runs against a loopback proxy that answers both
//! `http:` and `https:` for `secure.example` and records every request,
//! under the disposable test authority of `scripts/test-authority.sh` (see
//! `tls_tests`). A test checks each way of opening a page and names, when
//! it fails, every way that let a plain request out.

use super::browser_tests::{BOOKMARKS, Fixture, HISTORY, WAIT};
use super::*;
use crate::test_support::tls::{self, Authority, Leaf, Request, TlsServer};
use crate::test_support::{header, page, wait_until};

fn authority(test: &str) -> Option<Authority> {
    tls::authority_or_rerun(&format!("window::https_only_tests::{test}"))
}

/// What a page of `secure.example` offers: links, a script, forms and a
/// pop-up, each to plain HTTP.
const LINKS: &str = r#"<a id=link href="http://secure.example/linked">link</a>
<a id=blank target=_blank href="http://secure.example/blank">new tab</a>
<button id=pop onclick="window.open('http://secure.example/popup')">pop-up</button>
<form id=get action="http://secure.example/got"><input name=q value=1></form>
<form id=post method=post action="http://secure.example/posted"><input name=q value=kept></form>"#;

/// A proxy for `secure.example` and `legacy.example`. Over HTTPS each path
/// is a page titled `Secure PATH`; `legacy.example` has no secure version
/// and sends HTTPS back to HTTP. Over plain HTTP each path is a page titled
/// `Plain PATH`.
fn proxy(authority: &Authority) -> TlsServer {
    let identity = authority.issue(&Leaf {
        names: &["DNS:secure.example", "DNS:legacy.example"],
        ..Leaf::default()
    });
    TlsServer::start(&identity, |request| {
        let path = request.path().to_owned();
        let host = header(&request.head, "Host").unwrap_or_default().to_owned();
        match (request.secure, host.as_str(), path.as_str()) {
            (true, "legacy.example", _) => {
                super::tls_tests::redirect(&format!("http://legacy.example{path}"))
            }
            (true, _, "/links") => page("Secure /links", &[], LINKS),
            (true, _, _) => page(&format!("Secure {path}"), &[], "<p>secure</p>"),
            (false, _, "/framed") => page(
                "Plain /framed",
                &[],
                r#"<iframe src="http://secure.example/in-frame"></iframe>"#,
            ),
            (false, _, _) => page(&format!("Plain {path}"), &[], "<p>plain</p>"),
        }
    })
}

/// The plain requests among `requests`, without icons.
fn plain(requests: &[Request]) -> Vec<String> {
    requests
        .iter()
        .filter(|request| !request.secure)
        .map(Request::line)
        .filter(|line| !line.contains("favicon"))
        .collect()
}

/// Opens a page with `open` and checks that the active tab shows the page
/// at `path` over HTTPS and that the proxy saw no plain request meanwhile.
/// Returns what went wrong, named `name`.
fn check(
    f: &Fixture,
    proxy: &TlsServer,
    name: &str,
    path: &str,
    open: impl FnOnce(),
) -> Option<String> {
    let before = proxy.requests().len();
    open();
    let title = format!("Secure {path}");
    let shown = wait_until(WAIT, || {
        let tab = f.active();
        tab.title() == title && tab.view().is_some_and(|view| !view.web.is_loading())
    });
    // A plain request sent after the secure page appeared counts too.
    settle_for(Duration::from_millis(300));
    let leaked = plain(&proxy.requests()[before..]);
    (!shown || !leaked.is_empty()).then(|| {
        format!(
            "{name}: shows {:?} at {:?}; plain requests {leaked:?}",
            f.active().title(),
            f.active().uri()
        )
    })
}

fn settle_for(time: Duration) {
    let until = std::time::Instant::now() + time;
    wait_until(time + Duration::from_secs(1), || {
        std::time::Instant::now() > until
    });
}

/// Runs a script in the active tab.
fn script(f: &Fixture, source: &str) {
    let view = f.active().view().unwrap();
    view.web
        .evaluate_javascript(source, None, None, gio::Cancellable::NONE, |_| {});
}

/// Runs one call of an automation client, as the control socket does.
fn automate(f: &Fixture, method: &str, params: serde_json::Value) {
    let call = bitter_agent::protocol::Call::parse(method, &params).unwrap();
    let params = params.to_string();
    let done = Rc::new(Cell::new(false));
    let (flag, browser) = (done.clone(), f.browser.clone());
    let method = method.to_owned();
    glib::spawn_future_local(async move {
        if let Err(error) = browser.automate(call).await {
            eprintln!("{method}: {error}");
        }
        flag.set(true);
    });
    assert!(wait_until(WAIT, || done.get()), "{params} did not answer");
}

/// Notes a failure when the active tab is not at `address`.
fn expect_address(f: &Fixture, failures: &mut Vec<String>, address: &str) {
    let shown = f.active().uri();
    if shown != address {
        failures.push(format!("{address}: the tab is at {shown}"));
    }
}

fn assert_none_failed(failures: Vec<String>) {
    assert!(
        failures.is_empty(),
        "plain requests left before the upgrade:\n{}",
        failures.join("\n")
    );
}

#[gtk4::test]
fn pages_the_browser_opens_are_upgraded_before_they_are_sent() {
    let Some(authority) = authority("pages_the_browser_opens_are_upgraded_before_they_are_sent")
    else {
        return;
    };
    let proxy = proxy(&authority);
    let f = Fixture::new();
    f.browser
        .history
        .add_visit("http://secure.example/suggested", Some("Suggested page"))
        .unwrap();
    f.browser
        .history
        .add_visit("http://secure.example/visited", Some("Visited page"))
        .unwrap();
    f.browser
        .bookmarks
        .add_bookmark("http://secure.example/bookmarked", Some("Bookmarked page"))
        .unwrap();
    let mut failures = Vec::new();

    // The mode is turned on and a page is typed at once: the load waits
    // for the mode's filter instead of going out over plain HTTP.
    f.use_proxy(proxy.port(), true);
    failures.extend(check(&f, &proxy, "typed address", "/typed", || {
        f.type_address("http://secure.example/typed");
    }));
    expect_address(&f, &mut failures, "https://secure.example/typed");
    // The engine upgrades the default port only; the browser takes over
    // for another one, after the engine refused the plain address.
    failures.extend(check(&f, &proxy, "address with a port", "/port", || {
        f.type_address("http://secure.example:8443/port");
    }));
    expect_address(&f, &mut failures, "https://secure.example:8443/port");

    failures.extend(check(&f, &proxy, "suggestion", "/suggested", || {
        let (_, list) = super::suggestions::tests::popover(&f);
        f.entry().set_text("Suggested page");
        assert!(wait_until(WAIT, || list.row_at_index(1).is_some()));
        list.row_at_index(1).unwrap().activate();
    }));

    for (name, list, address) in [
        ("bookmark", BOOKMARKS, "/bookmarked"),
        ("history", HISTORY, "/visited"),
    ] {
        f.browser.navigate_active(list);
        assert!(wait_until(WAIT, || f.active().uri() == list
            && !f.active().view().unwrap().web.is_loading()));
        failures.extend(check(&f, &proxy, name, address, || {
            script(
                &f,
                &format!(
                    "document.querySelector('a[href=\"http://secure.example{address}\"]').click()"
                ),
            );
        }));
    }

    failures.extend(check(&f, &proxy, "another application", "/shared", || {
        WidgetExt::activate_action(
            &f.window.window,
            "win.open_uri",
            Some(&"http://secure.example/shared".to_variant()),
        )
        .unwrap();
    }));

    failures.extend(check(&f, &proxy, "automation", "/automated", || {
        automate(
            &f,
            "page.navigate",
            serde_json::json!({ "url": "http://secure.example/automated" }),
        );
    }));
    assert_none_failed(failures);
}

#[gtk4::test]
fn pages_a_page_opens_are_upgraded_before_they_are_sent() {
    let Some(authority) = authority("pages_a_page_opens_are_upgraded_before_they_are_sent") else {
        return;
    };
    let proxy = proxy(&authority);
    let f = Fixture::new();
    f.use_proxy(proxy.port(), true);
    let mut failures = Vec::new();
    let links = || {
        f.load("https://secure.example/links", "Secure /links");
    };

    links();
    failures.extend(check(&f, &proxy, "link", "/linked", || {
        script(&f, "document.getElementById('link').click()");
    }));
    links();
    failures.extend(check(&f, &proxy, "script", "/scripted", || {
        script(&f, "location.href = 'http://secure.example/scripted'");
    }));
    // A page that was itself upgraded moves on to plain HTTP: this loaded
    // over plain HTTP when the mode acted after the load had started.
    failures.extend(check(&f, &proxy, "typed, then a script", "/first", || {
        f.type_address("http://secure.example/first");
    }));
    failures.extend(check(
        &f,
        &proxy,
        "script after an upgrade",
        "/again",
        || {
            script(&f, "location.href = 'http://secure.example/again'");
        },
    ));
    links();
    failures.extend(check(&f, &proxy, "form", "/got?q=1", || {
        script(&f, "document.getElementById('get').submit()");
    }));
    links();
    let before = proxy.requests().len();
    failures.extend(check(&f, &proxy, "form that posts", "/posted", || {
        script(&f, "document.getElementById('post').submit()");
    }));
    // What the form sends goes with it, over HTTPS.
    let posted: Vec<Request> = proxy.requests()[before..].to_vec();
    if !posted.iter().any(|request| {
        request.line() == "https POST /posted"
            && header(&request.head, "Content-Length") == Some("6")
    }) {
        failures.push(format!("form that posts: sent {posted:?}"));
    }

    // A person's click on a link to a new tab, and on a button that opens
    // a window: both become tabs, each with its own load.
    links();
    failures.extend(check(&f, &proxy, "link to a new tab", "/blank", || {
        automate(&f, "page.click", serde_json::json!({ "target": "#blank" }));
    }));
    links();
    failures.extend(check(&f, &proxy, "window.open", "/popup", || {
        automate(&f, "page.click", serde_json::json!({ "target": "#pop" }));
    }));
    assert_none_failed(failures);
}

#[gtk4::test]
fn back_forward_and_restored_tabs_are_upgraded_before_they_are_sent() {
    let Some(authority) =
        authority("back_forward_and_restored_tabs_are_upgraded_before_they_are_sent")
    else {
        return;
    };
    let proxy = proxy(&authority);
    let f = Fixture::new();
    // The engine shows a page it kept in memory without asking the network
    // at all; without that cache, Back and Forward ask for the page again.
    f.browser.web_settings.set_enable_page_cache(false);
    let mut failures = Vec::new();

    // Plain pages in the tab's history, from before the mode was on.
    f.use_proxy(proxy.port(), false);
    f.load("http://secure.example/one", "Plain /one");
    f.load("https://secure.example/two", "Secure /two");
    let tab = f.load("http://secure.example/three", "Plain /three");
    let view = tab.view().unwrap();
    view.web.go_back();
    assert!(wait_until(WAIT, || tab.title() == "Secure /two"
        && !view.web.is_loading()));
    f.use_proxy(proxy.port(), true);
    failures.extend(check(&f, &proxy, "back", "/one", || view.web.go_back()));
    failures.extend(check(&f, &proxy, "forward", "/two", || {
        view.web.go_forward();
    }));
    failures.extend(check(&f, &proxy, "forward again", "/three", || {
        view.web.go_forward();
    }));

    // A tab put away while it showed a plain page comes back with its
    // history, as a restored session does.
    f.use_proxy(proxy.port(), false);
    let tab = f.load("http://secure.example/restored", "Plain /restored");
    assert!(f.browser.new_tab(WorkspaceId::Main, HOME_URI, true));
    f.browser.unload_tab(&tab);
    assert!(wait_until(WAIT, || !tab.has_view()));
    f.use_proxy(proxy.port(), true);
    failures.extend(check(&f, &proxy, "restored tab", "/restored", || {
        f.browser.select_id(&tab.id);
    }));
    assert_none_failed(failures);
}

#[gtk4::test]
fn a_site_without_a_secure_version_is_opened_over_http_only_after_a_question() {
    let Some(authority) =
        authority("a_site_without_a_secure_version_is_opened_over_http_only_after_a_question")
    else {
        return;
    };
    let proxy = proxy(&authority);
    let f = Fixture::new();
    f.use_proxy(proxy.port(), true);
    let unavailable = |address: &str| {
        let before = proxy.requests().len();
        f.type_address(address);
        assert!(
            wait_until(WAIT, || f
                .problem()
                .is_some_and(|(title, _)| title == "Secure connection unavailable")),
            "{address}: {:?}",
            f.problem()
        );
        assert_eq!(f.active().uri(), address);
        assert_ne!(
            f.security_icon().as_deref(),
            Some(super::tls_tests::SECURE_ICON)
        );
        settle_for(Duration::from_millis(300));
        plain(&proxy.requests()[before..])
    };

    // The secure version fails (its certificate names other sites), or it
    // sends the browser back to HTTP: no plain request has left.
    assert_eq!(
        unavailable("http://nossl.example/page"),
        Vec::<String>::new()
    );
    assert_eq!(
        unavailable("http://legacy.example/old"),
        Vec::<String>::new()
    );
    assert!(
        proxy
            .requests()
            .iter()
            .any(|request| request.secure && request.line() == "https GET /old"),
        "the secure version was asked for first"
    );

    // Going on opens the plain page, and the site stays on HTTP for the
    // rest of the session.
    let before = proxy.requests().len();
    f.active().view().unwrap().choose_alternative();
    assert!(wait_until(WAIT, || f.active().title() == "Plain /old"));
    assert_eq!(f.active().uri(), "http://legacy.example/old");
    f.load("http://legacy.example/other", "Plain /other");
    assert_eq!(
        plain(&proxy.requests()[before..]),
        [
            "http GET http://legacy.example/old",
            "http GET http://legacy.example/other"
        ]
    );

    // Local names and addresses stay on HTTP, as before, and a frame is
    // the engine's: a local page's frame of a public site loads as it is.
    let before = proxy.requests().len();
    let port = proxy.port();
    for (address, title) in [
        ("http://printer.local/p".to_owned(), "Plain /p"),
        ("http://router/r".to_owned(), "Plain /r"),
        ("http://10.1.2.3/ten".to_owned(), "Plain /ten"),
        ("http://192.168.1.1/home".to_owned(), "Plain /home"),
        (format!("http://127.0.0.1:{port}/loop"), "Plain /loop"),
        ("http://[::1]/six".to_owned(), "Plain /six"),
        ("http://printer.local/framed".to_owned(), "Plain /framed"),
    ] {
        f.load(&address, title);
    }
    settle_for(Duration::from_millis(500));
    let mut sent = plain(&proxy.requests()[before..]);
    sent.sort();
    let mut expected = vec![
        "http GET http://10.1.2.3/ten".to_owned(),
        format!("http GET http://127.0.0.1:{port}/loop"),
        "http GET http://192.168.1.1/home".to_owned(),
        "http GET http://[::1]/six".to_owned(),
        "http GET http://printer.local/framed".to_owned(),
        "http GET http://printer.local/p".to_owned(),
        "http GET http://router/r".to_owned(),
        "http GET http://secure.example/in-frame".to_owned(),
    ];
    expected.sort();
    assert_eq!(sent, expected);
}
