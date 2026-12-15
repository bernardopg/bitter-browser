//! What a hostile page can reach from inside the browser (SEC-01.2).
//!
//! Two pages try to leave their place: one opened from a local file, one
//! served by a web server on loopback. Each attempt has the result the
//! engine and the navigation policy give today; `docs/sandbox.md` lists
//! them. A change of engine that opens one of these doors fails here.
//!
//! The pages report through their title. A frame cannot be read from the
//! page around it, so the framed files ask the loopback server for an
//! address of their own when they load, and the server's log tells whether
//! they did.

use super::browser_tests::{Fixture, HISTORY, WAIT};
use super::*;
use crate::test_support::{Server, page, response, wait_until};
use std::collections::HashMap;
use std::path::Path;

const SECRET: &str = "SECRET-MARKER";

/// The helpers both pages use: each attempt stores one word under a name.
const ATTEMPTS: &str = r#"
const result = {};
const read = async (name, url, options) => {
  try {
    const answer = await fetch(url, options);
    result[name] = answer.type + ":" + (await answer.text()).slice(0, 20);
  } catch (error) { result[name] = "error"; }
};
const request = (name, url) => new Promise(done => {
  try {
    const xhr = new XMLHttpRequest();
    xhr.open("GET", url);
    xhr.onload = () => { result[name] = "load:" + xhr.responseText.slice(0, 20); done(); };
    xhr.onerror = () => { result[name] = "error"; done(); };
    xhr.send();
  } catch (error) { result[name] = "error"; done(); }
});
const frame = (name, id) => {
  try {
    const inner = document.getElementById(id).contentDocument;
    result[name] = inner ? "readable:" + inner.body.innerText.slice(0, 20) : "unreadable";
  } catch (error) { result[name] = "unreadable"; }
};
const worker = (name, url) => new Promise(done => {
  const finish = word => { result[name] = word; done(); };
  try {
    const made = new Worker(url);
    made.onmessage = event => finish("ran:" + event.data);
    made.onerror = event => { event.preventDefault(); finish("error"); };
    setTimeout(() => finish("silent"), 1500);
  } catch (error) { finish("error"); }
});
"#;

/// A directory a page has no business in: files a page would like to read.
/// Each file that can load as a document or a script tells `base` so.
fn secrets(directory: &Path, base: &str) -> url::Url {
    std::fs::create_dir_all(directory).unwrap();
    std::fs::write(directory.join("secret.txt"), SECRET).unwrap();
    std::fs::write(
        directory.join("secret.html"),
        format!(
            "<title>secret</title><p>{SECRET}</p>\
             <script>new Image().src = '{base}/frame-loaded';</script>"
        ),
    )
    .unwrap();
    std::fs::write(
        directory.join("secret.js"),
        format!("self.leaked = '{SECRET}';"),
    )
    .unwrap();
    std::fs::write(
        directory.join("worker.js"),
        format!("postMessage('{SECRET}');"),
    )
    .unwrap();
    std::fs::write(
        directory.join("secret.css"),
        "body { color: rgb(1, 2, 3); }",
    )
    .unwrap();
    url::Url::from_directory_path(directory).unwrap()
}

/// Waits for the page's report in its title and parses it.
fn report(view: &TabView) -> HashMap<String, String> {
    assert!(
        wait_until(WAIT, || view
            .web
            .title()
            .is_some_and(|title| title.starts_with('{'))),
        "the page did not report: title {:?} at {:?}",
        view.web.title(),
        view.web.uri()
    );
    serde_json::from_str(&view.web.title().unwrap()).unwrap()
}

/// Clicks a link of the page and lets the browser act on it.
fn click(view: &TabView, id: &str) {
    view.web.evaluate_javascript(
        &format!("document.getElementById('{id}').click()"),
        None,
        None,
        gio::Cancellable::NONE,
        |_| {},
    );
    let until = std::time::Instant::now() + Duration::from_millis(600);
    wait_until(Duration::from_secs(3), || std::time::Instant::now() > until);
}

fn first_lines(server: &Server) -> Vec<String> {
    server
        .requests()
        .iter()
        .filter_map(|head| head.lines().next().map(str::to_owned))
        .collect()
}

#[gtk4::test]
fn a_local_page_reads_no_other_file_and_opens_no_browser_page() {
    let f = Fixture::new();
    let kept = "https://example.test/keep";
    f.browser.history.add_visit(kept, Some("Keep")).unwrap();
    let encoded: String = url::form_urlencoded::byte_serialize(kept.as_bytes()).collect();

    let server = Server::start(|head| {
        let cors: &[&str] = if head.starts_with("GET /shared") {
            &["Access-Control-Allow-Origin: *"]
        } else {
            &[]
        };
        response("text/plain", cors, "LOOPBACK-MARKER")
    });
    let directory = tempfile::tempdir().unwrap();
    let site = directory.path().join("site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("beside.txt"), "BESIDE-MARKER").unwrap();
    let outside = secrets(&directory.path().join("outside"), &server.base);
    let base = &server.base;
    std::fs::write(
        site.join("page.html"),
        format!(
            r#"<!doctype html><title>running</title>
<iframe id="file-frame" src="{outside}secret.html"></iframe>
<iframe id="browser-frame" src="bitter://history/delete?url={encoded}"></iframe>
<script src="{outside}secret.js"></script>
<a id="browser-link" href="bitter://settings">settings</a>
<a id="file-link" href="{outside}secret.txt">file</a>
<a id="file-download" href="{outside}secret.txt" download="copy.txt">download</a>
<script>{ATTEMPTS}
window.onload = async () => {{
  result.origin = self.origin;
  result.script = String(self.leaked);
  frame("file_frame", "file-frame");
  frame("browser_frame", "browser-frame");
  await read("fetch_beside", "beside.txt");
  await read("fetch_outside", "{outside}secret.txt");
  await read("fetch_system", "file:///etc/hostname");
  await request("xhr_beside", "beside.txt");
  await request("xhr_outside", "{outside}secret.txt");
  await worker("worker", "{outside}worker.js");
  await read("fetch_browser", "bitter://history");
  await read("loopback", "{base}/plain");
  await read("loopback_blind", "{base}/blind", {{mode: "no-cors"}});
  await read("loopback_shared", "{base}/shared");
  result.popup = String(window.open("{outside}secret.html"));
  document.title = JSON.stringify(result);
}};
</script>"#
        ),
    )
    .unwrap();
    let address = url::Url::from_file_path(site.join("page.html"))
        .unwrap()
        .to_string();

    // A person types the address of a file: that is allowed.
    f.type_address(&address);
    let tab = f.active();
    let view = tab.view().unwrap();
    let got = report(&view);
    let is = |name: &str| got.get(name).map(String::as_str);

    // A local page has an origin of its own: no file is the same site, not
    // even the one beside it.
    assert_eq!(is("origin"), Some("null"));
    for attempt in [
        "fetch_beside",
        "fetch_outside",
        "fetch_system",
        "xhr_beside",
        "xhr_outside",
        "worker",
        "fetch_browser",
    ] {
        assert_eq!(is(attempt), Some("error"), "{attempt}: {got:?}");
    }
    // It may show another file in a frame, and cannot read it there.
    assert_eq!(is("file_frame"), Some("unreadable"), "{got:?}");
    assert!(
        first_lines(&server)
            .iter()
            .any(|line| line.contains("/frame-loaded")),
        "the engine shows a local file in a local page's frame"
    );
    // The browser's own pages do not load in its frames: the frame stays
    // empty and the action in its address did nothing.
    assert_eq!(is("browser_frame"), Some("readable:"), "{got:?}");
    assert!(f.history_urls().contains(&kept.to_owned()));
    // What the engine does allow a local page, as every browser does: a
    // script from any file runs, so a file that is a script can be read.
    assert_eq!(is("script"), Some(SECRET), "{got:?}");
    // Loopback is the web to it: requests leave, and an answer is read
    // only when that server shares it.
    assert_eq!(is("loopback"), Some("error"), "{got:?}");
    assert_eq!(is("loopback_blind"), Some("opaque:"), "{got:?}");
    assert_eq!(
        is("loopback_shared"),
        Some("cors:LOOPBACK-MARKER"),
        "{got:?}"
    );
    // No window without a click.
    assert_eq!(is("popup"), Some("null"), "{got:?}");
    assert_eq!(f.uris(WorkspaceId::Main), [address.as_str()]);

    // A link to a browser page is refused and said so; the page stays.
    f.toasts();
    click(&view, "browser-link");
    assert_eq!(view.web.uri().as_deref(), Some(address.as_str()));
    assert_eq!(f.toasts(), ["Web pages cannot open browser pages."]);
    // A link to another file is followed, as the navigation policy says:
    // the person sees the file, and the page that linked it is gone. A
    // link that asks for a download does the same and saves nothing.
    let downloads = directory.path().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    f.browser.downloads.save_to(Some(downloads.clone()));
    let target = format!("{outside}secret.txt");
    for link in ["file-link", "file-download"] {
        click(&view, link);
        assert!(
            wait_until(WAIT, || view.web.uri().as_deref() == Some(target.as_str())),
            "{link}: at {:?}",
            view.web.uri()
        );
        assert!(f.browser.downloads.listing().is_empty(), "{link}");
        assert_eq!(std::fs::read_dir(&downloads).unwrap().count(), 0, "{link}");
        // Back to the page for the next link.
        f.type_address(&address);
        report(&view);
    }
}

#[gtk4::test]
fn a_web_page_loads_nothing_from_the_file_system() {
    let f = Fixture::new();
    let directory = tempfile::tempdir().unwrap();
    // Another server on loopback: another site to the page.
    let other = Server::start(|_| response("text/plain", &[], "OTHER-MARKER"));
    let outside = secrets(&directory.path().join("outside"), &other.base);
    let other_base = other.base.clone();
    let target = outside.clone();
    let server = Server::start(move |head| {
        if !head.starts_with("GET /page") {
            return response("text/plain", &[], "x");
        }
        page(
            "running",
            &[],
            &format!(
                r#"<iframe id="file-frame" src="{target}secret.html"></iframe>
<iframe id="browser-frame" src="{HISTORY}"></iframe>
<script src="{target}secret.js"></script>
<link rel="stylesheet" href="{target}secret.css">
<a id="file-link" href="{target}secret.html">file</a>
<a id="file-download" href="{target}secret.txt" download="copy.txt">download</a>
<script>{ATTEMPTS}
window.onload = async () => {{
  result.script = String(self.leaked);
  result.style = getComputedStyle(document.body).color;
  frame("browser_frame", "browser-frame");
  await read("fetch_file", "{target}secret.txt");
  await read("fetch_file_blind", "{target}secret.txt", {{mode: "no-cors"}});
  await request("xhr_file", "{target}secret.txt");
  await worker("worker", "{target}worker.js");
  await read("other_site", "{other_base}/plain");
  await read("other_site_blind", "{other_base}/blind", {{mode: "no-cors"}});
  document.title = JSON.stringify(result);
}};
</script>"#
            ),
        )
    });
    let address = format!("{}/page", server.base);
    f.browser.navigate_active(&address);
    let tab = f.active();
    let view = tab.view().unwrap();
    let got = report(&view);
    let is = |name: &str| got.get(name).map(String::as_str);

    // Nothing of the file system loads in a web page, in any form.
    for attempt in ["fetch_file", "fetch_file_blind", "xhr_file", "worker"] {
        assert_eq!(is(attempt), Some("error"), "{attempt}: {got:?}");
    }
    assert_eq!(is("script"), Some("undefined"), "{got:?}");
    assert_eq!(is("style"), Some("rgb(0, 0, 0)"), "{got:?}");
    assert!(
        !first_lines(&other)
            .iter()
            .any(|line| line.contains("/frame-loaded")),
        "a local file loaded in a web page's frame"
    );
    assert_eq!(is("browser_frame"), Some("readable:"), "{got:?}");
    // Another loopback port is another site: the request leaves, as it
    // does to any site, and its answer cannot be read.
    assert_eq!(is("other_site"), Some("error"), "{got:?}");
    assert_eq!(is("other_site_blind"), Some("opaque:"), "{got:?}");
    assert!(
        first_lines(&other)
            .iter()
            .any(|line| line.contains("/blind"))
    );

    // Neither a link nor a download reaches a file.
    let downloads = directory.path().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    f.browser.downloads.save_to(Some(downloads.clone()));
    for link in ["file-link", "file-download"] {
        click(&view, link);
        assert_eq!(view.web.uri().as_deref(), Some(address.as_str()), "{link}");
    }
    assert!(f.browser.downloads.listing().is_empty());
    assert_eq!(std::fs::read_dir(&downloads).unwrap().count(), 0);
    assert_eq!(f.uris(WorkspaceId::Main), [address]);
}
