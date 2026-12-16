//! Per-tab GTK diagnostics. The full Web Inspector remains available on F12.
use super::*;
use crate::webview::agent_log::{AgentLog, ConsoleMessage, clip};
use serde_json::{Value, json};
use std::fmt::Write;

fn output() -> (gtk4::ScrolledWindow, gtk4::TextView) {
    let text = gtk4::TextView::builder()
        .editable(false)
        .monospace(true)
        .left_margin(12)
        .right_margin(12)
        .top_margin(10)
        .bottom_margin(10)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .build();
    let scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&text)
        .build();
    (scroll, text)
}

fn show(text: &gtk4::TextView, value: &str) {
    let buffer = text.buffer();
    if buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .as_str()
        != value
    {
        buffer.set_text(value);
    }
}

fn headers(list: &[(String, String)]) -> Vec<(&str, &str)> {
    list.iter()
        .map(|(key, value)| {
            (
                key.as_str(),
                if bitter_agent::protocol::secret_header(key) {
                    "[redacted]"
                } else {
                    value.as_str()
                },
            )
        })
        .collect()
}

fn network_rows(log: &AgentLog) -> Vec<Value> {
    log.network.list(false).0.iter().map(|entry|{
        let r=entry.borrow();
        json!({"id":r.id,"url":r.url,"method":r.method,"status":r.status,"mime":r.mime,"size":r.size,
        "started_ms":r.started_ms,"duration_ms":r.duration_ms,"error":r.error,"request_headers":headers(&r.request_headers),"response_headers":headers(&r.response_headers)})
    }).collect()
}

fn render(log: &AgentLog, network: bool, filter: &str, details: bool) -> String {
    let mut out = String::new();
    let filter = filter.to_lowercase();
    if network {
        let (rows, dropped) = log.network.list(false);
        let _ = writeln!(out, "{} requests  ·  {dropped} dropped", rows.len());
        let end = rows
            .iter()
            .map(|r| {
                let r = r.borrow();
                r.started_ms + r.duration_ms.unwrap_or(0)
            })
            .max()
            .unwrap_or(0);
        let start = rows.first().map_or(0, |r| r.borrow().started_ms);
        let scale = (end - start).max(1) as f64 / 22.;
        for row in rows {
            let r = row.borrow();
            let timing = r
                .duration_ms
                .map_or_else(|| "pending".into(), |n| format!("{n} ms"));
            let label = format!(
                "#{}  {}  {}  {}  {} B  {}  {} {}",
                r.id,
                r.method,
                r.status,
                timing,
                r.size,
                r.mime,
                r.url,
                r.error.as_deref().unwrap_or("")
            );
            if !label.to_lowercase().contains(&filter) {
                continue;
            }
            let waterfall = format!(
                "{}{}",
                " ".repeat(((r.started_ms - start) as f64 / scale) as usize),
                "━".repeat((r.duration_ms.unwrap_or(0) as f64 / scale).ceil().max(1.) as usize)
            );
            let _ = writeln!(out, "{waterfall:23} {label}");
            if details {
                for (section, pairs) in [
                    ("Request", &r.request_headers),
                    ("Response", &r.response_headers),
                ] {
                    let _ = writeln!(out, "  {section}");
                    for (name, value) in headers(pairs) {
                        let _ = writeln!(out, "    {name}: {value}");
                    }
                }
                if let Some(bytes) = &r.kept {
                    let preview =
                        std::str::from_utf8(bytes).map_or_else(|_| "[binary]".to_string(), clip);
                    let _ = writeln!(out, "  Body   {preview}\n");
                }
            }
            if out.len() > 512 * 1024 {
                out.push_str("Filter to narrow these results.");
                break;
            }
        }
    } else {
        let (rows, dropped) = log.console.list(false);
        let _ = writeln!(out, "{} messages  ·  {dropped} dropped", rows.len());
        let mut it = rows.iter().peekable();
        while let Some(msg) = it.next() {
            let mut count = 1;
            while it.peek() == Some(&msg) {
                count += 1;
                it.next();
            }
            let line = format!("{:5}  {}  {}", msg.level, msg.text, msg.source);
            if line.to_lowercase().contains(&filter) {
                let _ = writeln!(
                    out,
                    "{line}{}",
                    if count > 1 {
                        format!("  ×{count}")
                    } else {
                        String::new()
                    }
                );
            }
        }
    }
    out
}

fn log_panel(view: &Rc<TabView>, log: &Rc<AgentLog>, network: bool) -> gtk4::Box {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let filter = gtk4::SearchEntry::builder()
        .placeholder_text(if network {
            "Filter by method, status or URL"
        } else {
            "Filter by level, message or source"
        })
        .hexpand(true)
        .build();
    row.append(&filter);
    let details = gtk4::CheckButton::with_label("Details");
    if network {
        row.append(&details);
    }
    let (scroll, text) = output();
    for name in if network {
        &["Copy", "Copy HAR", "Clear"][..]
    } else {
        &["Copy", "Clear"][..]
    } {
        let button = gtk4::Button::with_label(name);
        let log = log.clone();
        let text = text.clone();
        let name = *name;
        button.connect_clicked(move |button| match name {
            "Clear" => {
                if network {
                    log.network.list(true);
                    log.sent.borrow_mut().clear();
                } else {
                    log.console.list(true);
                }
                show(&text, "");
            }
            "Copy HAR" => {
                let start = glib::DateTime::now_utc()
                    .unwrap()
                    .add_seconds(-log.created.elapsed().as_secs_f64())
                    .unwrap()
                    .format_iso8601()
                    .unwrap();
                let har =
                    bitter_agent::har::document(&json!({"requests":network_rows(&log)}), &start);
                button.clipboard().set_text(&har.to_string());
            }
            _ => {
                let b = text.buffer();
                button
                    .clipboard()
                    .set_text(&b.text(&b.start_iter(), &b.end_iter(), false));
            }
        });
        row.append(&button);
    }
    page.append(&row);
    page.append(&scroll);
    if !network {
        let input = gtk4::Entry::builder()
            .placeholder_text("Evaluate JavaScript in this tab   ↵")
            .build();
        let web = view.web.downgrade();
        let log = log.clone();
        let history = Rc::new(RefCell::new(VecDeque::<String>::new()));
        let keys = gtk4::EventControllerKey::new();
        let saved = history.clone();
        let pos = Rc::new(Cell::new(0usize));
        let index = pos.clone();
        keys.connect_key_pressed(move |controller, key, _, _| {
            let items = saved.borrow();
            match key {
                gtk4::gdk::Key::Up => index.set((index.get() + 1).min(items.len())),
                gtk4::gdk::Key::Down => index.set(index.get().saturating_sub(1)),
                _ => return glib::Propagation::Proceed,
            }
            if let Some(entry) = controller.widget().and_downcast::<gtk4::Entry>() {
                entry.set_text(
                    items
                        .get(items.len() - index.get())
                        .map_or("", String::as_str),
                );
                entry.set_position(-1);
            }
            glib::Propagation::Stop
        });
        input.add_controller(keys);
        input.connect_activate(move |entry| {
            let Some(web) = web.upgrade() else { return };
            let code = entry.text().to_string();
            if code.trim().is_empty() {
                return;
            }
            if history.borrow().len() >= 100 {
                history.borrow_mut().pop_front();
            }
            history.borrow_mut().push_back(code.clone());
            pos.set(0);
            entry.set_text("");
            let log = log.clone();
            log.console.push(ConsoleMessage {
                level: "›".into(),
                text: clip(&code),
                source: String::new(),
            });
            let editor = entry.downgrade();
            web.evaluate_javascript(&code, None, None, gio::Cancellable::NONE, move |result| {
                if editor.upgrade().is_none_or(|e| e.root().is_none()) {
                    return;
                }
                let (level, text) = match result {
                    Ok(value) if value.is_object() => (
                        "‹",
                        value
                            .to_json(2)
                            .unwrap_or_else(|| value.to_str())
                            .to_string(),
                    ),
                    Ok(value) => ("‹", value.to_str().to_string()),
                    Err(error) => ("error", error.to_string()),
                };
                log.console.push(ConsoleMessage {
                    level: level.into(),
                    text: clip(&text),
                    source: String::new(),
                });
            });
        });
        page.append(&input);
    }
    let log = log.clone();
    let weak = page.downgrade();
    glib::timeout_add_local(Duration::from_millis(300), move || {
        let Some(page) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if page.is_mapped() {
            show(
                &text,
                &render(&log, network, &filter.text(), details.is_active()),
            );
        }
        glib::ControlFlow::Continue
    });
    page
}

const INSPECT: &str = include_str!("inspect.js");

fn inspection_panel(view: &Rc<TabView>, panel: &'static str) -> gtk4::Box {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    let controls = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let selector = gtk4::Entry::builder()
        .placeholder_text("CSS selector")
        .text("body")
        .hexpand(true)
        .build();
    let area = gtk4::DropDown::from_strings(&["Local storage", "Session storage", "Cookies"]);
    let key = gtk4::Entry::builder()
        .placeholder_text(if panel == "Elements" {
            "CSS property"
        } else {
            "Key"
        })
        .hexpand(true)
        .build();
    let value = gtk4::Entry::builder()
        .placeholder_text("Value")
        .hexpand(true)
        .build();
    if panel == "Elements" {
        controls.append(&selector);
    }
    if panel == "Storage" {
        controls.append(&area);
    }
    if panel != "Performance" {
        controls.append(&key);
        controls.append(&value);
    }
    let (scroll, text) = output();
    let generation = Rc::new(Cell::new(0u64));
    let web = view.web.downgrade();
    let output = text.downgrade();
    let inspect = Rc::new(move |action: &str| {
        let (Some(web), Some(text)) = (web.upgrade(), output.upgrade()) else {
            return;
        };
        let args = json!({"panel":panel,"action":action,"selector":selector.text().as_str(),"key":key.text().as_str(),"value":value.text().as_str(),"area":match area.selected(){0=>"local",1=>"session",_=>"cookies"}});
        let script = format!("JSON.stringify(({INSPECT})({args}), null, 2)");
        let current = generation.get() + 1;
        generation.set(current);
        let latest = generation.clone();
        let uri = web.uri();
        let weak = web.downgrade();
        web.evaluate_javascript(
            &script,
            Some("bitter-inspection"),
            None,
            gio::Cancellable::NONE,
            move |reply| {
                if latest.get() != current || weak.upgrade().is_none_or(|w| w.uri() != uri) {
                    return;
                }
                match reply {
                    Ok(result) => show(&text, &result.to_str()),
                    Err(err) => show(&text, &err.to_string()),
                }
            },
        );
    });
    for (label, action) in [("Refresh", "read"), ("Set", "set"), ("Remove", "remove")] {
        if panel == "Performance" && action != "read" {
            continue;
        }
        let button = gtk4::Button::with_label(label);
        let run = inspect.clone();
        button.connect_clicked(move |_| run(action));
        controls.append(&button);
    }
    page.append(&controls);
    page.append(&scroll);
    page.connect_map(move |_| inspect("read"));
    let weak = text.downgrade();
    let handler = Cell::new(Some(view.web.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Started
            && let Some(text) = weak.upgrade()
        {
            show(&text, "Page changed. Refresh to inspect it.");
        }
    })));
    let web = view.web.downgrade();
    page.connect_destroy(move |_| {
        if let (Some(web), Some(id)) = (web.upgrade(), handler.take()) {
            web.disconnect(id);
        }
    });
    page
}

impl Browser {
    pub(super) fn show_panels(self: &Rc<Self>, view: &Rc<TabView>) {
        if let Some(window) = view.panels.borrow().as_ref() {
            window.present();
            return;
        }
        let log = self.start_diagnostics(view);
        Self::observe_current_page(view);
        let notebook = gtk4::Notebook::builder()
            .scrollable(true)
            .vexpand(true)
            .build();
        for (label, network) in [("Console", false), ("Network", true)] {
            let page = log_panel(view, &log, network);
            notebook.append_page(&page, Some(&gtk4::Label::new(Some(label))));
        }
        for label in ["Elements", "Storage", "Performance"] {
            notebook.append_page(
                &inspection_panel(view, label),
                Some(&gtk4::Label::new(Some(label))),
            );
        }
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        for set in [
            gtk4::Box::set_margin_top,
            gtk4::Box::set_margin_bottom,
            gtk4::Box::set_margin_start,
            gtk4::Box::set_margin_end,
        ] {
            set(&root, 10);
        }
        let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let location = gtk4::Label::builder()
            .hexpand(true)
            .xalign(0.)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .build();
        view.web
            .bind_property("uri", &location, "label")
            .sync_create()
            .build();
        bar.append(&location);
        let preserve = gtk4::CheckButton::with_label("Preserve log");
        bar.append(&preserve);
        let keep = preserve.downgrade();
        let observed = log.clone();
        let ordinary = view.agent.get().is_none();
        let handler = view.web.connect_load_changed(move |_, event| {
            if ordinary
                && event == webkit6::LoadEvent::Started
                && keep.upgrade().is_some_and(|p| !p.is_active())
            {
                observed.console.list(true);
                observed.network.list(true);
                observed.sent.borrow_mut().clear();
            }
        });
        let handler = Cell::new(Some(handler));
        let inspect = gtk4::Button::with_label("Web Inspector");
        let web = view.web.downgrade();
        inspect.connect_clicked(move |_| {
            if let Some(i) = web.upgrade().and_then(|web| web.inspector()) {
                i.show();
            }
        });
        bar.append(&inspect);
        root.append(&bar);
        root.append(&notebook);
        let window = gtk4::Window::builder()
            .title("Bitter DevTools")
            .default_width(960)
            .default_height(570)
            .child(&root)
            .build();
        let tab = Rc::downgrade(view);
        window.connect_close_request(move |_| {
            if let Some(view) = tab.upgrade() {
                if let Some(id) = handler.take() {
                    view.web.disconnect(id);
                }
                view.panels.take();
                if view.agent.get().is_none()
                    && let Some((log, script)) = view.diagnostics.get()
                {
                    view.recording.set(false);
                    view.content.remove_script(script);
                    log.console.list(true);
                    log.network.list(true);
                    log.sent.borrow_mut().clear();
                }
            }
            glib::Propagation::Proceed
        });
        view.panels.replace(Some(window.clone()));
        window.present();
    }
}

#[cfg(test)]
mod tests {
    use super::super::browser_tests::{Fixture, WAIT};
    use super::*;
    use crate::test_support::{Server, page, wait_until};

    fn screenshot(label: &str) {
        if let Ok(folder) = std::env::var("BITTER_PANEL_SHOTS") {
            let _ = wait_until(Duration::from_millis(400), || false);
            assert!(
                std::process::Command::new("import")
                    .args(["-window", "root", &format!("{folder}/{label}.png")])
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }

    #[gtk4::test]
    fn native_panels_follow_their_tab_and_stop_recording() {
        let f = Fixture::new();
        let site = Server::start(|head| {
            if head.starts_with("GET /data ") {
                crate::test_support::response(
                    "application/json",
                    &["X-Test: received", "Set-Cookie: hidden=secret"],
                    r#"{"answer":42}"#,
                )
            } else {
                page(
                    "Diagnostics",
                    &[],
                    r#"<button id="go">Go</button><script>for(let i=0;i<2;i++)console.warn("panel warning");fetch('/data').then(r=>r.json()).then(d=>console.info(d));</script>"#,
                )
            }
        });
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let window = view.panels.borrow().clone().unwrap();
        f.browser.command("diagnostics");
        assert_eq!(view.panels.borrow().as_ref(), Some(&window));
        let book = window
            .child()
            .unwrap()
            .last_child()
            .unwrap()
            .downcast::<gtk4::Notebook>()
            .unwrap();
        let log = &view.diagnostics.get().unwrap().0;
        f.load(&site.base, "Diagnostics");
        assert!(view.agent.get().is_none());
        assert!(wait_until(WAIT, || render(log, false, "", false).contains("answer")));
        assert!(render(log, false, "warn", false).contains("×2"));
        let input = book
            .nth_page(Some(0))
            .unwrap()
            .last_child()
            .unwrap()
            .downcast::<gtk4::Entry>()
            .unwrap();
        input.set_text("6 * 7");
        input.emit_activate();
        assert!(wait_until(WAIT, || log
            .console
            .list(false)
            .0
            .iter()
            .any(|m| m.level == "‹" && m.text == "42")));
        input.set_text("({ answer: 42 })");
        input.emit_activate();
        assert!(wait_until(WAIT, || log
            .console
            .list(false)
            .0
            .iter()
            .any(|m| m.level == "‹" && m.text.contains("answer"))));
        screenshot("console");
        book.set_current_page(Some(1));
        assert!(wait_until(WAIT, || render(log, true, "/data", true).contains("answer")));
        let details = render(log, true, "/data", true);
        assert!(
            details.contains("200")
                && details.contains("received")
                && !details.contains("hidden=secret"),
            "{details}"
        );
        assert!(network_rows(log).iter().any(|r| r["status"] == 200));
        let controls = book.nth_page(Some(1)).unwrap().first_child().unwrap();
        let filter = controls
            .first_child()
            .unwrap()
            .downcast::<gtk4::SearchEntry>()
            .unwrap();
        filter.set_text("/data");
        filter
            .next_sibling()
            .unwrap()
            .downcast::<gtk4::CheckButton>()
            .unwrap()
            .set_active(true);
        let clear = controls
            .last_child()
            .unwrap()
            .downcast::<gtk4::Button>()
            .unwrap();
        let copy = clear
            .prev_sibling()
            .unwrap()
            .downcast::<gtk4::Button>()
            .unwrap();
        copy.emit_clicked();
        let copied = Rc::new(RefCell::new(String::new()));
        let reply = copied.clone();
        copy.clipboard()
            .read_text_async(gio::Cancellable::NONE, move |s| {
                reply.replace(s.unwrap().unwrap().to_string());
            });
        assert!(wait_until(WAIT, || !copied.borrow().is_empty()));
        let har: Value = serde_json::from_str(&copied.borrow()).unwrap();
        assert_eq!(har["log"]["version"], "1.2");
        assert!(!copied.borrow().contains("hidden=secret"));
        screenshot("network");
        clear.emit_clicked();
        assert!(log.network.list(false).0.is_empty());
        for (i, label, expected) in [
            (2, "elements", "BUTTON"),
            (3, "storage", "local"),
            (4, "performance", "/data"),
        ] {
            book.set_current_page(Some(i));
            let page = book.nth_page(Some(i)).unwrap();
            let text = page
                .last_child()
                .unwrap()
                .downcast::<gtk4::ScrolledWindow>()
                .unwrap()
                .child()
                .unwrap()
                .downcast::<gtk4::TextView>()
                .unwrap();
            let read = || {
                let b = text.buffer();
                b.text(&b.start_iter(), &b.end_iter(), false).to_string()
            };
            assert!(wait_until(WAIT, || read().contains(expected)), "{}", read());
            if i != 4 {
                let row = page.first_child().unwrap();
                let key = row.first_child().unwrap().next_sibling().unwrap();
                let value = key.next_sibling().unwrap();
                key.downcast::<gtk4::Entry>().unwrap().set_text(if i == 2 {
                    "color"
                } else {
                    "sample"
                });
                value
                    .clone()
                    .downcast::<gtk4::Entry>()
                    .unwrap()
                    .set_text(if i == 2 { "red" } else { "measured" });
                let set = value.next_sibling().unwrap().next_sibling().unwrap();
                set.clone()
                    .downcast::<gtk4::Button>()
                    .unwrap()
                    .emit_clicked();
                let marker = if i == 2 { "rgb(255, 0, 0)" } else { "measured" };
                assert!(wait_until(WAIT, || read().contains(marker)), "{}", read());
                screenshot(label);
                set.next_sibling()
                    .unwrap()
                    .downcast::<gtk4::Button>()
                    .unwrap()
                    .emit_clicked();
                assert!(wait_until(WAIT, || !read().contains(marker)));
            } else {
                screenshot(label);
            }
        }
        window.close();
        assert!(!view.recording.get());
        assert!(log.console.list(false).0.is_empty());
        assert!(log.network.list(false).0.is_empty());
        f.load(&format!("{}/other", site.base), "Diagnostics");
        assert!(log.network.list(false).0.is_empty());
        f.browser.command("diagnostics");
        view.web.evaluate_javascript(
            "console.info('again')",
            None,
            None,
            gio::Cancellable::NONE,
            |_| {},
        );
        assert!(wait_until(WAIT, || render(log, false, "again", false)
            .contains("again")));
        let panel = view.panels.borrow().clone().unwrap();
        panel.close();
    }

    /// The memory of this process and of the engine's processes it
    /// started, in KiB: (browser, web, network, other).
    fn memory_kb() -> (u64, u64, u64, u64) {
        let own = std::process::id();
        let mut sums = (0, 0, 0, 0);
        for (pid, name, rss) in super::super::automation_capture::process_tree(own) {
            if pid == own {
                sums.0 += rss;
            } else if name.contains("WebProc") {
                sums.1 += rss;
            } else if name.contains("Network") {
                sums.2 += rss;
            } else {
                sums.3 += rss;
            }
        }
        sums
    }

    /// The median time of `run`, in milliseconds.
    fn median_ms(mut run: impl FnMut()) -> f64 {
        let mut times: Vec<f64> = (0..15)
            .map(|_| {
                let started = std::time::Instant::now();
                run();
                started.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    }

    /// DEV-03.1: what the panels cost an ordinary tab. A measurement, not
    /// a check: `scripts/devtools-bench.py` runs it once per scenario and
    /// run, each in a process of its own, and reports medians.
    /// `BITTER_DEVTOOLS_SCENARIO` is `closed-plain`, `open-plain`,
    /// `closed-flood` or `open-flood`; the result is appended as one JSON
    /// line to the file `BITTER_DEVTOOLS_REPORT` names.
    #[gtk4::test]
    #[ignore = "a measurement, run by scripts/devtools-bench.py"]
    fn devtools_cost() {
        let scenario =
            std::env::var("BITTER_DEVTOOLS_SCENARIO").unwrap_or_else(|_| "open-flood".into());
        let (open, flood) = match scenario.as_str() {
            "closed-plain" => (false, false),
            "open-plain" => (true, false),
            "closed-flood" => (false, true),
            "open-flood" => (true, true),
            other => panic!("unknown scenario {other}"),
        };
        // A page of an ordinary site, and the flood of the task.
        let (messages, requests) = if flood { (5000, 2000) } else { (20, 20) };
        let site = Server::start(move |head| {
            let path = head.split(' ').nth(1).unwrap_or("/");
            if let Some(number) = path.strip_prefix("/r/") {
                crate::test_support::response(
                    "application/json",
                    &[],
                    &format!(r#"{{"request":{number},"text":"{}"}}"#, "x".repeat(160)),
                )
            } else if path == "/blank" {
                page("blank", &[], "<p>blank</p>")
            } else {
                page(
                    "loading",
                    &[],
                    &format!(
                        "<p>measured</p><script>\
                         for (let i = 0; i < {messages}; i++)\
                           console.log(`message ${{i}} of the measurement`, {{ i, level: i % 7 }});\
                         (async () => {{\
                           for (let i = 0; i < {requests}; i += 50) {{\
                             const batch = [];\
                             for (let k = i; k < Math.min(i + 50, {requests}); k++)\
                               batch.push(fetch(`/r/${{k}}`).then((r) => r.text()));\
                             await Promise.all(batch);\
                           }}\
                           document.title = 'done';\
                         }})();</script>"
                    ),
                )
            }
        });
        let f = Fixture::new();
        // The web process exists and has settled before anything is
        // measured.
        f.load(&format!("{}/blank", site.base), "blank");
        let view = f.active().view().unwrap();
        assert!(
            view.agent.get().is_none(),
            "the tab must be an ordinary one"
        );
        wait_until(Duration::from_secs(2), || false);
        let before = memory_kb();
        if open {
            f.browser.command("diagnostics");
            assert!(view.panels.borrow().is_some());
            wait_until(Duration::from_millis(500), || false);
        }
        let opened = memory_kb();
        // The longest the main loop went without running a 10 ms timer.
        let stall = Rc::new(Cell::new((std::time::Instant::now(), 0.0f64)));
        let watch = stall.clone();
        let ticking = glib::timeout_add_local(Duration::from_millis(10), move || {
            let (last, longest) = watch.get();
            let gap = last.elapsed().as_secs_f64() * 1000.0;
            watch.set((std::time::Instant::now(), longest.max(gap)));
            glib::ControlFlow::Continue
        });
        let started = std::time::Instant::now();
        f.load(&site.base, "done");
        let load_ms = started.elapsed().as_secs_f64() * 1000.0;
        let load_stall_ms = stall.get().1;
        stall.set((std::time::Instant::now(), 0.0));
        // Two seconds with the console on screen: the panel refreshes
        // every 300 ms.
        wait_until(Duration::from_secs(2), || false);
        let settle_stall_ms = stall.get().1;
        ticking.remove();
        let after = memory_kb();
        let served = site.requests_for("/").len()
            + site
                .requests()
                .iter()
                .filter(|head| head.contains(" /r/"))
                .count();
        let mut result = json!({
            "scenario": scenario,
            "messages": messages,
            "requests": requests,
            "served": served,
            "load_ms": load_ms,
            "load_stall_ms": load_stall_ms,
            "settle_stall_ms": settle_stall_ms,
            "browser_kb": {"before": before.0, "opened": opened.0, "after": after.0},
            "web_kb": {"before": before.1, "opened": opened.1, "after": after.1},
            "network_kb": {"before": before.2, "opened": opened.2, "after": after.2},
            "other_kb": after.3,
            "webkit": format!(
                "{}.{}.{}",
                webkit6::functions::major_version(),
                webkit6::functions::minor_version(),
                webkit6::functions::micro_version()
            ),
        });
        if open {
            let log = view.diagnostics.get().unwrap().0.clone();
            let (console, console_dropped) = log.console.list(false);
            let (network, network_dropped) = log.network.list(false);
            let kept_body_bytes: usize = network
                .iter()
                .filter_map(|entry| entry.borrow().kept.as_ref().map(|kept| kept.len()))
                .sum();
            let text = gtk4::TextView::new();
            let first_show_ms = {
                let started = std::time::Instant::now();
                show(&text, &render(&log, false, "", false));
                started.elapsed().as_secs_f64() * 1000.0
            };
            result["kept"] = json!({
                "console": console.len(),
                "console_dropped": console_dropped,
                "network": network.len(),
                "network_dropped": network_dropped,
                "body_bytes": kept_body_bytes,
            });
            result["render_ms"] = json!({
                "console": median_ms(|| drop(render(&log, false, "", false))),
                "network": median_ms(|| drop(render(&log, true, "", false))),
                "network_details": median_ms(|| drop(render(&log, true, "", true))),
                "console_first_show": first_show_ms,
                "console_tick": median_ms(|| show(&text, &render(&log, false, "", false))),
            });
            let panel = view.panels.borrow().clone().unwrap();
            panel.close();
        }
        let report = std::env::var("BITTER_DEVTOOLS_REPORT")
            .expect("BITTER_DEVTOOLS_REPORT names the file for the result");
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(report)
            .unwrap();
        std::io::Write::write_all(&mut file, format!("{result}\n").as_bytes()).unwrap();
    }
}
