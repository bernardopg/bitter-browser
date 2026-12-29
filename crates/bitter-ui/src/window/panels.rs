//! The per-tab Bitter DevTools dock.
use super::console_panel::{Console, console_panel};
use super::inspector::place;
use super::*;
use crate::webview::agent_log::AgentLog;
#[cfg(test)]
use crate::webview::agent_log::clip;
use crate::webview::tab::DevtoolsPanels;
use serde_json::{Value, json};
#[cfg(test)]
use std::fmt::Write;

mod color;
pub(super) mod debug;
mod dom;
mod engine;
mod indexed;
mod local;
mod profile;
pub(super) use debug::pick_element;
mod network;
pub(super) mod offline;
mod overlay;
mod sheets;
mod snapshot;
mod tree;

fn output(name: &str) -> (gtk4::ScrolledWindow, gtk4::TextView) {
    let text = gtk4::TextView::builder()
        .editable(false)
        .monospace(true)
        .left_margin(12)
        .right_margin(12)
        .top_margin(10)
        .bottom_margin(10)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .build();
    crate::a11y::name(&text, crate::i18n::tr(name));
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

#[cfg(test)]
fn network_rows(log: &AgentLog) -> Vec<Value> {
    log.network.list(false).0.iter().map(|entry|{
        let r=entry.borrow();
        json!({"id":r.id,"url":r.url,"method":r.method,"status":r.status,"mime":r.mime,"size":r.size,
        "started_ms":r.started_ms,"duration_ms":r.duration_ms,"error":r.error,"request_headers":headers(&r.request_headers),"response_headers":headers(&r.response_headers)})
    }).collect()
}

/// The panel's text; tests and the measurement read it.
#[cfg(test)]
fn render(log: &AgentLog, network: bool, filter: &str, details: bool) -> String {
    render_counted(log, network, filter, details).0
}

/// The panel's text, the number of rows the filter leaves and the number
/// of rows the recorder holds.
#[cfg(test)]
fn render_counted(
    log: &AgentLog,
    network: bool,
    filter: &str,
    details: bool,
) -> (String, usize, usize) {
    let mut out = String::new();
    let mut shown = 0;
    let total;
    let filter = filter.to_lowercase();
    if network {
        let (rows, dropped) = log.network.list(false);
        total = rows.len();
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
            shown += 1;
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
                out.push_str(crate::i18n::tr("Filter to narrow these results."));
                break;
            }
        }
    } else {
        let (rows, dropped) = log.console.list(false);
        total = rows.len();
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
                shown += 1;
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
    (out, shown, total)
}

/// An empty state of a panel, as the brand book gives it: a compact status
/// page in place of the list.
pub(super) fn empty_state(icon: &str, title: &str, description: &str) -> adw::StatusPage {
    let page = adw::StatusPage::builder()
        .icon_name(icon)
        .title(crate::i18n::tr(title))
        .description(crate::i18n::tr(description))
        .vexpand(true)
        .build();
    page.add_css_class("compact");
    // The dock is low in a small window. The words matter there, not the icon.
    if let Some(scroll) = page.first_child().and_downcast::<gtk4::ScrolledWindow>() {
        let icon = icon.to_owned();
        let weak = page.downgrade();
        scroll.vadjustment().connect_page_size_notify(move |room| {
            let Some(page) = weak.upgrade() else { return };
            let low = room.page_size() > 1. && room.page_size() < LOW_PANEL;
            if page.has_css_class("low") != low {
                let icon = icon.clone();
                // Not while the widget is given its size.
                glib::idle_add_local_once(move || {
                    page.set_icon_name((!low).then_some(icon.as_str()));
                    if low {
                        page.add_css_class("low");
                    } else {
                        page.remove_css_class("low");
                    }
                });
            }
        });
    }
    page
}

/// Below this height, in pixels, an empty state shows no icon.
const LOW_PANEL: f64 = 180.;

/// A button of an empty state.
pub(super) fn empty_action(page: &adw::StatusPage, label: &str) -> gtk4::Button {
    let button = gtk4::Button::builder()
        .label(crate::i18n::tr(label))
        .halign(gtk4::Align::Center)
        .build();
    button.add_css_class("pill");
    page.set_child(Some(&button));
    button
}

/// A button with an icon only: its tooltip is its accessible name.
pub(super) fn icon_button(icon: &str, tooltip: &str) -> gtk4::Button {
    let tooltip = crate::i18n::tr(tooltip);
    let button = gtk4::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .build();
    button.add_css_class("flat");
    button.update_property(&[gtk4::accessible::Property::Label(tooltip)]);
    button
}

/// How a request is named in a list, as other browsers do: the last part
/// of its path with its query, or its host. The tooltip has the rest.
pub(super) fn file_name(address: &str) -> String {
    /// The most characters of a name; a cell shows fewer.
    const LONGEST: usize = 200;
    let cut = |text: &str| text.chars().take(LONGEST).collect::<String>();
    if let Some(data) = address.strip_prefix("data:") {
        let kind = data.split([',', ';']).next().unwrap_or_default();
        return format!("data:{},…", cut(kind));
    }
    if let Some(object) = address.strip_prefix("blob:") {
        return format!("blob:{}", file_name(object));
    }
    let Ok(url) = url::Url::parse(address) else {
        return cut(address);
    };
    let last = url
        .path_segments()
        .and_then(|mut parts| parts.rfind(|part| !part.is_empty()));
    let mut name = match (last, url.host_str(), url.port()) {
        (Some(last), ..) => last.to_owned(),
        (None, Some(host), Some(port)) => format!("{host}:{port}"),
        (None, Some(host), None) => host.to_owned(),
        _ => address.to_owned(),
    };
    if let Some(query) = url.query().filter(|query| !query.is_empty()) {
        name.push('?');
        name.push_str(query);
    }
    cut(&name)
}

/// A row of a panel's controls.
pub(super) fn toolbar() -> gtk4::Box {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 3);
    row.add_css_class("devtools-toolbar");
    row
}

/// A toolbar that scrolls sideways when the dock is narrower than its
/// controls, so the panels take any size the person gives the dock.
pub(super) fn scrolling(row: &gtk4::Box) -> gtk4::ScrolledWindow {
    gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .propagate_natural_height(true)
        .child(row)
        .build()
}

const INSPECT: &str = include_str!("inspect.js");

/// The call of `inspect.js` with its arguments, then `helpers` (each after
/// a comma). It returns what went wrong instead of throwing: the engine
/// reports an exception that leaves a script as an error of the page, and
/// the Debug panel then blamed the page for an empty field in this one.
pub(super) fn inspection(args: &Value, helpers: &str) -> String {
    format!(
        "JSON.stringify((() => {{ try {{ return ({INSPECT})({args}{helpers}); }} \
         catch (error) {{ return {{error: String(error?.message ?? error)}}; }} }})())"
    )
}

/// The answer to an [`inspection`], or its error.
pub(super) fn answer(reply: &str) -> Result<Value, String> {
    let reply: Value = serde_json::from_str(reply).map_err(|error| error.to_string())?;
    match reply.get("error").and_then(Value::as_str) {
        Some(error) => Err(error.to_owned()),
        None => Ok(reply),
    }
}

/// An isolated world kept alive while the native editor holds undo records.
pub(super) const INSPECTION_WORLD: &str = "bitter-inspection";
type Inspect = Rc<dyn Fn(&str, Value)>;

fn inspection_panel(view: &Rc<TabView>, panel: &'static str) -> gtk4::Box {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let controls = toolbar();
    let selector = gtk4::Entry::builder()
        .placeholder_text(crate::i18n::tr("CSS selector"))
        .text("body")
        .hexpand(true)
        .build();
    let key = gtk4::Entry::builder()
        .placeholder_text(crate::i18n::tr("CSS property"))
        .hexpand(true)
        .build();
    let value = gtk4::Entry::builder()
        .placeholder_text(crate::i18n::tr("Value"))
        .hexpand(true)
        .build();
    if panel == "Elements" {
        for (field, name, label) in [
            (&selector, "css-selector-field", "CSS selector"),
            (&key, "css-property", "CSS property"),
            (&value, "css-value", "CSS value"),
        ] {
            field.set_width_chars(6);
            field.set_widget_name(name);
            field.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(label))]);
        }
        debug::install_picker(view, &controls, &selector);
        controls.append(&overlay::toggle(view, &selector));
        controls.append(&selector);
    }
    let (scroll, text) = output(panel);
    let properties = gtk4::Stack::builder()
        .vhomogeneous(false)
        .hhomogeneous(false)
        .build();
    properties.set_widget_name("css-pages");
    let sidebar = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    // The inline style of the selected element, above its rules.
    let editing = toolbar();
    if panel == "Elements" {
        editing.append(&key);
        editing.append(&value);
    }
    let details = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let full = if panel == "Elements" {
        scroll.set_child(None::<&gtk4::Widget>);
        let switcher = gtk4::StackSwitcher::builder().stack(&properties).build();
        sidebar.append(&switcher);
        // Layout has its own fields, on the box.
        let fields = scrolling(&editing);
        properties.connect_visible_child_name_notify(glib::clone!(
            #[weak]
            fields,
            move |pages| {
                fields.set_visible(pages.visible_child_name().as_deref() != Some("layout"));
            }
        ));
        sidebar.append(&fields);
        let full = gtk4::Label::new(Some(crate::i18n::tr(
            "Some rules are inaccessible or omitted",
        )));
        full.set_widget_name("css-incomplete");
        full.set_wrap(true);
        full.set_xalign(0.);
        full.set_visible(false);
        for class in ["dim-label", "devtools-note"] {
            full.add_css_class(class);
        }
        sidebar.append(&full);
        details.append(&properties);
        details.append(&text);
        scroll.set_child(Some(&details));
        Some(full.downgrade())
    } else {
        None
    };
    sidebar.append(&scroll);
    let rows = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    rows.set_widget_name(if panel == "Elements" {
        "dom-tree"
    } else {
        "performance-timeline"
    });
    let tree = gtk4::ScrolledWindow::builder()
        .child(&rows)
        .vexpand(true)
        .build();
    let content = gtk4::Paned::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .start_child(&tree)
        .end_child(&sidebar)
        .resize_start_child(true)
        .resize_end_child(true)
        .wide_handle(true)
        .vexpand(true)
        .build();
    let document = tree::Tree::new(&rows);
    let drawn = document.clone();
    let generation = Rc::new(Cell::new(0u64));
    // Held by each inspection that has not been answered yet.
    let running = Rc::new(());
    let runs = Rc::downgrade(&running);
    let web = view.web.downgrade();
    let output = text.downgrade();
    let target = rows.downgrade();
    let styles = properties.downgrade();
    let epoch = generation.clone();
    let tab = Rc::downgrade(view);
    let fields = (selector.clone(), key.clone(), value.clone());
    let inspect: Inspect = Rc::new(move |action: &str, edit: Value| {
        let (Some(web), Some(text), Some(rows)) =
            (web.upgrade(), output.upgrade(), target.upgrade())
        else {
            return;
        };
        let (selector, key, value) = fields.clone();
        let styles = styles.upgrade();
        let full = full.as_ref().and_then(|button| button.upgrade());
        let mut args = json!({"panel":panel,"action":action,"tree":true,"selector":selector.text().as_str(),"key":key.text().as_str(),"value":value.text().as_str()});

        if action == "branch" {
            args["selector"] = edit["selector"].clone();
        }
        args["edit"] = edit;
        let removing = action == "remove";
        let current = epoch.get() + 1;
        epoch.set(current);
        let latest = epoch.clone();
        let uri = web.uri();
        let tab = tab.clone();
        let document = drawn.clone();
        let running = running.clone();
        glib::spawn_future_local(async move {
            let _running = running;
            let branch = args["action"] == "branch";
            if panel == "Elements"
                && !branch
                && let Some(view) = tab.upgrade()
            {
                let css = glib::future_with_timeout(
                    std::time::Duration::from_secs(2),
                    sheets::opaque(&view),
                )
                .await
                .unwrap_or_default();
                args["external"] = json!(css);
            }
            if latest.get() != current
                || web.uri() != uri
                || tab
                    .upgrade()
                    .is_none_or(|view| view.panels.borrow().is_none())
            {
                return;
            }
            let helpers = if panel == "Elements" {
                concat!(
                    ",(",
                    include_str!("panels/cascade.js"),
                    "),",
                    include_str!("panels/tree.js")
                )
            } else {
                ""
            };
            let script = inspection(&args, helpers);
            let reply = web
                .evaluate_javascript_future(&script, Some(INSPECTION_WORLD), None)
                .await;
            if latest.get() != current || web.uri() != uri {
                return;
            }
            let reply = reply
                .map_err(|e| e.message().to_owned())
                .and_then(|r| answer(&r.to_str()));
            // A refused edit or selector leaves what is on screen.
            if panel == "Elements"
                && args["action"] != "read"
                && let Err(error) = &reply
            {
                show(&text, error);
                return;
            }
            if branch {
                if let Ok(data) = reply {
                    document.show(&data["lines"]);
                }
                return;
            }
            if panel != "Elements" || reply.is_err() {
                document.show(&Value::Null);
                while let Some(child) = rows.first_child() {
                    rows.remove(&child);
                }
            }
            if let Some(full) = &full {
                full.set_visible(false);
            }
            match reply {
                Ok(data) if panel == "Elements" => {
                    if let Some(path) = data["selectedPath"].as_str() {
                        selector.set_text(path);
                        key.set_text("");
                        value.set_text("");
                    }
                    if removing
                        && args["key"] == key.text().as_str()
                        && args["value"] == value.text().as_str()
                    {
                        value.set_text("");
                    }
                    if let Some(full) = full {
                        full.set_visible(data["partial"] == true);
                    }
                    if let Some(styles) = styles {
                        document.show(&data["lines"]);
                        snapshot::elements(
                            &data,
                            &text,
                            &selector,
                            snapshot::Editor {
                                key: &key,
                                value: &value,
                                web: &web,
                            },
                            &styles,
                        );
                    }
                }
                Ok(data) => snapshot::performance(&data, &rows, &text),
                Err(err) => {
                    if let Some(styles) = styles {
                        while let Some(child) = styles.first_child() {
                            styles.remove(&child);
                        }
                    }
                    show(&text, &err);
                }
            }
        });
    });
    for (field, action) in [(&selector, "select"), (&key, "set"), (&value, "set")] {
        let run = Rc::downgrade(&inspect);
        field.connect_activate(move |_| {
            if let Some(run) = run.upgrade() {
                run(action, Value::Null)
            }
        });
    }
    let capture = gtk4::ToggleButton::with_label(crate::i18n::tr("Record"));
    if panel == "Performance" {
        capture.set_widget_name("performance-record");
        let run = inspect.clone();
        capture.connect_clicked(move |button| {
            button.set_label(if button.is_active() {
                crate::i18n::tr("Stop recording")
            } else {
                crate::i18n::tr("Record")
            });
            run(
                if button.is_active() { "start" } else { "stop" },
                Value::Null,
            );
        });
        controls.append(&capture);
        controls.set_widget_name("performance-tools");
    }
    for (label, action) in [("Refresh", "read"), ("Set", "set"), ("Remove", "remove")] {
        if panel == "Performance" && action != "read" {
            continue;
        }
        let button = match action {
            "set" => icon_button("object-select-symbolic", "Apply inline style"),
            "remove" => icon_button("list-remove-symbolic", "Remove inline style"),
            _ => icon_button("view-refresh-symbolic", label),
        };
        let run = inspect.clone();
        button.connect_clicked(move |_| run(action, Value::Null));
        button.set_widget_name(&format!("css-{action}"));
        if action == "read" {
            controls.append(&button);
        } else {
            editing.append(&button);
        }
    }
    let tools = scrolling(&controls);
    let sized = Cell::new(false);
    tools.hadjustment().connect_page_size_notify(glib::clone!(
        #[weak]
        content,
        move |a| {
            let orientation = if a.page_size() < 620. {
                gtk4::Orientation::Vertical
            } else {
                gtk4::Orientation::Horizontal
            };
            let first = a.page_size() > 1. && !sized.replace(true);
            if first || content.orientation() != orientation {
                content.set_orientation(orientation);
                // Lines of HTML need more room than the rules beside them.
                let wide = orientation == gtk4::Orientation::Horizontal;
                // Side by side, the rules keep the width they need.
                content.set_shrink_end_child(!wide);
                let share = if panel == "Elements" { 0.58 } else { 0.66 };
                content.set_position(if wide && a.page_size() > 1. {
                    (a.page_size() * share) as i32
                } else {
                    -1
                });
            }
        }
    ));
    if panel == "Elements" {
        // Wait for the viewport to settle before reading responsive CSS.
        // A later edit or navigation supersedes the pending read.
        let pending = Rc::new(Cell::new(None::<glib::SourceId>));
        for adjustment in [tools.hadjustment(), tree.vadjustment()] {
            let pending = pending.clone();
            let visible = page.downgrade();
            let read = Rc::downgrade(&inspect);
            let epoch = generation.clone();
            let runs = runs.clone();
            let initial = Cell::new(true);
            adjustment.connect_page_size_notify(move |_| {
                if initial.replace(false) {
                    return;
                }
                if let Some(id) = pending.take() {
                    id.remove();
                }
                let (pending_read, visible, read, epoch, runs) = (
                    pending.clone(),
                    visible.clone(),
                    read.clone(),
                    epoch.clone(),
                    runs.clone(),
                );
                let current = epoch.get();
                pending.set(Some(glib::timeout_add_local(
                    std::time::Duration::from_millis(180),
                    move || {
                        // A read replaces the inspection before it. An edit
                        // that the page has not answered would be lost.
                        if runs.strong_count() > 1 {
                            return glib::ControlFlow::Continue;
                        }
                        pending_read.take();
                        if epoch.get() == current
                            && (panel == "Performance"
                                || visible.upgrade().is_some_and(|p| p.is_mapped()))
                            && let Some(read) = read.upgrade()
                        {
                            read("read", Value::Null);
                        }
                        glib::ControlFlow::Break
                    },
                )));
            });
        }
    }
    page.append(&tools);
    if panel == "Elements" {
        dom::install(view, &page, &controls, &inspect);
        let group = gio::SimpleActionGroup::new();
        let toggle = gio::SimpleAction::new("toggle", Some(glib::VariantTy::UINT32));
        let run = inspect.clone();
        toggle.connect_activate(move |_, target| {
            if let Some(token) = target.and_then(|v| v.get::<u32>()) {
                run("toggle", json!(token));
            }
        });
        group.add_action(&toggle);
        document.install(&group, &inspect, [&selector, &key, &value]);
        color::install(view, &page, &selector, &key, &value, &group);
        page.insert_action_group("elements", Some(&group));
    }
    page.append(&content);
    let read = inspect.clone();
    let initialized = Cell::new(false);
    page.connect_map(move |_| {
        if panel != "Performance" || !initialized.replace(true) {
            read("read", Value::Null);
        }
    });
    let weak = text.downgrade();
    let shown = rows.downgrade();
    let styles = properties.downgrade();
    let visible = page.downgrade();
    let read = Rc::downgrade(&inspect);
    let handler = Cell::new(Some(view.web.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Finished
            && (panel == "Performance" || visible.upgrade().is_some_and(|p| p.is_mapped()))
            && let Some(read) = read.upgrade()
        {
            read("read", Value::Null);
        }
        if event == webkit6::LoadEvent::Started
            && let (Some(text), Some(content)) = (weak.upgrade(), shown.upgrade())
        {
            capture.set_active(false);
            capture.set_label(crate::i18n::tr("Record"));
            generation.set(generation.get() + 1);
            document.show(&Value::Null);
            while let Some(child) = content.first_child() {
                content.remove(&child);
            }
            if let Some(styles) = styles.upgrade() {
                while let Some(child) = styles.first_child() {
                    styles.remove(&child);
                }
            }
            show(
                &text,
                crate::i18n::tr("Page changed. Refresh to inspect it."),
            );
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

/// The panels, in the order of their tabs: the name kept in
/// `inspector.json` and the tab's label.
const PANELS: [(&str, &str); 6] = [
    ("console", "Console"),
    ("network", "Network"),
    ("storage", "Storage"),
    ("elements", "Elements"),
    ("performance", "Performance"),
    ("debug", "Debug"),
];

/// Whether a tab shows a web page: not a page of the browser, and not
/// none.
fn view_has_page(uri: Option<&str>) -> bool {
    uri.is_some_and(|uri| !uri.is_empty() && uri != "about:blank" && !uri.starts_with("bitter:"))
}

/// Whether `child` of a tab's dock is its panels.
pub(super) fn docked(view: &TabView, child: &gtk4::Widget) -> bool {
    view.panels
        .borrow()
        .as_ref()
        .is_some_and(|panels| panels.frame.upcast_ref::<gtk4::Widget>() == child)
}

/// Closes a tab's panels and ends their capture: an ordinary tab stops
/// recording and its recorder is emptied.
pub(super) fn close_panels(view: &TabView) {
    let Some(panels) = view.panels.take() else {
        return;
    };
    for handler in panels.handlers {
        view.web.disconnect(handler);
    }
    // The panels' state, such as the Console's, goes with them.
    drop(panels.keep);
    if view
        .dock
        .end_child()
        .is_some_and(|child| child == panels.frame)
    {
        view.dock.set_end_child(None::<&gtk4::Widget>);
    }
    if view.agent.get().is_none()
        && let Some((log, script)) = view.diagnostics.get()
    {
        view.recording.set(false);
        view.content.remove_script(script);
        // The document on screen stops reporting too (ADR 0002, finding 3).
        view.web.evaluate_javascript(
            "window.__bitterAgentConsole?.pause?.()",
            None,
            None,
            gio::Cancellable::NONE,
            |_| {},
        );
        log.console.list(true);
        log.network.list(true);
        log.sent.borrow_mut().clear();
    }
}

/// Empties what a tab's open panels show and the recorder they read, the
/// console's and the network's alike: *Clear Browsing Data* leaves no page
/// activity on screen. A tab without open panels keeps its recorder: an
/// ordinary tab's is empty, and a tab under automation answers to its
/// client.
pub(super) fn clear_panel_data(view: &TabView) {
    view.stylesheets.clear();
    let panels = view.panels.borrow();
    let Some(panels) = panels.as_ref() else {
        return;
    };
    if let Some((log, _)) = view.diagnostics.get() {
        log.console.list(true);
        log.network.list(true);
        log.sent.borrow_mut().clear();
    }
    debug::clear(&panels.stack);
    if let Some(button) = debug::named(panels.stack.upcast_ref(), "local-debugger")
        .and_downcast::<gtk4::ToggleButton>()
    {
        button.set_active(false);
    }
    for kept in &panels.keep {
        if let Ok(console) = kept.clone().downcast::<Console>() {
            console.clear();
        } else if let Some(network) = kept.downcast_ref::<network::Network>() {
            // The periodic refresh skips hidden panels. Drop their cached
            // rows now, before the clear operation reports completion.
            network.recorder_cleared();
        }
    }
}

impl Browser {
    /// Opens Bitter DevTools of a tab in its dock, on the side and at the
    /// size the dock had last, with `panel` shown, or the panel shown
    /// last. When the panels are open already, shows `panel`. Either way
    /// the focus moves into the panel.
    pub(super) fn show_panels(self: &Rc<Self>, view: &Rc<TabView>, panel: Option<&str>) {
        let existing = view.panels.borrow().as_ref().map(|p| p.stack.clone());
        if let Some(stack) = existing {
            if let Some(panel) = panel {
                stack.set_visible_child_name(panel);
            }
            if let Some(page) = stack.visible_child() {
                page.child_focus(gtk4::DirectionType::TabForward);
            }
            return;
        }
        let log = self.start_diagnostics(view);
        Self::observe_current_page(view);
        let stack = gtk4::Stack::builder().vexpand(true).hexpand(true).build();
        let preserve = gtk4::CheckButton::with_label(crate::i18n::tr("Preserve log"));
        preserve.set_widget_name("devtools-preserve");
        let mut console = None;
        let mut network = None;
        for (name, title) in PANELS {
            let page = match name {
                "console" => {
                    let (page, panel) = console_panel(view, &log);
                    console = Some(panel);
                    page
                }
                "network" => {
                    let (page, panel) = network::panel(self, view, &log, &preserve);
                    network = Some(panel);
                    page
                }
                "debug" => debug::panel(&log),
                "storage" => {
                    let storage = super::storage_panel::storage_panel(view);
                    indexed::install(view, &storage);
                    storage.page
                }
                _ => inspection_panel(view, title),
            };
            stack.add_titled(&page, Some(name), crate::i18n::tr(title));
        }
        let console = console.expect("the console is one of the panels");
        let network = network.expect("the network monitor is one of the panels");
        engine::install(view, &stack);
        let local = local::install(view, &stack);
        let saved = self.inspector_layout.borrow().panel().to_owned();
        if stack.child_by_name(&saved).is_some() {
            stack.set_visible_child_name(&saved);
        }
        let weak = Rc::downgrade(self);
        stack.connect_visible_child_name_notify(move |stack| {
            if let (Some(browser), Some(name)) = (weak.upgrade(), stack.visible_child_name())
                && let Err(_error) = browser.inspector_layout.borrow_mut().set_panel(&name)
            {
                tracing::warn!("Could not save the panel shown last");
            }
        });
        // Asked for by its command: kept as the panel shown last.
        if let Some(panel) = panel {
            stack.set_visible_child_name(panel);
        }

        let bar = toolbar();
        let tabs = gtk4::StackSwitcher::builder().stack(&stack).build();
        let chooser =
            gtk4::DropDown::from_strings(&PANELS.map(|(_, label)| crate::i18n::tr(label)));
        chooser.set_widget_name("devtools-chooser");
        chooser.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Developer tools panel",
        ))]);
        chooser.set_visible(false);
        let sync = glib::clone!(
            #[weak]
            chooser,
            move |stack: &gtk4::Stack| {
                if let Some(index) = PANELS
                    .iter()
                    .position(|(name, _)| Some(*name) == stack.visible_child_name().as_deref())
                {
                    chooser.set_selected(index as u32);
                }
            }
        );
        sync(&stack);
        stack.connect_visible_child_name_notify(sync);
        chooser.connect_selected_notify(glib::clone!(
            #[weak]
            stack,
            move |choice| {
                if let Some((name, _)) = PANELS.get(choice.selected() as usize) {
                    stack.set_visible_child_name(name);
                }
            }
        ));
        bar.append(&tabs);
        bar.append(&chooser);
        bar.append(&gtk4::Box::builder().hexpand(true).build());
        bar.append(&preserve);
        // Only these two keep a log.
        let logs = |stack: &gtk4::Stack| {
            stack
                .visible_child_name()
                .is_some_and(|name| name == "console" || name == "network")
        };
        preserve.set_visible(logs(&stack));
        stack.connect_visible_child_name_notify(glib::clone!(
            #[weak]
            preserve,
            move |stack| preserve.set_visible(logs(stack))
        ));
        let keep = preserve.downgrade();
        let observed = log.clone();
        let ordinary = view.agent.get().is_none();
        let shown = Rc::downgrade(&console);
        let debug_stack = stack.downgrade();
        let mut handlers = vec![view.web.connect_load_changed(move |_, event| {
            if event == webkit6::LoadEvent::Started
                && let Some(stack) = debug_stack.upgrade()
            {
                debug::clear(&stack);
            }
            if event != webkit6::LoadEvent::Started || keep.upgrade().is_none_or(|p| p.is_active())
            {
                return;
            }
            // The console's panel forgets the old page, also in a tab
            // under automation, whose recorder it leaves alone.
            if let Some(console) = shown.upgrade() {
                console.clear();
            }
            if ordinary {
                observed.console.list(true);
                observed.network.list(true);
                observed.sent.borrow_mut().clear();
            }
        })];
        let inspect = gtk4::Button::builder()
            .icon_name("sidebar-show-right-symbolic")
            .tooltip_text(crate::i18n::tr("Move Inspector to the Other Side"))
            .action_name("win.inspector_side")
            .build();
        inspect.add_css_class("flat");
        inspect.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Move Inspector to the Other Side",
        ))]);
        inspect.set_widget_name("devtools-move");
        bar.append(&inspect);
        let close = icon_button("window-close-symbolic", "Close Bitter DevTools");
        close.set_widget_name("devtools-close");
        let tab = Rc::downgrade(view);
        close.connect_clicked(move |_| {
            if let Some(view) = tab.upgrade() {
                close_panels(&view);
                view.web.grab_focus();
            }
        });
        bar.append(&close);

        // A page of the browser has nothing to inspect.
        let body = gtk4::Stack::new();
        body.add_named(&stack, Some("panels"));
        body.add_named(
            &empty_state(
                "action-unavailable-symbolic",
                "Nothing to inspect",
                crate::i18n::tr(
                    "Bitter DevTools reads web pages. This tab shows a page of the browser itself.",
                ),
            ),
            Some("nothing"),
        );
        let show_body = |body: &gtk4::Stack, uri: Option<&str>| {
            body.set_visible_child_name(if view_has_page(uri) {
                "panels"
            } else {
                "nothing"
            });
        };
        show_body(&body, view.web.uri().as_deref());
        let weak = body.downgrade();
        handlers.push(view.web.connect_uri_notify(move |web| {
            if let Some(body) = weak.upgrade() {
                show_body(&body, web.uri().as_deref());
            }
        }));

        let frame = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        frame.add_css_class("devtools");
        frame.update_property(&[gtk4::accessible::Property::Label("Bitter DevTools")]);
        let header = scrolling(&bar);
        // The tabs show while they fit beside the buttons, in the words of
        // the language; a hidden widget measures nothing, so what they
        // need is kept.
        let needed = Cell::new(0);
        let beside = preserve.clone();
        header
            .hadjustment()
            .connect_page_size_notify(move |adjustment| {
                let length =
                    |widget: &gtk4::Widget| widget.measure(gtk4::Orientation::Horizontal, -1).1;
                needed.set(needed.get().max(length(tabs.upcast_ref())));
                let buttons = length(beside.upcast_ref()) + 72;
                let narrow = adjustment.page_size() < f64::from(needed.get() + buttons);
                tabs.set_visible(!narrow);
                chooser.set_visible(narrow);
            });
        frame.append(&header);
        frame.append(&body);
        view.placing_inspector.set(true);
        view.dock.set_end_child(Some(&frame));
        view.panels.replace(Some(DevtoolsPanels {
            frame,
            stack: stack.clone(),
            handlers,
            keep: vec![console, local, network],
        }));
        let side = self.inspector_layout.borrow().side();
        let share = self.inspector_layout.borrow().share(side);
        place(view, side, share);
        if let Some(page) = stack.visible_child() {
            page.child_focus(gtk4::DirectionType::TabForward);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::browser_tests::{Fixture, WAIT};
    use super::super::inspector::dock_length;
    use super::*;
    use crate::test_support::{Server, page, wait_until};
    use bitter_core::inspector_layout::{DEFAULT_SHARE, InspectorLayout, Side};
    #[gtk4::test]
    fn local_debugger_stays_on_its_tab() {
        // The resource loader reads its environment on first use. Re-exec
        // with the real frontend and a test driver in the inspector world.
        const CHILD: &str = "BITTER_TEST_LOCAL_INSPECTOR";
        if std::env::var_os(CHILD).is_none() {
            let _guard = crate::test_support::gtk_lock();
            let dir = tempfile::tempdir().unwrap();
            let html=include_str!("../local_inspector.html").replace("</script>",r#"
            let phase=0, firstBatch=0;
            setInterval(()=>{
                if(phase===0 && code.includes("function multiply")){
                    line.value=3;el("point").click();phase++;
                }else if(phase===1 && points.size){
                    send("Runtime.evaluate",{expression:"setTimeout(calculate, 30)"});phase++;
                }else if(phase===2 && current?.lineNumber===2){
                    el("stepOver").click();phase++;
                }else if(phase===3 && current?.lineNumber===3){
                    el("pause").click();phase++;
                }else if(phase===4 && !current){
                    el("profile").click();phase++;
                }else if(phase===5 && profile.count>=2 && profile.memory.size && profile.total>0 && recording){
                    if(!firstBatch){firstBatch=profile.total;return;}
                    if(profile.total===firstBatch)return;
                    el("profile").click();phase++;
                }else if(phase===6 && profile.samples.includes("hot") && profile.total>firstBatch){
                    el("heap").click();phase++;
                }else if(phase===7 && profile.heap.includes("Object")){
                    send("Runtime.evaluate",{expression:"document.title='verified';setTimeout(calculate, 100)"});phase++;
                }
            },50);
            </script>"#);
            std::fs::write(dir.path().join("Main.html"), html).unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "window::panels::tests::local_debugger_stays_on_its_tab",
                    "--nocapture",
                ])
                .env_remove("WEBKIT_INSPECTOR_SERVER")
                .env_remove("WEBKIT_INSPECTOR_HTTP_SERVER")
                .env(CHILD, "1")
                .env(
                    "G_RESOURCE_OVERLAYS",
                    format!(
                        "/org/webkit/inspector/UserInterface={}",
                        dir.path().display()
                    ),
                )
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let f = Fixture::new();
        let server = Server::start(|_| {
            page(
                "Ordinary",
                &[],
                r#"<script>
function multiply(a,b){
    let result=a*b;
    return result;
}
function calculate(){document.title=String(multiply(6,7))}
function hot(){let t=performance.now()+15;while(performance.now()<t)Math.random()}
setInterval(hot,35)
</script>"#,
            )
        });
        f.load(&server.base, "Ordinary");
        let first = f.active().view().unwrap();
        assert!(f.browser.new_tab(WorkspaceId::Main, &server.base, false));
        f.browser.command("next_tab");
        let view = f.active().view().unwrap();
        assert!(!Rc::ptr_eq(&first, &view));
        assert!(wait_until(WAIT, || view.web.title().as_deref() == Some("Ordinary")));
        f.browser.show_panels(&view, Some("debug"));
        let p = panel(&view, "debug");
        find::<gtk4::ToggleButton>(&p, Some("local-debugger"))
            .unwrap()
            .set_active(true);
        assert!(
            !webkit6::prelude::WebViewExt::settings(&first.web)
                .unwrap()
                .enables_developer_extras()
        );
        assert!(
            wait_until(WAIT, || view.web.title().as_deref() == Some("verified")),
            "{:?}",
            view.web.title()
        );
        // The second invocation must stay suspended until the dock closes.
        assert!(!wait_until(std::time::Duration::from_millis(500), || view
            .web
            .title()
            .as_deref()
            == Some("42")));
        close_panels(&view);
        assert!(wait_until(WAIT, || view.web.title().as_deref() == Some("42")));
        assert_eq!(first.web.title().as_deref(), Some("Ordinary"));
        assert!(
            !webkit6::prelude::WebViewExt::settings(&view.web)
                .unwrap()
                .enables_developer_extras()
        );
    }
    // scripts/devtools-engine-check.sh supplies the isolated engine transport.
    #[gtk4::test]
    #[ignore = "requires a private network namespace and a dedicated WebKit process"]
    fn engine_breakpoints_steps_and_profiles() {
        let addr = std::env::var("WEBKIT_INSPECTOR_HTTP_SERVER").unwrap();
        let f = Fixture::new();
        let server = Server::start(|_| {
            page(
                "Debug",
                &[],
                r#"<script>
function inner(a) {
  let value = a + 1;
  return value;
}
function run() {
  const n = inner(41);
  document.title = String(n);
}
function hot() { const end=performance.now()+18; while(performance.now()<end) Math.random(); }
setInterval(hot, 45);
</script>"#,
            )
        });
        f.load(&server.base, "Debug");
        let view = f.active().view().unwrap();
        f.browser.show_panels(&view, Some("debug"));
        let book = stack(&view);
        engine::install_for(
            &view,
            &book,
            Some((view.web.uri().unwrap().to_string(), addr)),
        );
        let p = panel(&view, "debug");
        let text = find::<gtk4::TextView>(&p, Some("debug-source"))
            .unwrap()
            .buffer();
        let read = || text.text(&text.start_iter(), &text.end_iter(), false);
        let click = |name| find::<gtk4::Button>(&p, Some(name)).unwrap().emit_clicked();
        assert!(
            wait_until(WAIT, || read().contains("inner(41)")),
            "{}",
            read()
        );
        let line = find::<gtk4::SpinButton>(&p, Some("debug-line")).unwrap();
        line.set_value(7.);
        click("toggle-breakpoint");
        assert!(wait_until(WAIT, || read().contains("●")), "{}", read());
        view.web
            .evaluate_javascript("run()", None, None, gio::Cancellable::NONE, |_| {});
        assert!(
            wait_until(WAIT, || read().contains("#0   run")),
            "{}",
            read()
        );
        click("Debugger.stepInto");
        assert!(
            wait_until(WAIT, || read().contains("#0   inner")),
            "{}",
            read()
        );
        click("Debugger.stepOver");
        assert!(wait_until(WAIT, || line.value_as_int() == 4), "{}", read());
        click("Debugger.stepOut");
        assert!(
            wait_until(WAIT, || read().contains("#0   run")),
            "{}",
            read()
        );
        click("Debugger.resume");
        assert!(wait_until(WAIT, || view.web.title().as_deref() == Some("42")));
        line.set_value(7.);
        click("toggle-breakpoint");
        assert!(wait_until(WAIT, || !read().contains("●")));
        book.set_visible_child_name("performance");
        let p = panel(&view, "performance");
        let buffer = find::<gtk4::TextView>(&p, Some("profile-output"))
            .unwrap()
            .buffer();
        let result = || buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
        let record = find::<gtk4::ToggleButton>(&p, Some("profile-record")).unwrap();
        record.emit_clicked();
        assert!(
            wait_until(WAIT, || result().contains("javascript")
                && result().contains("CPU")
                && !result().contains("(1 samples)")),
            "{}",
            result()
        );
        if let Ok(seconds) = std::env::var("BITTER_PROFILE_TEST_SECONDS") {
            let duration = std::time::Duration::from_secs(seconds.parse().unwrap());
            assert!(
                !wait_until(duration, || !record.is_active()),
                "profiling stopped early"
            );
            assert!(result().contains("hot"), "{}", result());
        }
        record.emit_clicked();
        assert!(
            wait_until(WAIT, || result().contains("hot")),
            "{}",
            result()
        );
        find::<gtk4::Button>(&p, Some("heap-snapshot"))
            .unwrap()
            .emit_clicked();
        assert!(
            wait_until(WAIT, || result().contains("Object")),
            "{}",
            result()
        );
        eprintln!("Engine profile: {}", result());
        close_panels(&view);
    }
    #[gtk4::test]
    fn indexed_pages_are_bounded_and_reset_on_navigation() {
        let f = Fixture::new();
        let server = Server::start(|_| {
            page(
                "Seed",
                &[],
                r#"<script>
        let r=indexedDB.open('books',1);
        r.onupgradeneeded=()=>{let s=r.result.createObjectStore('titles');
        for(let i=0;i<26;i++)s.put({title:'book-'+i,payload:'z'.repeat(100000)},i)};
        r.onsuccess=()=>{r.result.close();document.title='Ready'}
        </script>"#,
            )
        });
        f.load(&server.base, "Ready");
        let view = f.active().view().unwrap();
        f.browser.show_panels(&view, Some("storage"));
        let p = panel(&view, "storage");
        let toggle = find::<gtk4::ToggleButton>(&p, Some("indexed-toggle")).unwrap();
        toggle.set_active(true);
        let text = find::<gtk4::TextView>(&p, Some("indexed-records"))
            .unwrap()
            .buffer();
        let read = || text.text(&text.start_iter(), &text.end_iter(), false);
        assert!(
            wait_until(WAIT, || read().contains("book-24")),
            "{}",
            read()
        );
        assert!(read().len() < 55000 && !read().contains("book-25"));
        find::<gtk4::Button>(&p, Some("indexed-next"))
            .unwrap()
            .emit_clicked();
        assert!(wait_until(WAIT, || read().contains("book-25")
            && !read().contains("book-24")));
        let other = Server::start(|_| page("Empty", &[], ""));
        f.load(&other.base, "Empty");
        assert!(
            wait_until(WAIT, || read().contains("No databases")),
            "{}",
            read()
        );
    }

    #[gtk4::test]
    fn native_picker_and_performance_range_share_the_dock() {
        let f = Fixture::new();
        let server = Server::start(|_| {
            page(
                "Inspect",
                &[],
                "<button style='position:fixed;inset:0'>Pick</button><script>performance.mark('before-capture')</script>",
            )
        });
        f.load(&server.base, "Inspect");
        let view = f.active().view().unwrap();
        f.browser.command("inspect_element");
        let elements = panel(&view, "elements");
        let selector = css_field(&elements, "css-selector-field");
        assert!(wait_until(WAIT, || find::<gtk4::DrawingArea>(
            view.root.upcast_ref(),
            Some("element-picker-surface")
        )
        .is_some_and(|s| s.width() > 0)));
        let surface =
            find::<gtk4::DrawingArea>(view.root.upcast_ref(), Some("element-picker-surface"))
                .unwrap();
        let gesture = surface
            .observe_controllers()
            .iter::<glib::Object>()
            .flatten()
            .find_map(|c| c.downcast::<gtk4::GestureClick>().ok())
            .unwrap();
        gesture.emit_by_name::<()>("released", &[&1i32, &20f64, &20f64]);
        assert!(wait_until(WAIT, || selector.text().contains(":nth-child")));
        assert!(surface.parent().is_none());
        stack(&view).set_visible_child_name("performance");
        let perf = panel(&view, "performance");
        let record = find::<gtk4::ToggleButton>(&perf, Some("performance-record")).unwrap();
        let text = find::<gtk4::TextView>(&perf, None).unwrap().buffer();
        let read = || {
            let report = text.text(&text.start_iter(), &text.end_iter(), false);
            format!("{report}\n{}", timeline(&perf).join("\n"))
        };
        assert!(wait_until(WAIT, || read().contains("before-capture")));
        record.emit_clicked();
        assert!(wait_until(WAIT, || read().contains("0 entries")
            && !read().contains("before-capture")));
        let done = Rc::new(Cell::new(false));
        let ready = done.clone();
        view.web.evaluate_javascript(
            "performance.mark('during-capture'); true",
            None,
            None,
            gio::Cancellable::NONE,
            move |result| ready.set(result.is_ok()),
        );
        assert!(wait_until(WAIT, || done.get()));
        record.emit_clicked();
        assert!(wait_until(WAIT, || read().contains("during-capture")));
        assert!(!read().contains("before-capture"));
        f.browser.command("devtools");
        assert!(!view.recording.get());
    }
    /// The panels' stack of a tab view.
    fn stack(view: &TabView) -> gtk4::Stack {
        view.panels.borrow().as_ref().unwrap().stack.clone()
    }

    /// A panel's page.
    fn panel(view: &TabView, name: &str) -> gtk4::Widget {
        stack(view).child_by_name(name).unwrap()
    }

    /// The first widget below `widget` of type `T`, or named `name`.
    fn find<T: IsA<gtk4::Widget>>(widget: &gtk4::Widget, name: Option<&str>) -> Option<T> {
        let mut child = widget.first_child();
        while let Some(current) = child {
            if name.is_none_or(|name| current.widget_name() == name)
                && let Ok(found) = current.clone().downcast::<T>()
            {
                return Some(found);
            }
            if let Some(found) = find(&current, name) {
                return Some(found);
            }
            child = current.next_sibling();
        }
        None
    }

    /// A text field of the Elements panel.
    fn css_field(page: &gtk4::Widget, name: &str) -> gtk4::Entry {
        find(page, Some(name)).unwrap()
    }

    /// The declarations the Rules list shows, as their tooltips say them.
    fn declarations(page: &gtk4::Widget) -> Vec<String> {
        let rules = find::<gtk4::Stack>(page, Some("css-pages"))
            .and_then(|book| book.child_by_name("rules"));
        let mut child = rules.and_then(|rules| rules.first_child());
        let mut all = Vec::new();
        while let Some(row) = child {
            if let Some(edit) = find::<gtk4::Button>(&row, Some("css-rule")) {
                all.push(edit.tooltip_text().unwrap().to_string());
            }
            child = row.next_sibling();
        }
        all
    }

    /// The entries of the Performance panel, as their tooltips say them.
    fn timeline(page: &gtk4::Widget) -> Vec<String> {
        let mut child =
            find::<gtk4::Box>(page, Some("performance-timeline")).and_then(|b| b.first_child());
        let mut all = Vec::new();
        while let Some(row) = child {
            if row.widget_name() == "timeline-entry" {
                all.push(row.tooltip_text().unwrap().to_string());
            }
            child = row.next_sibling();
        }
        all
    }

    /// The toolbar of a panel's page.
    fn controls(page: &gtk4::Widget) -> gtk4::Widget {
        fn below(widget: &gtk4::Widget) -> Option<gtk4::Widget> {
            let mut child = widget.first_child();
            while let Some(current) = child {
                if current.has_css_class("devtools-toolbar") {
                    return Some(current);
                }
                if let Some(found) = below(&current) {
                    return Some(found);
                }
                child = current.next_sibling();
            }
            None
        }
        below(page).unwrap()
    }

    /// A button of the panels' toolbar.
    fn toolbar_button(view: &TabView, name: &str) -> gtk4::Button {
        let frame = view.panels.borrow().as_ref().unwrap().frame.clone();
        find(frame.upcast_ref(), Some(name)).unwrap()
    }

    fn saved(f: &Fixture) -> InspectorLayout {
        InspectorLayout::open(f.vault.store("inspector.json")).0
    }

    /// The share of the tab the dock's end child takes now.
    fn share(view: &TabView) -> f64 {
        let total = f64::from(dock_length(&view.dock));
        1.0 - f64::from(view.dock.position()) / total
    }

    fn placed(view: &TabView, expected: f64) -> bool {
        !view.placing_inspector.get() && (share(view) - expected).abs() < 0.02
    }

    fn panels_docked(view: &TabView) -> bool {
        view.dock
            .end_child()
            .is_some_and(|child| docked(view, &child))
    }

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

    // Run only for the visual review. Apply density above the dock, as in
    // the browser, so selectors for both toolbars and nested rows match.
    fn review(view: &TabView, label: &str) {
        if std::env::var_os("BITTER_PANEL_SHOTS").is_none() {
            return;
        }
        let style = adw::StyleManager::default();
        let original = style.color_scheme();
        for (theme, scheme) in [
            ("light", adw::ColorScheme::ForceLight),
            ("dark", adw::ColorScheme::ForceDark),
        ] {
            style.set_color_scheme(scheme);
            for density in ["comfortable", "compact", "ultra-compact"] {
                let class = format!("density-{density}");
                view.dock.add_css_class(&class);
                screenshot(&format!("{label}-{theme}-{density}"));
                view.dock.remove_css_class(&class);
            }
        }
        style.set_color_scheme(original);
    }

    #[gtk4::test]
    fn the_panel_header_and_request_split_fit_both_dock_positions() {
        let f = Fixture::new();
        // Give the horizontal split its 1050px without requesting a window
        // wider than the default Weston kiosk output (1280 × 1024).
        f.window.window.set_size_request(1200, 900);
        f.browser.command("toggle_sidebar");
        let site = Server::start(|_| page("Layout", &[], "<p>Layout</p>"));
        f.load(&site.base, "Layout");
        let view = f.active().view().unwrap();
        f.browser.command("show_network");
        let frame = view.panels.borrow().as_ref().unwrap().frame.clone();
        let header = frame
            .first_child()
            .and_downcast::<gtk4::ScrolledWindow>()
            .unwrap();
        let chooser = find::<gtk4::DropDown>(frame.upcast_ref(), Some("devtools-chooser")).unwrap();
        let split = find::<gtk4::Paned>(&panel(&view, "network"), Some("network-split")).unwrap();
        let inspect = toolbar_button(&view, "devtools-move");
        let close = toolbar_button(&view, "devtools-close");
        let preserve = find::<gtk4::CheckButton>(frame.upcast_ref(), Some("devtools-preserve"));
        let preserve = preserve.unwrap();
        let fits = || {
            let a = header.hadjustment();
            a.page_size() > 0.
                && a.upper() <= a.page_size() + 1.
                && inspect.is_mapped()
                && close.is_mapped()
        };
        assert!(wait_until(WAIT, || fits()
            && !chooser.is_visible()
            && split.orientation() == gtk4::Orientation::Horizontal));
        screenshot("network-wide");
        f.browser.command("inspector_side");
        assert!(wait_until(WAIT, || placed(&view, DEFAULT_SHARE)));
        view.dock.set_position(view.dock.width() - 460);
        assert!(wait_until(WAIT, || fits()
            && chooser.is_mapped()
            && split.orientation() == gtk4::Orientation::Vertical));
        chooser.set_selected(2);
        assert_eq!(
            stack(&view).visible_child_name().as_deref(),
            Some("storage")
        );
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            let style = adw::StyleManager::default();
            let previous = style.color_scheme();
            for (theme, scheme) in [
                ("light", adw::ColorScheme::ForceLight),
                ("dark", adw::ColorScheme::ForceDark),
            ] {
                style.set_color_scheme(scheme);
                for density in ["regular", "compact", "ultra-compact"] {
                    let class = format!("density-{density}");
                    frame.add_css_class(&class);
                    screenshot(&format!("storage-side-{theme}-{density}"));
                    frame.remove_css_class(&class);
                }
            }
            style.set_color_scheme(previous);
        }
        stack(&view).set_visible_child_name("network");
        assert_eq!(chooser.selected(), 1);
        f.browser.command("inspector_side");
        assert!(wait_until(WAIT, || fits()
            && !chooser.is_visible()
            && preserve.is_visible()));
        // Half a common screen has room for the tabs too.
        f.browser.command("inspector_side");
        view.dock.set_position(view.dock.width() - 660);
        assert!(wait_until(WAIT, || fits() && !chooser.is_visible()));
        // A log is kept by the Console and the Network only.
        stack(&view).set_visible_child_name("elements");
        assert!(!preserve.is_visible());
    }

    #[test]
    fn a_request_is_named_by_its_file_or_its_host() {
        for (address, name) in [
            (
                "https://site.test/assets/app-4f.js?v=2#top",
                "app-4f.js?v=2",
            ),
            ("https://site.test/blog/", "blog"),
            ("https://site.test/", "site.test"),
            ("http://127.0.0.1:8080/?q=a", "127.0.0.1:8080?q=a"),
            ("data:image/svg+xml;base64,PHN2Zz4=", "data:image/svg+xml,…"),
            ("blob:https://site.test/5e21-a4", "blob:5e21-a4"),
            ("about:srcdoc", "about:srcdoc"),
            ("not an address", "not an address"),
        ] {
            assert_eq!(file_name(address), name, "{address}");
        }
        let long = format!("https://site.test/{}", "é".repeat(900));
        assert_eq!(file_name(&long).chars().count(), 200);
    }

    /// The rules that count are often the last of a large site: YouTube
    /// has 26,000, and reading stopped after 3,000.
    #[gtk4::test]
    fn the_last_rule_of_a_large_stylesheet_is_listed_first() {
        let f = Fixture::new();
        let site = Server::start(|_| {
            let mut css = String::from("body { color: green }");
            for number in 0..12_000 {
                css.push_str(&format!(".unused-{number} {{ margin: 1px }}"));
            }
            css.push_str(r".dark\:text { color: red } body { color: blue; opacity: 0.9 }");
            page(
                "Large",
                &[],
                &format!("<style>{css}</style><body class='dark:text'>Large</body>"),
            )
        });
        f.load(&site.base, "Large");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        assert!(wait_until(WAIT, || declarations(&page).len() == 4));
        let found = declarations(&page);
        for (declaration, expected) in found.iter().zip([
            "Active among matched author rules · color: red",
            "Overridden · color: blue",
            "Active among matched author rules · opacity: 0.9",
            "Overridden · color: green",
        ]) {
            assert!(declaration.starts_with(expected), "{found:?}");
        }
        assert!(
            !find::<gtk4::Label>(&page, Some("css-incomplete"))
                .unwrap()
                .is_visible()
        );
    }

    /// DEV-08.8: the engine says which rules in `@container` and `@scope`
    /// are for the element; the others are not listed, and nothing is
    /// reported as missing.
    #[gtk4::test]
    fn rules_in_container_queries_and_scopes_are_read() {
        let f = Fixture::new();
        let site = Server::start(|_| {
            page(
                "Scopes",
                &[],
                r#"<style>
                main { container: box / inline-size; width: 400px }
                @container box (min-width: 300px) { p { color: red } }
                @container (min-width: 900px) { p { color: orange } }
                @container other (min-width: 1px) { p { color: pink } }
                p { @container (max-width: 500px) { opacity: 0.5 } }
                @scope (main) to (.edge) { p { margin-left: 3px } :scope > p { margin-right: 4px } }
                @scope (.edge) { p { cursor: help } }
                @scope (main) { @container (min-width: 1px) { p { cursor: wait } } }
                @starting-style { p { opacity: 0 } }
                @layer low { @container (min-width: 1px) { p { color: blue } } }
                </style>
                <body><main><p>Text</p><div class="edge"></div></main></body>"#,
            )
        });
        f.load(&site.base, "Scopes");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        let selector = css_field(&page, "css-selector-field");
        selector.set_text("p");
        selector.emit_activate();
        assert!(wait_until(WAIT, || declarations(&page)
            .iter()
            .any(|text| text.contains("cursor"))));
        let mut found = declarations(&page);
        found.sort();
        for (declaration, expected) in found.iter().zip([
            "Active among matched author rules · color: red",
            "Active among matched author rules · cursor: wait",
            "Active among matched author rules · margin-left: 3px",
            "Active among matched author rules · margin-right: 4px",
            "Active among matched author rules · opacity: 0.5",
            "Overridden · color: blue",
        ]) {
            assert!(declaration.starts_with(expected), "{found:?}");
        }
        assert_eq!(found.len(), 6, "{found:?}");
        assert!(
            !find::<gtk4::Label>(&page, Some("css-incomplete"))
                .unwrap()
                .is_visible()
        );
    }

    #[gtk4::test]
    fn rules_use_loaded_cross_origin_css_and_webkit_cascade_order() {
        let f = Fixture::new();
        let external = Server::start(|head| {
            if head.starts_with("GET /clean ") {
                page("Clean", &[], "")
            } else {
                crate::test_support::response(
                    "text/css",
                    &[],
                    r#"
            @layer first, second;
            @layer second { #sample { color: green !important; } }
            @layer first { body { color: blue !important; } }
            #sample { padding: 3px; opacity: 0.4; }
            body { opacity: 0.8; }
            @media not all { body { color: orange; } }
        "#,
                )
            }
        });
        let url = format!("{}/theme.css", external.base);
        let html = format!(
            r#"<link rel="stylesheet" href="{url}">
            <style>body {{ padding-left: 7px !important; }}
            html {{ & > body {{ letter-spacing: 1px; }} }}</style>
            <body id="sample" style="color:red">Cascade</body>"#
        );
        let site = Server::start(move |_| page("Cascade", &[], &html));
        f.load(&site.base, "Cascade");
        let view = f.active().view().unwrap();
        assert!(wait_until(WAIT, || view.stylesheets.find(&url).is_some()));
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        let output = find::<gtk4::TextView>(&page, None).unwrap();
        let heading = || find::<gtk4::Label>(&page, Some("css-external"));
        assert!(
            wait_until(WAIT, || heading().is_some()),
            "{}",
            output.buffer().text(
                &output.buffer().start_iter(),
                &output.buffer().end_iter(),
                false
            )
        );
        assert_eq!(
            heading().unwrap().tooltip_text().as_deref(),
            Some(url.as_str())
        );
        let states = declarations(&page);
        assert_eq!(states.len(), 8, "{states:?}");
        for (i, state) in [
            // The inline style, then the last rule of the source.
            "Overridden · color: red",
            "Active among matched author rules · letter-spacing",
            "Active among matched author rules · padding-left",
            "Overridden · opacity: 0.8",
            "Partly overridden · padding",
            "Active among matched author rules · opacity: 0.4",
            "Active among matched author rules · color: blue",
            "Overridden · color: green",
        ]
        .iter()
        .enumerate()
        {
            assert!(states[i].starts_with(state), "{states:?}");
        }
        let checked = Rc::new(Cell::new(false));
        let done = checked.clone();
        view.web.evaluate_javascript(
            r#"(() => {
                const style = getComputedStyle(document.body);
                if (style.color !== "rgb(0, 0, 255)" || style.opacity !== "0.4" ||
                    style.paddingLeft !== "7px" || style.paddingRight !== "3px" ||
                    document.adoptedStyleSheets.length !== 0) return false;
                try { document.styleSheets[0].cssRules; return false; }
                catch (error) { return error.name === "SecurityError"; }
            })()"#,
            None,
            None,
            gio::Cancellable::NONE,
            move |reply| done.set(reply.is_ok_and(|v| v.to_boolean())),
        );
        assert!(wait_until(WAIT, || checked.get()));
        let full = find::<gtk4::Label>(&page, Some("css-incomplete")).unwrap();
        assert!(!full.is_visible());
        screenshot("cascade");
        view.stylesheets.clear();
        let selector = css_field(&page, "css-selector-field");
        selector.emit_activate();
        assert!(wait_until(WAIT, || full.is_visible() && heading().is_none()));
        assert_eq!(external.requests_for("/theme.css").len(), 1);
        f.load(&format!("{}/clean", external.base), "Clean");
        assert!(view.stylesheets.find(&url).is_none());
    }

    #[gtk4::test]
    fn color_editor_samples_visible_page_and_keeps_alpha() {
        assert!(color::pixel(None, 0.5, 0.5).is_none());
        let f = Fixture::new();
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            crate::style::load();
        }
        f.window.window.set_size_request(1200, 950);
        let site = Server::start(|_| {
            page(
                "Colors",
                &[],
                "<style>html {background-color:#225588} body {color:rgba(100,20,30,0.5)!important}</style><body>Palette</body>",
            )
        });
        f.load(&site.base, "Colors");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        let rule = || find::<gtk4::Button>(&page, Some("css-rule"));
        assert!(wait_until(WAIT, || rule().is_some()));
        let field = css_field(&page, "css-value");
        let editor = find::<gtk4::ScrolledWindow>(&page, Some("color-editor")).unwrap();
        let button = |name: &str| {
            find::<gtk4::Button>(&page, Some(name))
                .unwrap()
                .emit_clicked()
        };
        rule().unwrap().emit_clicked();
        assert!(wait_until(WAIT, || editor.is_mapped()));
        let initial = field.text();
        find::<gtk4::Scale>(&page, Some("color-R"))
            .unwrap()
            .set_value(150.);
        assert!(field.text().starts_with("rgba(150,"));
        button("color-cancel");
        assert_eq!(field.text(), initial);
        assert!(!editor.is_visible());
        rule().unwrap().emit_clicked();
        let sample = find::<gtk4::ToggleButton>(&page, Some("color-sample")).unwrap();
        sample.set_active(true);
        let surface =
            find::<gtk4::DrawingArea>(view.root.upcast_ref(), Some("color-surface")).unwrap();
        let click = surface
            .observe_controllers()
            .into_iter()
            .find_map(|c| c.ok()?.downcast::<gtk4::GestureClick>().ok())
            .unwrap();
        click.emit_by_name::<()>("released", &[&1i32, &100f64, &100f64]);
        assert!(wait_until(WAIT, || !sample.is_active()));
        assert_eq!(field.text(), "rgba(34, 85, 136, 0.500) !important");
        find::<gtk4::Scale>(&page, Some("color-G"))
            .unwrap()
            .set_value(200.);
        screenshot("color-editor");
        button("color-apply");
        assert!(wait_until(WAIT, || declarations(&page)
            .iter()
            .any(|d| d.contains("34, 200, 136"))));
    }

    #[gtk4::test]
    fn rule_toggle_restores_priority_and_parent_values() {
        let f = Fixture::new();
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            crate::style::load();
        }
        f.window.window.set_size_request(1200, 950);
        let site = Server::start(|_| {
            page(
                "Cascade editor",
                &[],
                r#"<style>html{letter-spacing:3px}body:is(.card,#box):where(.card){color:blue!important}.card{color:red}</style><body class="card" id="box">Sample</body>"#,
            )
        });
        f.load(&site.base, "Cascade editor");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        let check = || find::<gtk4::CheckButton>(&page, Some("css-enabled"));
        assert!(wait_until(WAIT, || check().is_some()));
        let score = find::<gtk4::Label>(&page, Some("css-specificity")).unwrap();
        assert_eq!(score.text(), "1–0–1");
        let parent = find::<gtk4::Expander>(&page, Some("css-inherited")).unwrap();
        parent.set_expanded(true);
        screenshot("cascade-editor");
        for (enabled, expected) in [(false, "rgb(255, 0, 0)"), (true, "rgb(0, 0, 255)important")] {
            let old = check().unwrap();
            old.set_active(enabled);
            assert!(wait_until(WAIT, || check()
                .is_some_and(|c| c != old && c.is_active() == enabled)));
            let result = Rc::new(RefCell::new(String::new()));
            let actual = result.clone();
            view.web.evaluate_javascript("getComputedStyle(document.body).color+document.styleSheets[0].cssRules[1].style.getPropertyPriority('color')",None,None,gio::Cancellable::NONE,move |v|{actual.replace(v.unwrap().to_str().to_string());});
            assert!(wait_until(WAIT, || !result.borrow().is_empty()));
            assert_eq!(result.borrow().as_str(), expected);
        }
    }

    #[gtk4::test]
    fn dom_edits_keep_selection_and_undo_the_same_nodes() {
        let f = Fixture::new();
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            crate::style::load();
        }
        f.window.window.set_size_request(1200, 950);
        let site = Server::start(|_| page("DOM editor", &[], "<body><p>First</p></body>"));
        f.load(&site.base, "DOM editor");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        let selector = css_field(&page, "css-selector-field");
        let text = find::<gtk4::Entry>(&page, Some("dom-text")).unwrap();
        find::<gtk4::ToggleButton>(&page, Some("dom-toggle"))
            .unwrap()
            .set_active(true);
        let selected = || find::<gtk4::Button>(&page, Some("dom-selected"));
        assert!(wait_until(WAIT, || selected().is_some()));
        let edit = |op: &str, suffix: &str, expected: &str| {
            let old = selected().unwrap();
            find::<gtk4::Button>(&page, Some(&format!("dom-{op}")))
                .unwrap()
                .emit_clicked();
            assert!(
                wait_until(WAIT, || selected().is_some_and(|b| b != old)
                    && selector.text().ends_with(suffix)),
                "{op}: {}",
                selector.text()
            );
            let ok = Rc::new(Cell::new(false));
            let check = ok.clone();
            view.web.evaluate_javascript(
                "document.body.textContent.trim()",
                None,
                None,
                gio::Cancellable::NONE,
                {
                    let expected = expected.to_string();
                    move |v| check.set(v.unwrap().to_str().as_str() == expected)
                },
            );
            assert!(wait_until(WAIT, || ok.get()), "{op}: {expected}");
        };
        text.set_text("Second");
        edit("add", ":nth-child(2)", "FirstSecond");
        text.set_text("Updated");
        edit("text", ":nth-child(2)", "FirstUpdated");
        edit("up", ":nth-child(1)", "UpdatedFirst");
        screenshot("dom-editor");
        edit("down", ":nth-child(2)", "FirstUpdated");
        edit("remove", ":nth-child(2)", "First");
        edit("undo", ":nth-child(2)", "FirstUpdated");
        edit("undo", ":nth-child(1)", "UpdatedFirst");
        edit("undo", ":nth-child(2)", "FirstUpdated");
        edit("undo", ":nth-child(2)", "FirstSecond");
        edit("undo", ":nth-child(2)", "First");
    }

    /// The rows of the document, one per line, indented by their depth.
    fn outline(page: &gtk4::Widget) -> String {
        let rows = find::<gtk4::Box>(page, Some("dom-tree")).unwrap();
        let mut text = String::new();
        let mut child = rows.first_child();
        while let Some(row) = child {
            let content = row.first_child().unwrap();
            let arrow = content.first_child().and_downcast::<gtk4::Image>().unwrap();
            let label = arrow.next_sibling().and_downcast::<gtk4::Label>().unwrap();
            let arrow = match arrow.icon_name().as_deref() {
                Some("pan-down-symbolic") => "v",
                Some("pan-end-symbolic") => ">",
                _ => " ",
            };
            let depth = content.margin_start() as usize / 14;
            writeln!(text, "{}{arrow} {}", "  ".repeat(depth), label.text()).unwrap();
            child = row.next_sibling();
        }
        text
    }

    /// Runs what a press on a row's arrow runs.
    fn toggle(page: &gtk4::Widget, selector: &str, op: &str, all: bool) {
        find::<gtk4::Box>(page, Some("dom-tree"))
            .unwrap()
            .activate_action(
                "elements.branch",
                Some(&(selector.to_owned(), op.to_owned(), all).to_variant()),
            )
            .unwrap();
    }

    /// The panel once listed `html`, `head` and `body` only, and blamed the
    /// page for an empty field of its own (reported on 2026-12-22).
    #[gtk4::test]
    fn elements_shows_the_whole_document_and_keeps_its_branches() {
        let f = Fixture::new();
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            crate::style::load();
        }
        f.window.window.set_size_request(1200, 950);
        let site = Server::start(|_| {
            crate::test_support::response(
                "text/html; charset=utf-8",
                &[],
                r#"<!DOCTYPE html>
<html lang="pt-BR" class="dark" style="--accent: #e50914">
<head><title>Outline</title><style>
  body { color: red }
    p { margin: 0 }
</style></head>
<body>
  <!-- filters & <b>markup</b> -->
  <div id="root" class="app wide"><main><h1>Filmes &amp; séries</h1><img src="a.png" alt=""><p>One <b>two</b>
     three</p><form><input name="children"><input name="attributes"></form></main></div>
  <ul id="long"></ul>
  <script>const list = document.getElementById("long");
    for (let i = 0; i < 250; i++) list.append(Object.assign(document.createElement("li"), {textContent: "item " + i}));</script>
</body></html>"#,
            )
        });
        f.load(&site.base, "Outline");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        let shows = |expected: &str| {
            assert!(
                wait_until(WAIT, || outline(&page).contains(expected)),
                "no {expected:?} in\n{}",
                outline(&page)
            );
        };
        shows(
            r#"  <!doctype html>
v <html lang="pt-BR" class="dark" style="--accent: #e50914">
  > <head>…</head>
  v <body>
      <!-- filters & <b>markup</b> -->
    v <div id="root" class="app wide">
      v <main>
          <h1>Filmes & séries</h1>
          <img src="a.png" alt>
        v <p>
            One
            <b>two</b>
            three
          </p>
        v <form>
            <input name="children">
            <input name="attributes">
          </form>
        </main>
      </div>
    > <ul id="long">…</ul>
    > <script>…</script>
    </body>
  </html>
"#,
        );
        screenshot("elements-outline");
        review(&view, "elements-outline");
        // Layout shows the whole height of a tall page and has no second
        // set of fields.
        let pages = find::<gtk4::Stack>(&page, Some("css-pages")).unwrap();
        pages.set_visible_child_name("layout");
        let height = find::<gtk4::Entry>(pages.upcast_ref(), Some("box-height")).unwrap();
        assert!(height.text().len() > "1000px".len(), "{}", height.text());
        assert!(height.width_chars() as usize >= height.text().len());
        let decimals = height
            .text()
            .split_once('.')
            .map_or(0, |(_, rest)| rest.len());
        assert!(decimals <= "2px".len(), "{}", height.text());
        let value = css_field(&page, "css-value");
        assert!(wait_until(WAIT, || height.is_mapped() && !value.is_mapped()));
        pages.set_visible_child_name("rules");
        assert!(wait_until(WAIT, || value.is_mapped()));
        // The colors are the theme's, also of the theme chosen meanwhile.
        let style = adw::StyleManager::default();
        let original = style.color_scheme();
        let rows = find::<gtk4::Box>(&page, Some("dom-tree")).unwrap();
        let painted = || {
            let button = find::<gtk4::Button>(rows.upcast_ref(), Some("dom-selected"))?;
            let label = find::<gtk4::Label>(button.upcast_ref(), None)?;
            let attributes = label.attributes()?.attributes();
            let color = attributes
                .iter()
                .find_map(|a| a.downcast_ref::<gtk4::pango::AttrColor>())?
                .color();
            Some(color.red())
        };
        let mut reds = Vec::new();
        for scheme in [adw::ColorScheme::ForceLight, adw::ColorScheme::ForceDark] {
            style.set_color_scheme(scheme);
            let last = reds.last().copied();
            assert!(
                wait_until(WAIT, || painted().is_some() && painted() != last),
                "the tags kept the colors of the other theme"
            );
            let _ = wait_until(Duration::from_millis(200), || false);
            reds.push(painted().unwrap());
        }
        assert!(
            reds[0] < reds[1],
            "darker names on the light theme: {reds:?}"
        );
        style.set_color_scheme(original);

        // Text of a style sheet keeps its lines and its own indentation.
        toggle(&page, ":root>:nth-child(1)", "open", true);
        shows("v <style>\n        body { color: red }\n  p { margin: 0 }\n      </style>");
        // A closed branch and an open one stay so when the panel reads the
        // page again, also after the page moved the element.
        toggle(&page, ":root>:nth-child(2)>:nth-child(1)", "close", false);
        shows(r#"    > <div id="root" class="app wide">…</div>"#);
        let refresh = |view: &TabView| {
            view.web.evaluate_javascript(
                "document.body.append(document.getElementById('root')); root.title = 'moved'",
                None,
                None,
                gio::Cancellable::NONE,
                |_| {},
            );
            css_field(&page, "css-selector-field").emit_activate();
        };
        refresh(&view);
        shows("    > <div id=\"root\" class=\"app wide\" title=\"moved\">…</div>\n    </body>");
        shows("  v <head>");

        // A long list comes in parts, and a selection opens its way there.
        toggle(&page, ":root>:nth-child(2)>:nth-child(1)", "open", false);
        shows("<li>item 199</li>");
        assert!(!outline(&page).contains("item 200"));
        shows(&crate::i18n::tr("Show more of the {count} nodes left").replace("{count}", "50"));
        let selector = css_field(&page, "css-selector-field");
        selector.set_text("#long > :nth-child(230)");
        selector.emit_activate();
        shows("<li>item 229</li>");
        let selected = find::<gtk4::Button>(&page, Some("dom-selected")).unwrap();
        let rows = find::<gtk4::Box>(&page, Some("dom-tree")).unwrap();
        let viewport = rows
            .ancestor(gtk4::Viewport::static_type())
            .and_downcast::<gtk4::Viewport>()
            .unwrap();
        assert!(
            wait_until(WAIT, || selected.compute_bounds(&viewport).is_some_and(
                |at| at.y() >= 0.0 && at.y() < viewport.height() as f32
            )),
            "the selected row is not on screen"
        );

        // A mistake in a field is said in the panel, not as a page error.
        css_field(&page, "css-property").emit_activate();
        let text = find::<gtk4::TextView>(&page, None).unwrap().buffer();
        let read = || text.text(&text.start_iter(), &text.end_iter(), false);
        assert!(
            wait_until(WAIT, || read() == "Enter a CSS property"),
            "{}",
            read()
        );
        assert!(
            outline(&page).contains("item 229"),
            "the document went away"
        );
        let (log, _) = view.diagnostics.get().unwrap();
        let console = format!("{:?}", log.console.list(false).0);
        assert!(!console.contains("Enter a CSS property"), "{console}");
    }

    #[gtk4::test]
    fn overlay_follows_layout_without_touching_the_document() {
        let f = Fixture::new();
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            crate::style::load();
        }
        f.window.window.set_size_request(1200, 940);
        let site = Server::start(|_| {
            page(
                "Overlay",
                &[],
                r#"
        <style>
        body { margin:60px; display:grid; gap:16px; width:540px; grid-template-columns:160px 1fr; grid-template-rows:72px 128px; grid-template-areas:'header header' 'sidebar content'; font:16px sans-serif; }
        div { background:#e2edff; border-radius:6px; padding:14px; color:#17304d; }
        div:first-child { grid-area:header; }
        html { min-height:1800px; }
        </style><body><div>Store</div><div>Categories</div><div>Products</div></body>"#,
            )
        });
        f.load(&site.base, "Overlay");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        let toggle = find::<gtk4::ToggleButton>(&page, Some("layout-toggle")).unwrap();
        assert!(wait_until(WAIT, || toggle.is_mapped()));
        let layer = || find::<gtk4::DrawingArea>(view.root.upcast_ref(), Some("layout-overlay"));
        let geometry = || {
            layer()
                .and_then(|a| a.tooltip_text())
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .unwrap_or(Value::Null)
        };
        toggle.set_active(true);
        assert!(
            wait_until(WAIT, || geometry()["labels"]
                .as_array()
                .is_some_and(|l| l.iter().any(|v| v[2] == "header"))),
            "{}",
            geometry()
        );
        assert!(!layer().unwrap().can_target());
        assert_eq!(geometry()["lines"].as_array().unwrap().len(), 6);
        screenshot("overlay-grid");
        let run = |script: &str| {
            view.web
                .evaluate_javascript(script, None, None, gio::Cancellable::NONE, |_| {})
        };
        run(
            "if(document.body.children.length===3 && document.body.offsetWidth===540) {scrollTo(0,40); document.body.style.width='440px'}",
        );
        assert!(
            wait_until(WAIT, || geometry()["boxes"][0] == json!([60, 20, 440, 216])),
            "active={} layer={} data={}",
            toggle.is_active(),
            layer().is_some(),
            geometry()
        );
        run(
            "document.body.style.display='flex';document.body.style.flexDirection='row-reverse';scrollTo(0,0)",
        );
        assert!(wait_until(WAIT, || geometry()["labels"][0][2] == "main"));
        assert_eq!(geometry()["labels"][1][2], "cross");
        assert_eq!(geometry()["lines"][0][0], 500);
        screenshot("overlay-flex");
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            f.browser.command("inspector_side");
            assert!(wait_until(WAIT, || placed(&view, DEFAULT_SHARE)));
            view.dock.set_position(view.dock.width() - 460);
            toggle.set_active(true);
            assert!(wait_until(WAIT, || geometry()["labels"][0][2] == "main"));
            screenshot("overlay-side");
        }
        toggle.set_active(false);
        assert!(layer().is_none());
        toggle.set_active(true);
        f.load(&format!("{}/next", site.base), "Overlay");
        assert!(wait_until(WAIT, || !toggle.is_active() && layer().is_none()));
        toggle.set_active(true);
        assert!(layer().is_some());
        close_panels(&view);
        assert!(wait_until(WAIT, || layer().is_none()));
    }

    #[gtk4::test]
    fn layout_map_tracks_grid_spans_and_reversed_flex_items() {
        let f = Fixture::new();
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            crate::style::load();
        }
        f.window.window.set_size_request(1200, 950);
        let site = Server::start(|_| {
            page(
                "Layout map",
                &[],
                r#"
            <style>
            body { display:grid; width:310px; grid-template-columns:100px 200px; gap:10px; }
            b { height:40px; background:#93c5fd; } b:first-child { grid-column:span 2; }
            section { grid-column:span 2; display:flex; flex-direction:row-reverse; gap:10px; width:310px; }
            div { display:none; }
            i { width:100px; height:40px; background:#86efac; }
            </style><body><b>Span</b><b>Left</b><b>Right</b>
            <section><i>First</i><i>Second</i></section><div></div></body>"#,
            )
        });
        f.load(&site.base, "Layout map");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        stack(&view).set_visible_child_name("elements");
        let page = panel(&view, "elements");
        let book = find::<gtk4::Stack>(&page, Some("css-pages")).unwrap();
        let map = || find::<gtk4::DrawingArea>(&page, Some("layout-map"));
        let summary = || {
            find::<gtk4::Label>(&page, Some("layout-readout"))
                .unwrap()
                .text()
        };
        assert!(wait_until(WAIT, || map().is_some()));
        book.set_visible_child_name("layout");
        let point = |x: f64, y: f64| {
            assert!(wait_until(WAIT, || map().is_some_and(|m| m.width() > 0)));
            let area = map().unwrap();
            let motion = area
                .observe_controllers()
                .into_iter()
                .find_map(|c| c.ok()?.downcast::<gtk4::EventControllerMotion>().ok())
                .unwrap();
            motion.emit_by_name::<()>(
                "motion",
                &[
                    &(x * f64::from(area.width())),
                    &(y * f64::from(area.height())),
                ],
            );
            summary().to_string()
        };
        assert!(point(0.8, 0.1).contains("#1 b   ·   310.0 × 40.0"));
        assert!(point(0.8, 0.5).contains("#3 b   ·   200.0 × 40.0"));
        assert!(point(105. / 310., 0.5).starts_with("Grid"));
        screenshot("grid-map");
        let selector = css_field(&page, "css-selector-field");
        selector.set_text("section");
        selector.emit_activate();
        assert!(wait_until(WAIT, || map().is_some() && summary().starts_with("Flexbox")));
        assert!(point(0.9, 0.5).contains("#1 i   ·   100.0 × 40.0 px   ·   x 210.0"));
        assert!(point(0.45, 0.5).contains("#2 i"));
        screenshot("flex-map");
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            f.browser.command("inspector_side");
            assert!(wait_until(WAIT, || placed(&view, DEFAULT_SHARE)));
            view.dock.set_position(view.dock.width() - 460);
            screenshot("flex-side");
        }
        selector.set_text("div");
        selector.emit_activate();
        assert!(wait_until(WAIT, || map().is_none()
            && book.child_by_name("layout").is_some()));
    }

    #[gtk4::test]
    fn native_panels_follow_their_tab_and_stop_recording() {
        let f = Fixture::new();
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            crate::style::load();
            f.window.window.set_size_request(1200, 980);
        }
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
                    r#"<style>#go { color: #123456; display: grid; grid-template-columns: 20px 30px; padding: 4px; }</style><button id="go">Go</button><script>for(let i=0;i<2;i++)console.warn("panel warning");fetch('/data').then(r=>r.json()).then(d=>console.info(d));</script>"#,
                )
            }
        });
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        assert!(panels_docked(&view));
        let book = stack(&view);
        f.browser.command("diagnostics");
        assert_eq!(stack(&view), book);
        assert!(panels_docked(&view));
        // The New Tab page is the browser's own: nothing to inspect.
        let body = book.parent().and_downcast::<gtk4::Stack>().unwrap();
        assert_eq!(body.visible_child_name().as_deref(), Some("nothing"));
        let log = &view.diagnostics.get().unwrap().0;
        f.load(&site.base, "Diagnostics");
        assert!(view.agent.get().is_none());
        assert_eq!(body.visible_child_name().as_deref(), Some("panels"));
        assert!(wait_until(WAIT, || render(log, false, "", false).contains("answer")));
        assert!(render(log, false, "warn", false).contains("×2"));
        let console = panel(&view, "console");
        // The list replaces the empty state once something is logged.
        let content = find::<gtk4::Stack>(&console, Some("console-content")).unwrap();
        assert!(wait_until(WAIT, || content.visible_child_name().as_deref()
            == Some("list")));
        let input = find::<gtk4::TextView>(&console, Some("console-input")).unwrap();
        // Enter in the input line, as the person presses it.
        let enter = |code: &str| {
            input.buffer().set_text(code);
            let keys = input
                .observe_controllers()
                .into_iter()
                .filter_map(|c| c.ok()?.downcast::<gtk4::EventControllerKey>().ok())
                .find(|keys| keys.propagation_phase() == gtk4::PropagationPhase::Capture)
                .unwrap();
            keys.emit_by_name::<bool>(
                "key-pressed",
                &[
                    &glib::translate::IntoGlib::into_glib(gtk4::gdk::Key::Return),
                    &0u32,
                    &gtk4::gdk::ModifierType::empty(),
                ],
            );
        };
        // The input line's commands and results stay in the panel.
        let lines = view.panels.borrow().as_ref().unwrap().keep[0]
            .clone()
            .downcast::<super::super::console_panel::Console>()
            .unwrap();
        enter("6 * 7");
        assert!(wait_until(WAIT, || lines
            .list
            .visible()
            .iter()
            .any(|m| m.level == "‹" && m.text == "42")));
        enter("({ answer: 42 })");
        assert!(wait_until(WAIT, || lines
            .list
            .visible()
            .iter()
            .any(|m| m.level == "‹" && m.text.contains("answer"))));
        assert!(
            log.console
                .list(false)
                .0
                .iter()
                .all(|m| m.level != "‹" && m.level != "›")
        );
        drop(lines);
        screenshot("console");
        review(&view, "console");
        book.set_visible_child_name("network");
        assert!(wait_until(WAIT, || render(log, true, "/data", true).contains("answer")));
        let details = render(log, true, "/data", true);
        assert!(
            details.contains("200")
                && details.contains("received")
                && !details.contains("hidden=secret"),
            "{details}"
        );
        assert!(network_rows(log).iter().any(|r| r["status"] == 200));
        let row = controls(&panel(&view, "network"));
        let filter = row
            .first_child()
            .unwrap()
            .downcast::<gtk4::SearchEntry>()
            .unwrap();
        filter.set_text("/data");
        find::<gtk4::CheckButton>(&row, None)
            .unwrap()
            .set_active(true);
        let clear = find::<gtk4::Button>(&row, Some("network-clear")).unwrap();
        // *Export*, *Copy as HAR*.
        let page = panel(&view, "network");
        review(&view, "network");
        page.clipboard().set_text("");
        page.activate_action("network.copy-har", None).unwrap();
        let copied = Rc::new(RefCell::new(String::new()));
        let reply = copied.clone();
        page.clipboard()
            .read_text_async(gio::Cancellable::NONE, move |s| {
                reply.replace(s.unwrap().unwrap().to_string());
            });
        assert!(wait_until(WAIT, || !copied.borrow().is_empty()));
        let har: Value = serde_json::from_str(&copied.borrow()).unwrap();
        assert_eq!(har["log"]["version"], "1.2");
        assert!(!copied.borrow().contains("hidden=secret"));
        screenshot("network");
        clear.emit_clicked();
        // *Clear* empties the panel, not the recorder (DEV-05.2).
        assert!(!log.network.list(false).0.is_empty());
        // An empty list says so.
        let content =
            find::<gtk4::Stack>(&panel(&view, "network"), Some("network-content")).unwrap();
        assert!(wait_until(WAIT, || content.visible_child_name().as_deref()
            == Some("empty")));
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            // Let the Copy as HAR notification expire before the next panel.
            let _ = wait_until(Duration::from_secs(5), || false);
            book.set_visible_child_name("storage");
            review(&view, "storage");
        }
        for (label, expected) in [("elements", "BODY"), ("performance", "/data")] {
            book.set_visible_child_name(label);
            let page = panel(&view, label);
            let text = find::<gtk4::TextView>(&page, None).unwrap();
            let read = || {
                let b = text.buffer();
                let report = b.text(&b.start_iter(), &b.end_iter(), false);
                format!("{report}\n{}", timeline(&page).join("\n"))
            };
            assert!(wait_until(WAIT, || read().contains(expected)), "{}", read());
            if label == "elements" {
                let selected = find::<gtk4::Button>(&page, Some("dom-selected")).unwrap();
                let child = selected
                    .next_sibling()
                    .unwrap()
                    .downcast::<gtk4::Button>()
                    .unwrap();
                child.emit_clicked();
                assert!(wait_until(WAIT, || read().contains("BUTTON")));
                let key = css_field(&page, "css-property");
                let value = css_field(&page, "css-value");
                let pages = find::<gtk4::Stack>(&page, Some("css-pages")).unwrap();
                let rules = pages.child_by_name("rules").unwrap();
                assert!(find::<gtk4::DrawingArea>(&rules, Some("css-swatch")).is_some());
                find::<gtk4::Button>(&rules, Some("css-rule"))
                    .unwrap()
                    .emit_clicked();
                assert_eq!(key.text(), "color");
                screenshot("rules");
                review(&view, "rules");
                pages.set_visible_child_name("layout");
                let layout = pages.child_by_name("layout").unwrap();
                assert_eq!(layout.widget_name(), "css-box-model");
                let left = find::<gtk4::Entry>(&layout, Some("box-padding-left")).unwrap();
                let right = find::<gtk4::Entry>(&layout, Some("box-padding-right")).unwrap();
                // An odd width leaves one pixel more on one side.
                assert!(wait_until(WAIT, || left.width() > 0
                    && left.width().abs_diff(right.width()) <= 1));
                let l = left.compute_bounds(&layout).unwrap();
                let r = right.compute_bounds(&layout).unwrap();
                assert!((l.x() + r.x() + r.width() - layout.width() as f32).abs() <= 1.);
                screenshot("box-model");
                review(&view, "layout");
                left.set_text("12");
                left.emit_activate();
                let written = |text: &str| declarations(&page).iter().any(|d| d.contains(text));
                assert!(wait_until(WAIT, || written("padding-left: 12px")));
                pages.set_visible_child_name("computed");
                let color = find::<gtk4::Button>(&page, Some("css-color")).unwrap();
                color.emit_clicked();
                assert_eq!(key.text(), "color");
                value.set_text("red");
                find::<gtk4::Button>(&page, Some("css-set"))
                    .unwrap()
                    .emit_clicked();
                let marker = "color: red";
                assert!(wait_until(WAIT, || written(marker)), "{}", read());
                screenshot(label);
                find::<gtk4::Button>(&page, Some("css-remove"))
                    .unwrap()
                    .emit_clicked();
                assert!(wait_until(WAIT, || !written(marker)));
                assert_eq!(value.text(), "");
            } else {
                let event = find::<gtk4::Button>(&page, Some("timeline-entry")).unwrap();
                event.emit_clicked();
                assert!(read().contains("Duration") && read().contains("Transferred:"));
                review(&view, "performance");
                screenshot(label);
            }
        }
        toolbar_button(&view, "devtools-close").emit_clicked();
        assert!(view.panels.borrow().is_none());
        assert!(view.dock.end_child().is_none());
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
        close_panels(&view);
        assert!(!view.recording.get());
    }

    /// DEV-08.1: the panels open in the tab's dock with the tab and size
    /// they had last and a restart on the same profile finds both again.
    #[gtk4::test]
    fn the_panels_dock_and_keep_their_tab_and_size_after_a_restart() {
        let f = Fixture::new();
        f.window.window.set_size_request(1200, 900);
        let site = Server::start(|_| page("Docked", &[], "<p>docked</p>"));
        f.load(&site.base, "Docked");
        let view = f.active().view().unwrap();
        assert!(wait_until(WAIT, || view.web.height() >= 700));

        f.browser.command("diagnostics");
        assert!(panels_docked(&view));
        assert!(super::super::inspector::inspector_open(&view));
        assert_eq!(view.dock.orientation(), gtk4::Orientation::Vertical);
        assert_eq!(
            stack(&view).visible_child_name().as_deref(),
            Some("console")
        );
        assert!(
            wait_until(WAIT, || placed(&view, DEFAULT_SHARE)),
            "share {}",
            share(&view)
        );

        // Another tab and another size, kept for the profile.
        stack(&view).set_visible_child_name("storage");
        assert_eq!(saved(&f).panel(), "storage");
        let half = dock_length(&view.dock) / 2;
        view.dock.set_position(half);
        assert!(wait_until(WAIT, || (saved(&f).share(Side::Bottom) - 0.5)
            .abs()
            < 0.02));

        // Switching panels keeps the same dock and recorder.
        let previous = stack(&view);
        let frame = view.panels.borrow().as_ref().unwrap().frame.clone();
        let preserve = find::<gtk4::CheckButton>(frame.upcast_ref(), None).unwrap();
        preserve.set_active(true);
        let log = &view.diagnostics.get().unwrap().0;
        view.web.evaluate_javascript(
            "console.warn('keep-this-message')",
            None,
            None,
            gio::Cancellable::NONE,
            |_| {},
        );
        assert!(wait_until(WAIT, || render(
            log,
            false,
            "keep-this-message",
            false
        )
        .contains("keep-this-message")));
        stack(&view).set_visible_child_name("debug");
        assert!(view.recording.get());
        stack(&view).set_visible_child_name("storage");
        f.browser.command("diagnostics");
        assert!(panels_docked(&view));
        assert_eq!(stack(&view), previous);
        assert!(preserve.is_active());
        assert!(render(log, false, "keep-this-message", false).contains("keep-this-message"));

        assert!(panels_docked(&view));
        assert_eq!(
            stack(&view).visible_child_name().as_deref(),
            Some("storage")
        );
        assert!(
            wait_until(WAIT, || placed(&view, 0.5)),
            "share {}",
            share(&view)
        );
        screenshot("dock");

        // A restart on the same profile.
        let again = f.reopen();
        again.window.window.set_size_request(1200, 900);
        again.load(&site.base, "Docked");
        let view = again.active().view().unwrap();
        assert!(view.panels.borrow().is_none());
        again.browser.command("diagnostics");
        assert!(panels_docked(&view));
        assert_eq!(
            stack(&view).visible_child_name().as_deref(),
            Some("storage")
        );
        assert!(
            wait_until(WAIT, || placed(&view, 0.5)),
            "share {}",
            share(&view)
        );

        // The other side keeps its own size.
        again.browser.command("inspector_side");
        assert_eq!(view.dock.orientation(), gtk4::Orientation::Horizontal);
        assert!(panels_docked(&view));
        assert!(
            wait_until(WAIT, || placed(&view, DEFAULT_SHARE)),
            "share {}",
            share(&view)
        );
        assert_eq!(saved(&again).side(), Side::Right);
        close_panels(&view);
        assert!(view.dock.end_child().is_none());
    }

    /// DEV-08.2: Show Console, Show Network and Show Storage open the dock
    /// on their panel and move the focus into it, from the command palette
    /// and from their keys, whether the dock is closed, open on another
    /// panel. Open Bitter DevTools keeps
    /// opening the panel shown last.
    #[gtk4::test]
    fn each_panel_opens_from_the_palette_and_from_its_shortcut() {
        let f = Fixture::new();
        f.window.window.set_size_request(1200, 900);
        let site = Server::start(|_| page("Panels", &[], "<p>panels</p>"));
        f.load(&site.base, "Panels");
        let view = f.active().view().unwrap();
        assert!(wait_until(WAIT, || view.web.height() >= 700));
        let window = f.window.window.clone();
        let focused = |name: &str| {
            let page = panel(&view, name);
            gtk4::prelude::GtkWindowExt::focus(&window)
                .is_some_and(|focus| focus == page || focus.is_ancestor(&page))
        };
        let shows = |name: &str| {
            panels_docked(&view)
                && stack(&view).visible_child_name().as_deref() == Some(name)
                && saved(&f).panel() == name
        };
        // Each command, its title in the palette, its panel and its keys
        // as X key names.
        let commands = [
            (
                "show_console",
                "Show Console",
                "console",
                "j",
                &["Control_L", "Shift_L"][..],
            ),
            (
                "show_network",
                "Show Network",
                "network",
                "e",
                &["Control_L", "Shift_L"][..],
            ),
            (
                "show_storage",
                "Show Storage",
                "storage",
                "F9",
                &["Shift_L"][..],
            ),
        ];

        // From the palette: the first one with the dock closed, the others
        // with the panels open on another panel.
        assert!(view.panels.borrow().is_none());
        for (id, title, name, _, _) in commands {
            assert_eq!(f.browser.palette.run(title), Some(id));
            assert!(!f.browser.palette_is_open());
            assert!(shows(name), "{title} did not show {name}");
            assert!(wait_until(WAIT, || focused(name)), "{title}: focus");
        }
        // Open Bitter DevTools shows the panel shown last.
        close_panels(&view);
        assert_eq!(
            f.browser.palette.run("Open Bitter DevTools"),
            Some("diagnostics")
        );
        assert!(shows("storage"));

        f.browser.command("inspect_element");
        assert!(shows("elements"));
        f.browser.command("show_network");
        assert!(shows("network"));
        close_panels(&view);

        // From the keys, as the application's accelerators. The window
        // actions carry them; real key presses need X Test.
        let app = window.application().unwrap();
        for (id, _, _, _, _) in commands {
            let defaults = crate::commands::find(id).unwrap().accelerators;
            let accels = app.accels_for_action(&format!("win.{id}"));
            let accels: Vec<_> = accels
                .iter()
                .map(|a| crate::commands::normalize(a))
                .collect();
            let defaults: Vec<_> = defaults
                .iter()
                .map(|a| crate::commands::normalize(a))
                .collect();
            assert_eq!(accels, defaults, "{id}");
        }
        if crate::test_support::skipped_on_wayland("shortcuts need real keys, through X Test") {
            return;
        }
        let input = crate::automation::xinput::XInput::open().expect("X Test");
        // The test display has no window manager: the window is at its
        // origin, raised above the windows earlier tests left, and takes
        // the keyboard from the X server before the keys are pressed.
        window.present();
        for (_, title, name, key, modifiers) in commands {
            input.focus_at(20, 20);
            assert!(
                wait_until(WAIT, || window.is_active()),
                "{title}: no keyboard"
            );
            view.web.grab_focus();
            assert!(input.key(key, modifiers), "{title}: no key {key}");
            assert!(
                wait_until(WAIT, || shows(name)),
                "{title}: its keys did not show {name}"
            );
            assert!(wait_until(WAIT, || focused(name)), "{title}: focus");
            close_panels(&view);
        }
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
    pub(in crate::window) fn median_ms(mut run: impl FnMut()) -> f64 {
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
            assert!(panels_docked(&view));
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
            close_panels(&view);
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
