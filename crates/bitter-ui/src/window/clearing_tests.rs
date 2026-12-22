//! What *Clear Browsing Data* leaves on disk (SEC-07.2).
use super::browser_tests::{Fixture, WAIT};
use super::*;
use crate::preferences::ClearRequest;
use crate::test_support::tls::{self, Leaf, TlsServer};
use crate::test_support::{page, response, settle, wait_until};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The site visited, over HTTPS so that it can ask for it always (HSTS).
const HOST: &str = "secure.example";
/// The site of a frame in its page.
const THIRD: &str = "third.example";
/// A site that is still open in a tab while its data is cleared: the engine
/// then keeps the directory of its storage, and the site's address in it.
const OPEN: &str = "open.example";
/// What the page stores, wherever it can.
const NAME: &str = "kept-by-the-page";
const STORED: &str = "Stored cookie, local-storage, session-storage, indexed-db, cache-storage, service-worker, devices";
const ICON: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><rect width='16' height='16' fill='red'/></svg>";
const LINKS: &str = "<link rel=icon href=/icon.svg><link rel=stylesheet href=/style.css>\
    <p>Stores its name</p><iframe src='https://third.example/frame'></iframe>";
const OPEN_PAGE: &str =
    "<link rel=stylesheet href=/style.css><script>localStorage.setItem('a', 'b')</script>";
const SCRIPT: &str = r#"<script>
const name = "kept-by-the-page";
const database = () => new Promise((done, failed) => {
  const request = indexedDB.open(name);
  request.onupgradeneeded = () => request.result.createObjectStore("names").put(name, name);
  request.onsuccess = () => { request.result.close(); done(); };
  request.onerror = () => failed(request.error);
});
window.onload = async () => {
  const stored = [];
  const keep = async (kind, run) => {
    try { await run(); stored.push(kind); } catch (error) { stored.push(kind + ":" + error); }
  };
  await keep("cookie", () => { document.cookie = `name=${name}; max-age=864000; path=/; secure`; });
  await keep("local-storage", () => localStorage.setItem("name", name));
  await keep("session-storage", () => sessionStorage.setItem("name", name));
  await keep("indexed-db", database);
  await keep("cache-storage", async () => (await caches.open(name)).put("/cached", new Response(name)));
  await keep("service-worker", async () => {
    await navigator.serviceWorker.register("/worker.js");
    await navigator.serviceWorker.ready;
  });
  await keep("devices", async () => { await navigator.mediaDevices.enumerateDevices(); });
  document.title = "Stored " + stored.join(", ");
};
</script>"#;

/// Every file below `root`, by its path from there.
fn files(root: &Path) -> BTreeMap<String, PathBuf> {
    let mut found = BTreeMap::new();
    let mut open = vec![root.to_owned()];
    while let Some(dir) = open.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                open.push(path);
            } else {
                found.insert(path.strip_prefix(root).unwrap().display().to_string(), path);
            }
        }
    }
    found
}

/// The files that hold `text`, in UTF-8 or UTF-16, or have it in their path.
fn naming(root: &Path, text: &str) -> Vec<String> {
    let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let holds = |content: &[u8], part: &[u8]| content.windows(part.len()).any(|at| at == part);
    files(root)
        .into_iter()
        .filter(|(name, path)| {
            let content = std::fs::read(path).unwrap_or_default();
            name.contains(text) || holds(&content, text.as_bytes()) || holds(&content, &wide)
        })
        .map(|(name, _)| name)
        .collect()
}

/// Where a visit to `HOST` leaves its name. The list of what a page loaded
/// (`SubResources`) comes last, 5 seconds after the load.
const STORES: [&str; 10] = [
    "cache/bitter-ui/CacheStorage/",
    "cache/bitter-ui/HSTS/",
    "cache/bitter-ui/WebKitCache/",
    "cache/bitter-ui/icondatabase/",
    "data/bitter-ui/cookies.sqlite",
    "data/bitter-ui/deviceidhashsalts/",
    "data/bitter-ui/itp/",
    "data/bitter-ui/serviceworkers/",
    "data/bitter-ui/storage/",
    "/SubResources/",
];

/// A response the engine may keep in its disk cache.
fn cached(content_type: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: max-age=86400\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// What the engine and the browser keep in a profile that names no site:
/// `docs/profile.md` lists them.
const KNOWN: [&str; 12] = [
    "cache/bitter-ui/CacheStorage/salt",
    "cache/bitter-ui/HSTS/hsts-storage.sqlite",
    "cache/bitter-ui/WebKitCache/",
    "cache/bitter-ui/content-filters/",
    "cache/bitter-ui/icondatabase/WebpageIcons.db",
    "cache/bitter-ui/profile.lock",
    "data/bitter-ui/cookies.sqlite",
    "data/bitter-ui/itp/observations.db",
    "data/bitter-ui/mediakeys/v1/salt",
    "data/bitter-ui/profile.lock",
    "data/bitter-ui/resourcemonitorthrottler/ResourceMonitorPersistence.db",
    "data/bitter-ui/storage/salt",
];

/// SEC-07.2: after everything was cleared, for all time and for a range
/// that holds the visit, no file of the profile names the site, the site of
/// a frame in it or what it stored, once the browser started again.
#[gtk4::test]
fn clearing_leaves_no_site_on_disk() {
    let Some(authority) =
        tls::authority_or_rerun("window::clearing_tests::clearing_leaves_no_site_on_disk")
    else {
        return;
    };
    let identity = authority.issue(&Leaf {
        names: &[
            "DNS:secure.example",
            "DNS:third.example",
            "DNS:open.example",
        ],
        ..Leaf::default()
    });
    let hour_ago = glib::real_time() / 1_000_000 - 3600;
    for since in [None, Some(hour_ago)] {
        let proxy = TlsServer::start(&identity, |request| match request.path() {
            "/worker.js" => response("text/javascript", &[], "onfetch = () => {};"),
            "/icon.svg" => cached("image/svg+xml", ICON),
            "/style.css" => cached("text/css", "p { color: red }"),
            "/frame" => page("Frame", &[], "<p>frame</p>"),
            "/open" => page("Open", &[], OPEN_PAGE),
            _ => page(
                "Loading",
                &["Strict-Transport-Security: max-age=31536000"],
                &format!("{LINKS}{SCRIPT}"),
            ),
        });
        let f = Fixture::new();
        let root = f.dir.clone();
        f.use_proxy(proxy.port(), false);
        f.browser
            .navigate_active(&format!("https://{HOST}/visited-page"));
        let tab = f.active();
        assert!(
            wait_until(WAIT, || tab.title().starts_with("Stored ")),
            "{}",
            tab.title()
        );
        assert_eq!(tab.title(), STORED);
        f.browser
            .new_tab(WorkspaceId::Main, &format!("https://{OPEN}/open"), true);
        let open = f.active();
        // Every store holds the site first: otherwise its absence below
        // would prove nothing. Some are written a moment after the load.
        let mut missing = Vec::new();
        let written = wait_until(WAIT, || {
            let (visited, open) = (naming(&root, HOST), naming(&root, OPEN));
            let holds =
                |found: &[String], store: &str| found.iter().any(|name| name.contains(store));
            missing = STORES
                .into_iter()
                .filter(|store| !holds(&visited, store))
                .chain(
                    ["/storage/", "/SubResources/"]
                        .into_iter()
                        .filter(|store| !holds(&open, store)),
                )
                .collect();
            missing.is_empty()
        });
        assert!(written, "never written: {missing:?}");
        assert!(!naming(&root, NAME).is_empty());
        assert_eq!(open.title(), "Open");

        // The first site is left, the other one stays open.
        let view = tab.view().unwrap();
        f.browser.navigate(&tab, &view, HOME_URI);
        assert!(wait_until(WAIT, || tab.uri() == HOME_URI && !view.web.is_loading()));
        let seen = Rc::new(RefCell::new(None));
        let outcome = seen.clone();
        f.browser.hooks().clear_data(
            ClearRequest {
                since,
                history: true,
                site_data: true,
                cache: true,
                downloads: true,
            },
            Box::new(move |result| *outcome.borrow_mut() = Some(result)),
        );
        assert!(wait_until(WAIT, || seen.borrow().is_some()));
        assert_eq!(seen.borrow_mut().take(), Some(Ok(())));

        f.browser.close(&open.id);
        // The engine's databases drop what was deleted when they close, and
        // the directory of a site's storage goes at the next start.
        let again = f.reopen();
        let mut left = Vec::new();
        let gone = wait_until(WAIT, || {
            left = [HOST, THIRD, OPEN, NAME]
                .into_iter()
                .flat_map(|text| naming(&root, text))
                .collect();
            left.is_empty()
        });
        assert!(gone, "since {since:?}: {left:#?}");
        let unknown: Vec<_> = files(&root)
            .into_keys()
            .filter(|name| {
                name.starts_with("cache/bitter-ui/") || name.starts_with("data/bitter-ui/")
            })
            .filter(|name| !KNOWN.iter().any(|known| name.starts_with(known)))
            .collect();
        assert!(unknown.is_empty(), "not in docs/profile.md: {unknown:#?}");
        drop(again);
        settle();
    }
}
