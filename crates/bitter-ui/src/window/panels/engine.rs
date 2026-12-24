//! Local-project debugging only. The inspector has no authentication, so
//! only a disposable browser inside a new network namespace may start it.
use super::*;
use crate::i18n::tr;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    time::Duration,
};
use webkit6::soup;

const LAUNCH: &str = r#"ip link set lo up
exec setpriv --ambient-caps=-all --inh-caps=-all python3 -I -c "$@""#;

fn launch(button: &gtk4::Button) {
    let parent = button.root().and_downcast::<gtk4::Window>();
    let weak = button.downgrade();
    let filter = gtk4::FileFilter::new();
    filter.add_mime_type("text/html");
    let filters = gio::ListStore::new::<gtk4::FileFilter>();
    filters.append(&filter);
    gtk4::FileDialog::builder()
        .title(tr("Choose a trusted local HTML project"))
        .filters(&filters)
        .build()
        .open(parent.as_ref(), gio::Cancellable::NONE, move |reply| {
            let Some(path) = reply.ok().and_then(|f| f.path()) else {
                return;
            };
            let Ok(binary) = std::env::current_exe() else {
                return;
            };
            let script = include_str!("session.py");
            let lang = crate::i18n::LANGUAGES[crate::i18n::selected()];
            let (tx, rx) = futures_channel::oneshot::channel();
            std::thread::spawn(move || {
                let status = std::process::Command::new("unshare")
                    .args([
                        "--map-current-user",
                        "--net",
                        "--keep-caps",
                        "sh",
                        "-ec",
                        LAUNCH,
                        "sh",
                        script,
                    ])
                    .arg(binary)
                    .arg(path)
                    .arg(lang)
                    .status();
                let _ = tx.send(status.is_ok_and(|s| s.success()));
            });
            glib::spawn_future_local(async move {
                if rx.await != Ok(true)
                    && let Some(b) = weak.upgrade()
                {
                    b.set_label(tr("Could not run isolated debugger · Retry"));
                }
            });
        });
}

struct Script {
    id: String,
    url: String,
    start: u64,
}
enum Pending {
    Source(String),
    Add(String),
    Remove(String),
    Other,
}
#[derive(Default)]
struct Link {
    socket: Option<soup::WebsocketConnection>,
    target: String,
    serial: u64,
    recording: u64,
    pending: BTreeMap<u64, Pending>,
    points: BTreeMap<String, String>,
    sources: Vec<Script>,
    code: String,
    frames: String,
    location: Option<(String, u64)>,
    profile: profile::Profile,
}
impl Drop for Link {
    fn drop(&mut self) {
        if let Some(ws) = &self.socket
            && ws.state() == soup::WebsocketState::Open
        {
            ws.close(1000, None);
        }
    }
}
struct Engine {
    document: String,
    link: RefCell<Link>,
    scripts: gtk4::DropDown,
    names: gtk4::StringList,
    line: gtk4::SpinButton,
    condition: gtk4::Entry,
    source: gtk4::TextView,
    perf: gtk4::TextView,
    status: gtk4::Label,
    record: gtk4::ToggleButton,
    stack: glib::WeakRef<gtk4::Stack>,
    generation: Cell<u64>,
}
impl Engine {
    fn send(&self, method: &str, params: Value, pending: Pending) {
        let mut l = self.link.borrow_mut();
        if l.target.is_empty() {
            self.status.set_text(tr("Debugger disconnected"));
            return;
        }
        l.serial += 1;
        let id = l.serial;
        let message = json!({"id":id,"method":method,"params":params});
        let envelope = json!({"id":id,"method":"Target.sendMessageToTarget","params":{"targetId":l.target,"message":message.to_string()}});
        l.pending.insert(id, pending);
        if let Some(ws) = &l.socket
            && ws.state() == soup::WebsocketState::Open
        {
            ws.send_text(&envelope.to_string());
        }
    }
    fn command(&self, m: &str) {
        self.send(m, json!({}), Pending::Other);
    }
    fn select(&self) {
        let id = self
            .link
            .borrow()
            .sources
            .get(self.scripts.selected() as usize)
            .map(|s| s.id.clone());
        if let Some(id) = id {
            self.send(
                "Debugger.getScriptSource",
                json!({"scriptId":id}),
                Pending::Source(id),
            );
        }
    }
    fn toggle_point(&self) {
        let n = self.line.value_as_int();
        let Some((url, key)) = self
            .link
            .borrow()
            .sources
            .get(self.scripts.selected() as usize)
            .map(|s| (s.url.clone(), format!("{}:{n}", s.url)))
        else {
            return;
        };
        let existing = self.link.borrow().points.get(&key).cloned();
        if let Some(id) = existing {
            self.send(
                "Debugger.removeBreakpoint",
                json!({"breakpointId":id}),
                Pending::Remove(key),
            );
        } else {
            self.send("Debugger.setBreakpointByUrl",json!({"url":url,"lineNumber":n-1,"options":{"condition":self.condition.text().as_str()}}),Pending::Add(key));
        }
    }
    fn render(&self) {
        use std::fmt::Write;
        let l = self.link.borrow();
        let mut out = l.frames.clone();
        for key in l.points.keys() {
            let _ = writeln!(out, "● {key}");
        }
        let mut focus = None;
        if let Some(s) = l.sources.get(self.scripts.selected() as usize) {
            for (i, line) in l.code.lines().take(50000).enumerate() {
                let n = s.start + i as u64 + 1;
                let active = l
                    .location
                    .as_ref()
                    .is_some_and(|(id, num)| *id == s.id && *num == n);
                if active {
                    focus = Some(out.chars().count() as i32);
                }
                let mark = if active {
                    "▶"
                } else if l.points.contains_key(&format!("{}:{n}", s.url)) {
                    "●"
                } else {
                    " "
                };
                let _ = writeln!(out, "{mark} {n:5}  {line}");
            }
        }
        show(&self.source, &out.replace('\0', "�"));
        if let Some(at) = focus {
            self.source.scroll_to_iter(
                &mut self.source.buffer().iter_at_offset(at),
                0.1,
                true,
                0.,
                0.4,
            );
        }
    }
    fn event(&self, v: &Value) {
        let p = &v["params"];
        let method = v["method"].as_str().unwrap_or("");
        match method {
            "Target.targetCreated" if p["targetInfo"]["type"] == "page" => {
                self.link.borrow_mut().target = p["targetInfo"]["targetId"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                self.command("Debugger.enable");
                self.send(
                    "Debugger.setBreakpointsActive",
                    json!({"active":true}),
                    Pending::Other,
                );
                self.send(
                    "Debugger.setPauseOnDebuggerStatements",
                    json!({"enabled":true}),
                    Pending::Other,
                );
                self.command("Memory.enable");
                self.command("Heap.enable");
                self.status.set_text(tr("Running"));
            }
            "Target.dispatchMessageFromTarget" if p["targetId"] == self.link.borrow().target => {
                if let Some(raw) = p["message"].as_str()
                    && let Ok(msg) = serde_json::from_str::<Value>(raw)
                    && !msg["method"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("Target."))
                {
                    self.event(&msg);
                }
            }
            "Debugger.scriptParsed" => {
                let url = p["url"].as_str().unwrap_or_default();
                if !url.starts_with("http://127.0.0.1:") || p["isContentScript"] == true {
                    return;
                }
                let Some(id) = p["scriptId"].as_str() else {
                    return;
                };
                // WebKit attributes injected user scripts to the document at 0:0.
                if p["startLine"] == 0 && p["startColumn"] == 0 && self.document == url {
                    return;
                }
                let start = p["startLine"].as_u64().unwrap_or(0);
                self.link.borrow_mut().sources.push(Script {
                    id: id.into(),
                    url: url.into(),
                    start,
                });
                self.names.append(&format!(
                    "{}:{}",
                    url.splitn(4, '/').last().unwrap_or(url),
                    start + 1
                ));
            }
            "Debugger.globalObjectCleared" => {
                self.names.splice(0, self.names.n_items(), &[]);
                let mut l = self.link.borrow_mut();
                l.sources.clear();
                l.code.clear();
                l.frames.clear();
                l.location = None;
                show(&self.source, "");
            }
            "Debugger.paused" => {
                let mut l = self.link.borrow_mut();
                l.frames.clear();
                let mut selected = None;
                for (i, f) in p["callFrames"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(20)
                    .enumerate()
                {
                    let loc = &f["location"];
                    let id = loc["scriptId"].as_str().unwrap_or("");
                    let line = loc["lineNumber"].as_u64().unwrap_or(0) + 1;
                    let pos = l.sources.iter().position(|s| s.id == id);
                    if i == 0 {
                        l.location = Some((id.into(), line));
                        selected = pos;
                        self.line.set_value(line as f64);
                    }
                    let name = pos.map(|j| l.sources[j].url.as_str()).unwrap_or("?");
                    let frame = format!(
                        "#{}   {}   {}:{}\n",
                        i,
                        f["functionName"].as_str().unwrap_or(""),
                        name,
                        line
                    );
                    l.frames.push_str(&frame);
                }
                drop(l);
                self.status.set_text(tr("Paused"));
                if let Some(stack) = self.stack.upgrade() {
                    stack.set_visible_child_name("debug");
                }
                if let Some(i) = selected {
                    self.scripts.set_selected(i as u32);
                }
                self.render();
            }
            "Debugger.resumed" => {
                let mut l = self.link.borrow_mut();
                l.frames.clear();
                l.location = None;
                drop(l);
                self.status.set_text(tr("Running"));
                self.render();
            }
            "CPUProfiler.trackingUpdate"
            | "Memory.trackingUpdate"
            | "ScriptProfiler.trackingComplete" => {
                let mut l = self.link.borrow_mut();
                l.profile.update(method, p);
                show(&self.perf, &l.profile.render());
            }
            "" => {
                let Some(id) = v["id"].as_u64() else { return };
                let mut l = self.link.borrow_mut();
                let Some(pending) = l.pending.remove(&id) else {
                    return;
                };
                if let Some(error) = v["error"]["message"].as_str() {
                    self.status.set_text(error);
                    show(&self.perf, error);
                    return;
                }
                let r = &v["result"];
                match pending {
                    Pending::Add(key) => {
                        if let Some(bp) = r["breakpointId"].as_str() {
                            l.points.insert(key, bp.into());
                            self.status.set_text(
                                if r["locations"].as_array().is_some_and(Vec::is_empty) {
                                    tr("Breakpoint pending")
                                } else {
                                    tr("Breakpoint set")
                                },
                            );
                        }
                    }
                    Pending::Remove(key) => {
                        l.points.remove(&key);
                        self.status.set_text(tr("Breakpoint removed"));
                    }
                    Pending::Source(id) => {
                        if l.sources
                            .get(self.scripts.selected() as usize)
                            .is_some_and(|s| s.id == id)
                        {
                            l.code = r["scriptSource"]
                                .as_str()
                                .unwrap_or_default()
                                .chars()
                                .take(2_000_000)
                                .collect();
                        }
                    }
                    Pending::Other => {
                        if let Some(raw) = r["snapshotData"].as_str() {
                            l.profile.snapshot(raw);
                            show(&self.perf, &l.profile.render());
                        }
                        return;
                    }
                }
                drop(l);
                self.render();
            }
            _ => {}
        }
    }
    fn reset(&self) {
        self.generation.set(self.generation.get() + 1);
        *self.link.borrow_mut() = Link::default();
        self.names.splice(0, self.names.n_items(), &[]);
        self.record.set_active(false);
        self.record.set_label(tr("Start profiling"));
        show(&self.source, "");
        show(&self.perf, "");
        self.status.set_text(tr("Debugger disconnected"));
    }
    fn attach(self: &Rc<Self>, uri: String, address: String) {
        self.reset();
        let generation = self.generation.get();
        self.status.set_text(tr("Connecting…"));
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let session = soup::Session::new();
            session.set_proxy_resolver(gio::ProxyResolver::NONE);
            session.set_timeout(3);
            for _ in 0..20 {
                glib::timeout_future(Duration::from_millis(100)).await;
                if !weak
                    .upgrade()
                    .is_some_and(|s| s.generation.get() == generation)
                {
                    return;
                }
                let Ok(list) = soup::Message::new("GET", &format!("http://{address}/")) else {
                    break;
                };
                let Ok(bytes) = session
                    .send_and_read_future(&list, glib::Priority::DEFAULT)
                    .await
                else {
                    continue;
                };
                let html = String::from_utf8_lossy(&bytes);
                let Some(path) = target_path(&html, &uri) else {
                    continue;
                };
                let Ok(msg) = soup::Message::new("GET", &format!("ws://{address}{path}")) else {
                    break;
                };
                let Ok(ws) = session
                    .websocket_connect_async_future(&msg, None, &[], glib::Priority::DEFAULT)
                    .await
                else {
                    continue;
                };
                let Some(engine) = weak.upgrade().filter(|s| s.generation.get() == generation)
                else {
                    ws.close(1000, None);
                    return;
                };
                ws.set_max_incoming_payload_size(32 * 1024 * 1024);
                let state = weak.clone();
                ws.connect_message(move |_, _, data| {
                    if let Some(s) = state.upgrade().filter(|s| s.generation.get() == generation)
                        && let Ok(event) = serde_json::from_slice::<Value>(data)
                    {
                        // Successful outer replies acknowledge transport only.
                        if event.get("method").is_some() || event.get("error").is_some() {
                            s.event(&event);
                        }
                    }
                });
                ws.connect_closed(move |_| {
                    if let Some(s) = weak.upgrade().filter(|s| s.generation.get() == generation) {
                        s.reset();
                    }
                });
                engine.link.borrow_mut().socket = Some(ws);
                return;
            }
            if let Some(s) = weak.upgrade().filter(|s| s.generation.get() == generation) {
                s.reset();
            }
        });
    }
}
fn target_path<'a>(html: &'a str, uri: &str) -> Option<&'a str> {
    let marker = format!(
        "class=\"targeturl\">{}</div>",
        glib::markup_escape_text(uri)
    );
    let mut rows = html.split("</tr>").filter(|r| r.contains(&marker));
    let row = rows.next()?;
    if rows.next().is_some() {
        return None;
    }
    let path = row[row.find("/socket/")?..].split('\'').next()?;
    let parts: Vec<_> = path.split('/').collect();
    (parts.len() == 5
        && parts[4] == "WebPage"
        && parts[2..4].iter().all(|s| s.parse::<u64>().is_ok()))
    .then_some(path)
}
fn pane(page: &gtk4::Box, title: &str) -> (gtk4::Box, gtk4::TextView) {
    let original = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    while let Some(child) = page.first_child() {
        page.remove(&child);
        original.append(&child);
    }
    let row = toolbar();
    let switch = gtk4::ToggleButton::with_label(title);
    switch.set_active(true);
    row.append(&switch);
    let controls = toolbar();
    row.append(&controls);
    let (scroll, text) = output(title);
    page.append(&scrolling(&row));
    page.append(&scroll);
    page.append(&original);
    original.set_visible(false);
    let bar = controls.clone();
    switch.connect_toggled(move |b| {
        bar.set_visible(b.is_active());
        scroll.set_visible(b.is_active());
        original.set_visible(!b.is_active());
    });
    (controls, text)
}

pub(super) fn install(view: &Rc<TabView>, stack: &gtk4::Stack) {
    install_for(
        view,
        stack,
        project().filter(|(url, _)| view.web.uri().as_deref() == Some(url)),
    );
}
pub(super) fn install_for(
    view: &Rc<TabView>,
    stack: &gtk4::Stack,
    project: Option<(String, String)>,
) {
    let page = |name| {
        stack
            .child_by_name(name)
            .and_downcast::<gtk4::Box>()
            .unwrap()
    };
    let debug = page("debug");
    let perf = page("performance");
    let Some((target, address)) = project else {
        if std::env::var_os("BITTER_DEBUG_PROJECT").is_some() {
            return;
        }
        for (page, tools) in [(&debug, "debug-tools"), (&perf, "performance-tools")] {
            let button = gtk4::Button::with_label(tr("Debug local project…"));
            button.set_tooltip_text(Some(tr(
                "Open trusted HTML in an isolated browser for breakpoints and profiling",
            )));
            button.add_css_class("flat");
            button.connect_clicked(launch);
            button.set_halign(gtk4::Align::End);
            button.set_hexpand(true);
            debug::named(page.upcast_ref(), tools)
                .and_downcast::<gtk4::Box>()
                .expect("the panel has a toolbar")
                .append(&button);
        }
        return;
    };
    let (bar, source) = pane(&debug, tr("Sources"));
    let (tools, output) = pane(&perf, tr("CPU and memory"));
    let names = gtk4::StringList::new(&[]);
    let scripts = gtk4::DropDown::new(Some(names.clone()), gtk4::Expression::NONE);
    let line = gtk4::SpinButton::with_range(1., 1_000_000., 1.);
    line.set_tooltip_text(Some(tr("Line number")));
    let condition = gtk4::Entry::builder()
        .width_chars(10)
        .placeholder_text(tr("Condition"))
        .build();
    let record = gtk4::ToggleButton::with_label(tr("Start profiling"));
    let status = gtk4::Label::new(None);
    status.set_width_chars(18);
    status.set_max_width_chars(25);
    status.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let state = Rc::new(Engine {
        document: target.clone(),
        link: RefCell::default(),
        scripts,
        names,
        line,
        condition,
        source,
        perf: output,
        status,
        record,
        stack: stack.downgrade(),
        generation: Cell::new(0),
    });
    state.source.set_widget_name("debug-source");
    state.perf.set_widget_name("profile-output");
    state.record.set_widget_name("profile-record");
    state.line.set_widget_name("debug-line");
    bar.append(&state.status);
    for (label, method) in [
        (tr("Resume"), "Debugger.resume"),
        (tr("Step over"), "Debugger.stepOver"),
        (tr("Step into"), "Debugger.stepInto"),
        (tr("Step out"), "Debugger.stepOut"),
        (tr("Pause"), "Debugger.pause"),
    ] {
        let b = gtk4::Button::with_label(label);
        b.set_widget_name(method);
        let weak = Rc::downgrade(&state);
        b.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.command(method)
            }
        });
        bar.append(&b);
    }
    let points = toolbar();
    let point_row = scrolling(&points);
    debug.insert_child_after(&point_row, debug.first_child().as_ref());
    bar.bind_property("visible", &point_row, "visible")
        .sync_create()
        .build();
    let bar = points;
    bar.append(&state.scripts);
    bar.append(&state.line);
    bar.append(&state.condition);
    let point = gtk4::Button::with_label(tr("Toggle breakpoint"));
    point.set_widget_name("toggle-breakpoint");
    bar.append(&point);
    let weak = Rc::downgrade(&state);
    point.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            s.toggle_point()
        }
    });
    let weak = Rc::downgrade(&state);
    state.scripts.connect_selected_notify(move |_| {
        if let Some(s) = weak.upgrade() {
            s.select()
        }
    });
    tools.append(&state.record);
    let weak = Rc::downgrade(&state);
    state.record.connect_clicked(move |b| {
        if let Some(s) = weak.upgrade() {
            if s.link.borrow().target.is_empty() {
                b.set_active(false);
                show(&s.perf, tr("Debugger disconnected"));
                return;
            }
            if b.is_active() {
                b.set_label(tr("Stop profiling"));
                s.link.borrow_mut().profile = profile::Profile::default();
                show(&s.perf, tr("Recording…"));
                s.command("CPUProfiler.startTracking");
                s.command("Memory.startTracking");
                s.send(
                    "ScriptProfiler.startTracking",
                    json!({"includeSamples":true}),
                    Pending::Other,
                );
                let generation = s.generation.get();
                let started = s.link.borrow().serial;
                s.link.borrow_mut().recording = started;
                let weak = Rc::downgrade(&s);
                // Only the JS sample stream is batched. CPU and memory
                // counters run continuously until the user stops recording.
                glib::timeout_add_local(Duration::from_secs(5), move || {
                    if let Some(s) = weak.upgrade()
                        && s.generation.get() == generation
                        && s.record.is_active()
                        && s.link.borrow().recording == started
                    {
                        s.command("ScriptProfiler.stopTracking");
                        s.send(
                            "ScriptProfiler.startTracking",
                            json!({"includeSamples":true}),
                            Pending::Other,
                        );
                        glib::ControlFlow::Continue
                    } else {
                        glib::ControlFlow::Break
                    }
                });
            } else {
                b.set_label(tr("Start profiling"));
                for m in [
                    "CPUProfiler.stopTracking",
                    "Memory.stopTracking",
                    "ScriptProfiler.stopTracking",
                ] {
                    s.command(m);
                }
            }
        }
    });
    let heap = gtk4::Button::with_label(tr("Heap snapshot"));
    heap.set_widget_name("heap-snapshot");
    tools.append(&heap);
    let weak = Rc::downgrade(&state);
    heap.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            s.command("Heap.snapshot")
        }
    });
    let weak = Rc::downgrade(&state);
    let url = target.clone();
    let addr = address.clone();
    let handler = view.web.connect_load_changed(move |web, event| {
        if let Some(s) = weak.upgrade() {
            if matches!(
                event,
                webkit6::LoadEvent::Started | webkit6::LoadEvent::Committed
            ) && web.uri().as_deref() != Some(&url)
            {
                s.reset();
            }
            if event == webkit6::LoadEvent::Finished
                && web.uri().as_deref() == Some(&url)
                && s.link.borrow().socket.is_none()
            {
                s.attach(url.clone(), addr.clone());
            }
        }
    });
    let web = view.web.downgrade();
    let handler = Cell::new(Some(handler));
    debug.connect_destroy(move |_| {
        if let (Some(web), Some(id)) = (web.upgrade(), handler.take()) {
            web.disconnect(id)
        }
    });
    if view.web.uri().as_deref() == Some(&target) {
        state.attach(target, address);
    }
    // Tie the controller lifetime to this dock, never to the web view.
    debug.connect_map(move |_| state.render());
}
fn project() -> Option<(String, String)> {
    let url = std::env::var("BITTER_DEBUG_PROJECT").ok()?;
    let addr = std::env::var("WEBKIT_INSPECTOR_HTTP_SERVER").ok()?;
    let socket = addr.parse::<std::net::SocketAddrV4>().ok()?;
    (socket.ip().is_loopback() && url.starts_with("http://127.0.0.1:")).then_some((url, addr))
}
