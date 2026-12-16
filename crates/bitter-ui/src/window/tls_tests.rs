//! Secure connections against loopback TLS servers (SEC-04).
//!
//! Every test here runs in a private mount namespace whose only trust anchor
//! is a disposable authority made for the run (`scripts/test-authority.sh`);
//! outside it, a test runs itself again inside one. The servers listen on
//! loopback, and names such as `secure.example` reach them through a
//! loopback proxy, so nothing leaves the machine. What the engine does on
//! its own is recorded in `docs/navigation-policy.md#secure-connections`.

use super::browser_tests::{Fixture, WAIT};
use super::*;
use crate::test_support::tls::{self, Authority, Identity, Issuer, Leaf, TlsServer};
use crate::test_support::{Server, page, response, wait_until};
use std::collections::HashMap;

/// The authority, or `None` once the test ran again in a namespace that
/// trusts one.
fn authority(test: &str) -> Option<Authority> {
    tls::authority_or_rerun(&format!("window::tls_tests::{test}"))
}

pub(super) const SECURE_ICON: &str = "channel-secure-symbolic";
pub(super) const INSECURE_ICON: &str = "channel-insecure-symbolic";

impl Fixture {
    /// The icon at the start of the address bar.
    pub(super) fn security_icon(&self) -> Option<String> {
        self.entry()
            .primary_icon_name()
            .map(|name| name.to_string())
    }

    /// The problem page's title and description, while it is shown.
    pub(super) fn problem(&self) -> Option<(String, String)> {
        let view = self.active().view()?;
        Some((view.problem_title()?, view.problem_description()?))
    }

    pub(super) fn use_proxy(&self, port: u16, https_only: bool) {
        use bitter_core::config::{ManualProxy, ProxyMode};
        let preferences = Preferences {
            proxy: ProxyMode::Manual,
            https_only,
            ..Preferences::default()
        };
        let manual = ManualProxy::parse(&format!("http://127.0.0.1:{port}"), "").unwrap();
        self.browser
            .preferences
            .borrow_mut()
            .as_mut()
            .unwrap()
            .save_with_proxy(preferences, manual)
            .unwrap();
        self.browser.apply_preferences(preferences);
    }
}

/// A one-pixel GIF.
const PIXEL: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";

fn gif() -> Vec<u8> {
    let mut answer = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: image/gif\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        PIXEL.len()
    )
    .into_bytes();
    answer.extend_from_slice(PIXEL);
    answer
}

pub(super) fn redirect(location: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n"
    )
    .into_bytes()
}

#[gtk4::test]
fn a_certificate_from_the_test_authority_makes_a_secure_page() {
    let Some(authority) = authority("a_certificate_from_the_test_authority_makes_a_secure_page")
    else {
        return;
    };
    let server = TlsServer::start(&authority.issue(&Leaf::default()), |_| {
        page("Trusted", &[], "<p>trusted</p>")
    });
    let f = Fixture::new();
    let uri = format!("https://127.0.0.1:{}/trusted", server.port());
    let tab = f.load(&uri, "Trusted");
    let view = tab.view().unwrap();
    assert!(!view.certificate_failed.get());
    assert_eq!(f.security_icon().as_deref(), Some(SECURE_ICON));
    let (certificate, errors) = view.web.tls_info().expect("the page's certificate");
    assert!(errors.is_empty(), "{errors:?}");
    assert!(certificate.issuer().is_none(), "the server sends no chain");
    assert_eq!(server.lines(), ["https GET /trusted"]);
    assert!(f.history_urls().contains(&uri));
}

#[gtk4::test]
fn invalid_certificates_are_blocked_with_their_own_reason() {
    let Some(authority) = authority("invalid_certificates_are_blocked_with_their_own_reason")
    else {
        return;
    };
    let cases: [(&str, Leaf, &str); 5] = [
        (
            "expired",
            Leaf {
                valid: Some(("20200101000000Z", "20200102000000Z")),
                ..Leaf::default()
            },
            "The certificate has expired.",
        ),
        (
            "not-yet-valid",
            Leaf {
                valid: Some(("20400101000000Z", "20400102000000Z")),
                ..Leaf::default()
            },
            "The certificate is not valid yet.",
        ),
        (
            "wrong-host",
            Leaf {
                names: &["DNS:other.example"],
                ..Leaf::default()
            },
            "The certificate was issued for another site.",
        ),
        (
            "self-signed",
            Leaf {
                issuer: Issuer::SelfSigned,
                ..Leaf::default()
            },
            "The certificate is not from an authority this browser trusts.",
        ),
        (
            "unknown-issuer",
            Leaf {
                issuer: Issuer::Unknown,
                ..Leaf::default()
            },
            "The certificate is not from an authority this browser trusts.",
        ),
    ];
    for (name, leaf, reason) in &cases {
        let server = TlsServer::start(&authority.issue(leaf), |_| {
            page("Should not load", &[], "<p>no</p>")
        });
        let uri = format!("https://127.0.0.1:{}/{name}", server.port());
        // The engine sometimes reports a refused handshake as a cancelled
        // load instead (G_IO_ERROR_CANCELLED, WebKitGTK 2.54), and the
        // browser then shows its general problem page: mostly when the
        // same address is tried again in one network session, which is
        // why each attempt has a window of its own. Every attempt must be
        // refused before the site sees a request; one of three must show
        // the reason.
        let mut cancelled = 0;
        let shown = (0..3).any(|_| {
            let f = Fixture::new();
            f.browser.navigate_active(&uri);
            let tab = f.active();
            let view = tab.view().unwrap();
            assert!(
                wait_until(WAIT, || view.failed.get()
                    && tab.uri() == uri
                    && !view.web.is_loading()),
                "{name}: the page did not fail; title {:?}, problem {:?}, handshakes {:?}",
                tab.title(),
                f.problem(),
                server.handshakes()
            );
            assert!(
                server.requests().is_empty(),
                "{name}: the server saw a request"
            );
            assert!(
                !server.handshakes().is_empty() && server.handshakes().iter().all(Result::is_err),
                "{name}: {:?}",
                server.handshakes()
            );
            assert_eq!(f.entry().text(), uri, "{name}");
            assert_eq!(f.security_icon().as_deref(), Some(INSECURE_ICON), "{name}");
            assert!(
                f.history_is_empty(),
                "{name}: a refused page is not a visit"
            );
            let (title, description) = f.problem().expect("the problem page");
            if !view.certificate_failed.get() {
                cancelled += 1;
                eprintln!("{name}: the engine reported a cancelled load: {title}");
                return false;
            }
            assert_eq!(title, "Secure connection failed", "{name}");
            assert!(
                description.starts_with(reason),
                "{name}: {description:?} does not start with {reason:?}"
            );
            true
        });
        assert!(
            shown,
            "{name}: the engine reported {cancelled} cancelled loads"
        );
    }
}

#[gtk4::test]
fn revocation_is_not_checked_by_the_engine() {
    let Some(authority) = authority("revocation_is_not_checked_by_the_engine") else {
        return;
    };
    // A certificate that names where to ask whether it was revoked. The
    // engine never asks: the page loads and the server gets no question.
    let revocation = Server::start(|_| response("application/octet-stream", &[], ""));
    let crl = format!(
        "crlDistributionPoints=URI:http://127.0.0.1:{}/crl",
        revocation.port()
    );
    let ocsp = format!(
        "authorityInfoAccess=OCSP;URI:http://127.0.0.1:{}/ocsp",
        revocation.port()
    );
    let leaf = Leaf {
        extensions: &[&crl, &ocsp],
        ..Leaf::default()
    };
    let server = TlsServer::start(&authority.issue(&leaf), |_| {
        page("Revocable", &[], "<p>loaded</p>")
    });
    let f = Fixture::new();
    f.load(
        &format!("https://127.0.0.1:{}/", server.port()),
        "Revocable",
    );
    assert_eq!(f.security_icon().as_deref(), Some(SECURE_ICON));
    assert!(
        revocation.requests().is_empty(),
        "{:?}",
        revocation.requests()
    );
}

/// The secure page that asks for plain HTTP subresources of its own host:
/// each reports whether it loaded, and the page puts the report in its
/// title.
const MIXED_PAGE: &str = r#"<!doctype html><title>mixed</title>
<script>
const result = {};
const expected = ["script", "style", "image", "address-image", "loopback-image",
  "loopback-script", "frame", "fetch"];
const done = (name, word) => {
  if (name in result) return;
  result[name] = word;
  if (expected.every(key => key in result)) document.title = JSON.stringify(result);
};
setTimeout(() => { for (const key of expected) done(key, "silent"); }, 4000);
</script>
<link rel="stylesheet" href="http://secure.example/style.css"
  onload="done('style', getComputedStyle(document.body).color === 'rgb(1, 2, 3)' ? 'applied' : 'load')"
  onerror="done('style', 'error')">
<script src="http://secure.example/script.js" onload="done('script', window.scriptRan ? 'ran' : 'load')"
  onerror="done('script', 'error')"></script>
<img src="http://secure.example/image.gif" onload="done('image', 'load')" onerror="done('image', 'error')">
<img src="http://192.0.2.1/address.gif" onload="done('address-image', 'load')"
  onerror="done('address-image', 'error')">
<img src="http://127.0.0.1:PORT/loopback.gif" onload="done('loopback-image', 'load')"
  onerror="done('loopback-image', 'error')">
<script src="http://127.0.0.1:PORT/loopback.js" onload="done('loopback-script', 'load')"
  onerror="done('loopback-script', 'error')"></script>
<iframe src="http://secure.example/frame" onload="done('frame', 'load')"></iframe>
<form id="form" action="http://secure.example/form-target" method="get"><input name="q" value="1"></form>
<script>
fetch("http://secure.example/fetch").then(answer => answer.text())
  .then(text => done("fetch", "load:" + text), () => done("fetch", "error"));
</script>"#;

#[gtk4::test]
fn mixed_content_on_a_secure_page() {
    let Some(authority) = authority("mixed_content_on_a_secure_page") else {
        return;
    };
    let identity = authority.issue(&Leaf {
        names: &["DNS:secure.example"],
        ..Leaf::default()
    });
    let port = std::sync::Arc::new(std::sync::OnceLock::<u16>::new());
    let known = port.clone();
    let proxy = TlsServer::start(&identity, move |request| {
        match request.path().split('?').next().unwrap_or_default() {
            "/mixed" => response(
                "text/html; charset=utf-8",
                &[],
                &MIXED_PAGE.replace("PORT", &known.get().unwrap().to_string()),
            ),
            "/loopback.js" => response("text/javascript", &[], ""),
            "/style.css" => response("text/css", &[], "body { color: rgb(1, 2, 3); }"),
            "/script.js" => response("text/javascript", &[], "window.scriptRan = true;"),
            "/image.gif" | "/address.gif" | "/loopback.gif" => gif(),
            "/frame" => page("frame", &[], "<p>frame</p>"),
            "/fetch" => response("text/plain", &[], "fetched"),
            "/form-target" => page("Form target", &[], "<p>sent</p>"),
            _ => response("text/plain", &[], ""),
        }
    });
    port.set(proxy.port()).unwrap();
    let f = Fixture::new();
    f.use_proxy(proxy.port(), false);
    let tab = f.active();
    let view = tab.view().unwrap();
    let detected = Rc::new(RefCell::new(Vec::new()));
    let seen = detected.clone();
    view.web
        .connect_insecure_content_detected(move |_, event| seen.borrow_mut().push(event));

    f.browser.navigate_active("https://secure.example/mixed");
    assert!(
        wait_until(WAIT, || view
            .web
            .title()
            .is_some_and(|title| title.starts_with('{'))),
        "the page did not report: {:?}",
        view.web.title()
    );
    let report: HashMap<String, String> = serde_json::from_str(&view.web.title().unwrap()).unwrap();
    settle_for(Duration::from_millis(500));
    let word = |name: &str| report.get(name).map(String::as_str);
    // Blocked before any request: scripts, style sheets, frames and
    // `fetch` from the page's own host, a script from loopback, and an
    // image from an IP address (which the engine does not upgrade).
    assert_eq!(word("script"), Some("error"), "{report:?}");
    assert_eq!(word("style"), Some("error"), "{report:?}");
    assert_eq!(word("fetch"), Some("error"), "{report:?}");
    assert_eq!(word("loopback-script"), Some("error"), "{report:?}");
    assert_eq!(word("address-image"), Some("error"), "{report:?}");
    // An image from the page's own host is asked for over HTTPS instead;
    // one from loopback, which counts as secure, loads over plain HTTP.
    assert_eq!(word("image"), Some("load"), "{report:?}");
    assert_eq!(word("loopback-image"), Some("load"), "{report:?}");
    let mut lines = proxy.lines();
    lines.sort();
    let loopback = format!("http GET http://127.0.0.1:{}/loopback.gif", proxy.port());
    assert_eq!(
        lines,
        [
            loopback.as_str(),
            "https GET /image.gif",
            "https GET /mixed"
        ],
        "{report:?}"
    );
    // Nothing insecure was shown, and the engine reports nothing.
    assert!(detected.borrow().is_empty(), "{:?}", detected.borrow());
    assert_eq!(f.security_icon().as_deref(), Some(SECURE_ICON));

    // A form that sends to plain HTTP is sent without a question, and the
    // address bar then says the connection is not secure.
    view.web.evaluate_javascript(
        "document.getElementById('form').submit()",
        None,
        None,
        gio::Cancellable::NONE,
        |_| {},
    );
    assert!(wait_until(WAIT, || tab.title() == "Form target"
        && !view.web.is_loading()));
    assert_eq!(tab.uri(), "http://secure.example/form-target?q=1");
    assert_eq!(f.security_icon().as_deref(), Some(INSECURE_ICON));
    assert_eq!(
        proxy.lines().last().map(String::as_str),
        Some("http GET http://secure.example/form-target?q=1")
    );
}

fn settle_for(time: Duration) {
    let until = std::time::Instant::now() + time;
    wait_until(time + Duration::from_secs(1), || {
        std::time::Instant::now() > until
    });
}

#[gtk4::test]
fn a_secure_page_that_redirects_to_plain_http() {
    let Some(authority) = authority("a_secure_page_that_redirects_to_plain_http") else {
        return;
    };
    let identity: Identity = authority.issue(&Leaf {
        names: &["DNS:secure.example"],
        ..Leaf::default()
    });
    // A proxy: `CONNECT` and TLS for `https:`, plain requests for `http:`.
    let proxy = TlsServer::start(&identity, |request| {
        match (request.secure, request.path()) {
            (true, "/start") => redirect("http://secure.example/upgradable"),
            (true, "/start-insecure-only") => redirect("http://secure.example/insecure-only"),
            (true, "/upgradable") => page("Upgraded", &[], "<p>secure</p>"),
            (true, "/insecure-only") => redirect("http://secure.example/insecure-only"),
            (false, "/upgradable") => page("Plain upgradable", &[], "<p>plain</p>"),
            (false, "/insecure-only") => page("Plain only", &[], "<p>plain</p>"),
            _ => response("text/plain", &[], ""),
        }
    });
    let f = Fixture::new();

    // HTTPS-only mode off: the redirect is followed to plain HTTP, and the
    // address bar says the connection is not secure.
    f.use_proxy(proxy.port(), false);
    let tab = f.load("https://secure.example/start", "Plain upgradable");
    assert_eq!(tab.uri(), "http://secure.example/upgradable");
    assert_eq!(f.security_icon().as_deref(), Some(INSECURE_ICON));
    assert_eq!(
        proxy.lines(),
        [
            "https GET /start",
            "http GET http://secure.example/upgradable"
        ]
    );

    // HTTPS-only mode on: the plain address is asked for over HTTPS.
    f.use_proxy(proxy.port(), true);
    let before = proxy.lines().len();
    let tab = f.load("https://secure.example/start", "Upgraded");
    assert_eq!(tab.uri(), "https://secure.example/upgradable");
    assert_eq!(f.security_icon().as_deref(), Some(SECURE_ICON));
    // The plain request never leaves: the redirect is replaced before it.
    assert_eq!(
        proxy.lines()[before..],
        ["https GET /start", "https GET /upgradable"]
    );

    // A site that sends HTTPS back to HTTP again has no secure version:
    // the browser asks before opening it.
    let before = proxy.lines().len();
    f.browser
        .navigate_active("https://secure.example/start-insecure-only");
    let view = tab.view().unwrap();
    assert!(wait_until(WAIT, || f.problem().is_some_and(
        |(title, _)| title == "Secure connection unavailable"
    )));
    assert_eq!(tab.uri(), "http://secure.example/insecure-only");
    assert!(view.failed.get());
    assert_ne!(f.security_icon().as_deref(), Some(SECURE_ICON));
    // No plain request has left. Each redirect back to HTTP is upgraded
    // again before it leaves, so the engine asks for the HTTPS address
    // again until the browser sees the redirect and stops the load; how
    // many times depends on timing (up to three on a CI runner, 2026-12-16).
    // What holds: every request is HTTPS, and the loop ends well before
    // the engine's own redirect limit (20).
    settle_for(Duration::from_millis(300));
    let lines = proxy.lines()[before..].to_vec();
    assert!(
        lines.starts_with(&["https GET /start-insecure-only".to_owned()])
            && (2..=10).contains(&lines.len())
            && lines[1..]
                .iter()
                .all(|line| line == "https GET /insecure-only"),
        "{lines:?}"
    );
}
