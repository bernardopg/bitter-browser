//! Shared helpers for tests that create GTK or WebKit objects.

use std::sync::{Mutex, MutexGuard, PoisonError};

static GTK_LOCK: Mutex<()> = Mutex::new(());

/// GTK, WebKit and the global GLib main context may not be used from two
/// test threads at once: the second acquire panics or WebKit aborts.
pub fn gtk_lock() -> MutexGuard<'static, ()> {
    GTK_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A guard for a second fixture of a test that already holds the lock:
/// tests run one at a time on the GTK thread, so this only has to exist.
pub fn gtk_relock() -> MutexGuard<'static, ()> {
    static NESTED: Mutex<()> = Mutex::new(());
    NESTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the test runs on a headless Wayland compositor
/// (`scripts/headless-session.sh --wayland`), and if so, says on the
/// test's output that the part named by `reason` is skipped. Weston's
/// headless backend has no seat, so the page sees no pointer and no
/// keyboard, and the browser's real input goes through the X Test
/// extension of an X11 display (TEST-02.2).
pub fn skipped_on_wayland(reason: &str) -> bool {
    use gtk4::prelude::*;
    let wayland = gtk4::gdk::Display::default()
        .is_some_and(|display| display.type_().name().starts_with("GdkWayland"));
    if wayland {
        eprintln!("skipped on Wayland: {reason}");
    }
    wayland
}

/// The warnings and critical messages logged through GLib while a
/// [`LogWatch`] is held; `None` when none is.
static WATCHED: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// Collects the GLib warnings and critical messages (GTK's among them)
/// logged while it is held. Every message still reaches GLib's default
/// writer, as without a watch.
///
/// GLib takes a log writer once per process, so the writer is installed
/// at the first watch and stays; it only collects while a watch is held,
/// and dropping the watch restores plain logging.
pub struct LogWatch(());

impl LogWatch {
    pub fn start() -> Self {
        use gtk4::glib;
        static INSTALLED: std::sync::Once = std::sync::Once::new();
        INSTALLED.call_once(|| {
            glib::log_set_writer_func(|level, fields| {
                if matches!(level, glib::LogLevel::Warning | glib::LogLevel::Critical) {
                    let field = |key: &str| {
                        fields
                            .iter()
                            .find(|field| field.key() == key)
                            .and_then(|field| field.value_str())
                            .unwrap_or_default()
                            .to_owned()
                    };
                    if let Some(seen) = WATCHED
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .as_mut()
                    {
                        seen.push(format!(
                            "{level:?} {}: {}",
                            field("GLIB_DOMAIN"),
                            field("MESSAGE")
                        ));
                    }
                }
                glib::log_writer_default(level, fields)
            });
        });
        *WATCHED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Vec::new());
        Self(())
    }

    /// The messages logged since the watch started.
    pub fn logged(&self) -> Vec<String> {
        WATCHED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_default()
    }
}

impl Drop for LogWatch {
    fn drop(&mut self) {
        *WATCHED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Runs pending main-context work, such as idle callbacks and signals.
pub fn settle() {
    let context = gtk4::glib::MainContext::default();
    while context.iteration(false) {}
}

/// Ends the web process of every page view in the open windows. A view
/// that outlives its test keeps its process: without this, a full test
/// run held more than 170 web processes and about 11 GB at once, and on
/// CI runners loads failed and cookies were lost (found on 2026-12-10).
pub fn end_web_processes() {
    use gtk4::prelude::*;
    use webkit6::prelude::*;
    fn walk(widget: &gtk4::Widget) {
        if let Some(web) = widget.downcast_ref::<webkit6::WebView>() {
            web.terminate_web_process();
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            walk(&current);
            child = current.next_sibling();
        }
    }
    for window in gtk4::Window::list_toplevels() {
        walk(&window);
    }
}

/// The start of the name of the directory where a test process puts the
/// web caches of its finished windows; the process ID follows, then a dot.
const PUT_AWAY: &str = "bitter-test-web-caches.";

/// Removes the directory of a test profile whose window is closed, all
/// but its web cache, the directory that holds WebKit's disk cache
/// (`WebKitCache`), which is moved out of the way and removed once the
/// test process has ended.
///
/// WebKit's network process watches a file (`WebKitCache/dump`) of the
/// disk cache of every persistent network session, and never stops
/// watching it, also after the session and its cache are gone
/// (`NetworkCache::Cache` connects a `GFileMonitor` and never disconnects
/// it; WebKitGTK 2.52 and 2.54). Removing or moving `WebKitCache` then
/// makes the network process call into the freed cache a few seconds later
/// and crash. The engine fails the loads in progress and the messages to
/// frames of other sites with it, so the test that runs at that moment
/// fails: on CI, frames that were held back or asked to click did not
/// answer (found on 2026-12-16). Moving the directory above it sends the
/// watch no event.
///
/// The caches are removed by the next test process that ends a profile,
/// once the process that moved them has ended, and its network process
/// with it.
pub fn remove_profile(dir: tempfile::TempDir) {
    static PLACE: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn caches(directory: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        if std::fs::symlink_metadata(directory.join("WebKitCache")).is_ok_and(|info| info.is_dir())
        {
            found.push(directory.to_owned());
            return;
        }
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                caches(&entry.path(), found);
            }
        }
    }
    let place = PLACE.get_or_init(|| {
        let temp = std::env::temp_dir();
        remove_caches_of_ended_runs(&temp);
        tempfile::Builder::new()
            .prefix(&format!("{PUT_AWAY}{}.", std::process::id()))
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(&temp)
            .ok()
            .map(tempfile::TempDir::keep)
    });
    let mut found = Vec::new();
    caches(dir.path(), &mut found);
    for cache in found {
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let moved = place
            .as_ref()
            .is_some_and(|place| std::fs::rename(&cache, place.join(next.to_string())).is_ok());
        if !moved {
            // Kept where it is, with the rest of the profile.
            let _ = dir.keep();
            return;
        }
    }
    drop(dir);
}

/// Removes the directories that [`remove_profile`] filled in test
/// processes that have ended.
fn remove_caches_of_ended_runs(temp: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(temp) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.strip_prefix(PUT_AWAY))
            .and_then(|rest| rest.split('.').next())
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        // SAFETY: geteuid has no arguments and returns the process's
        // effective user ID.
        let user = unsafe { libc::geteuid() };
        let ours = entry
            .metadata()
            .is_ok_and(|info| std::os::unix::fs::MetadataExt::uid(&info) == user);
        if ours && !std::path::Path::new(&format!("/proc/{pid}")).exists() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Iterates the main context until `done` holds or `timeout` passes.
pub fn wait_until(timeout: std::time::Duration, mut done: impl FnMut() -> bool) -> bool {
    let context = gtk4::glib::MainContext::default();
    let deadline = std::time::Instant::now() + timeout;
    while !done() {
        if std::time::Instant::now() > deadline {
            return false;
        }
        if !context.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    true
}

thread_local! {
    static APP: libadwaita::Application = {
        use gtk4::{gio, prelude::*};
        // Filter lists must not be downloaded during tests.
        // SAFETY: set once on the GTK test thread while the test lock is held.
        unsafe { std::env::set_var("BITTER_OFFLINE_FILTER_LISTS", "1") };
        let app = libadwaita::Application::builder()
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(gio::Cancellable::NONE).unwrap();
        app
    };
}

/// The registered application that test windows belong to. One process
/// registers a single application.
pub fn app() -> libadwaita::Application {
    APP.with(Clone::clone)
}

/// A loopback HTTP server for tests. Nothing it serves leaves the machine.
pub struct Server {
    /// `http://127.0.0.1:<port>`, without a trailing slash.
    pub base: String,
    port: u16,
    requests: std::sync::Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Answers every request with what `respond` returns for its head (the
    /// request line and headers).
    pub fn start(respond: impl Fn(&str) -> Vec<u8> + Send + Sync + 'static) -> Self {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = std::sync::Arc::new(Mutex::new(Vec::new()));
        let log = requests.clone();
        let respond = std::sync::Arc::new(respond);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let (log, respond) = (log.clone(), respond.clone());
                // One thread per connection: the engine opens several.
                std::thread::spawn(move || {
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") && head.len() < 16 * 1024 {
                        match stream.read(&mut byte) {
                            Ok(1) => head.push(byte[0]),
                            _ => return,
                        }
                    }
                    let mut head = String::from_utf8_lossy(&head).into_owned();
                    // The body, after the head: requests are logged and
                    // answered with it.
                    let length = header(&head, "content-length")
                        .and_then(|length| length.parse::<usize>().ok())
                        .unwrap_or(0)
                        .min(1024 * 1024);
                    let mut body = vec![0u8; length];
                    if stream.read_exact(&mut body).is_err() {
                        return;
                    }
                    head.push_str(&String::from_utf8_lossy(&body));
                    let response = respond(&head);
                    log.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(head);
                    let _ = stream.write_all(&response);
                });
            }
        });
        Self {
            base: format!("http://127.0.0.1:{port}"),
            port,
            requests,
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The heads of the requests answered so far, oldest first.
    pub fn requests(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The requests whose first line names `target`, such as `/page`.
    pub fn requests_for(&self, target: &str) -> Vec<String> {
        self.requests()
            .into_iter()
            .filter(|head| {
                head.lines()
                    .next()
                    .and_then(|line| line.split(' ').nth(1))
                    .is_some_and(|path| path == target)
            })
            .collect()
    }
}

/// The value of a request header, without regard to the case of its name.
pub fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// A complete `200 OK` response with extra header lines.
pub fn response(content_type: &str, extra_headers: &[&str], body: &str) -> Vec<u8> {
    let mut head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n",
        body.len()
    );
    for line in extra_headers {
        head.push_str(line);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    head.push_str(body);
    head.into_bytes()
}

/// An HTML page response with a title.
pub fn page(title: &str, extra_headers: &[&str], body: &str) -> Vec<u8> {
    response(
        "text/html; charset=utf-8",
        extra_headers,
        &format!("<!doctype html><title>{title}</title>{body}"),
    )
}

pub mod tls;
