//! Bitter DevTools: the native Console, Network, Storage, Elements and
//! Performance panels of a tab, in the tab's dock where the Web Inspector
//! docks. The full Web Inspector remains available on F12 and from the
//! panels' toolbar; one of the two holds the dock at a time.
use super::inspector::place;
use super::*;
use crate::webview::agent_log::{AgentLog, ConsoleMessage, clip};
use crate::webview::tab::DevtoolsPanels;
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

/// The panel's text; tests and the measurement read it.
#[cfg(test)]
fn render(log: &AgentLog, network: bool, filter: &str, details: bool) -> String {
    render_counted(log, network, filter, details).0
}

/// The panel's text, the number of rows the filter leaves and the number
/// of rows the recorder holds.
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
                out.push_str("Filter to narrow these results.");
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
fn empty_state(icon: &str, title: &str, description: &str) -> adw::StatusPage {
    let page = adw::StatusPage::builder()
        .icon_name(icon)
        .title(title)
        .description(description)
        .vexpand(true)
        .build();
    page.add_css_class("compact");
    page
}

/// A button of an empty state.
fn empty_action(page: &adw::StatusPage, label: &str) -> gtk4::Button {
    let button = gtk4::Button::builder()
        .label(label)
        .halign(gtk4::Align::Center)
        .build();
    button.add_css_class("pill");
    page.set_child(Some(&button));
    button
}

/// A button with an icon only: its tooltip is its accessible name.
fn icon_button(icon: &str, tooltip: &str) -> gtk4::Button {
    let button = gtk4::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .build();
    button.add_css_class("flat");
    button.update_property(&[gtk4::accessible::Property::Label(tooltip)]);
    button
}

/// A row of a panel's controls.
fn toolbar() -> gtk4::Box {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    row.add_css_class("devtools-toolbar");
    row
}

/// A toolbar that scrolls sideways when the dock is narrower than its
/// controls, so the panels take any size the person gives the dock.
fn scrolling(row: &gtk4::Box) -> gtk4::ScrolledWindow {
    gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::External)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .propagate_natural_height(true)
        .child(row)
        .build()
}

fn log_panel(view: &Rc<TabView>, log: &Rc<AgentLog>, network: bool) -> gtk4::Box {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let row = toolbar();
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
        let button = match *name {
            "Copy" => icon_button("edit-copy-symbolic", "Copy"),
            "Clear" => icon_button("edit-clear-all-symbolic", "Clear"),
            _ => {
                let button = gtk4::Button::with_label(name);
                button.add_css_class("flat");
                button
            }
        };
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
    page.append(&scrolling(&row));
    // The list, or the empty state that stands for it.
    let content = gtk4::Stack::new();
    content.add_named(&scroll, Some("list"));
    let empty = if network {
        empty_state(
            "network-transmit-receive-symbolic",
            "No requests",
            "Requests this tab makes from now on appear here. Reload the page to record its own.",
        )
    } else {
        empty_state(
            "text-x-generic-symbolic",
            "No messages",
            "Messages this page logs from now on appear here. Reload the page to see what it logs while loading.",
        )
    };
    let web = view.web.downgrade();
    empty_action(&empty, "Reload").connect_clicked(move |_| {
        if let Some(web) = web.upgrade() {
            web.reload();
        }
    });
    content.add_named(&empty, Some("empty"));
    let unmatched = empty_state("edit-find-symbolic", "No matches", "");
    let clearing = filter.downgrade();
    empty_action(&unmatched, "Clear Filter").connect_clicked(move |_| {
        if let Some(filter) = clearing.upgrade() {
            filter.set_text("");
        }
    });
    content.add_named(&unmatched, Some("unmatched"));
    content.set_visible_child_name("empty");
    page.append(&content);
    if !network {
        let input = gtk4::Entry::builder()
            .placeholder_text("Evaluate JavaScript in this tab   ↵")
            .margin_start(6)
            .margin_end(6)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        input.add_css_class("monospace");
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
            let filter = filter.text();
            let (value, shown, total) = render_counted(&log, network, &filter, details.is_active());
            let state = if total == 0 {
                "empty"
            } else if shown == 0 {
                unmatched.set_description(Some(&glib::markup_escape_text(&format!(
                    "Nothing matches “{filter}”."
                ))));
                "unmatched"
            } else {
                "list"
            };
            show(&text, &value);
            content.set_visible_child_name(state);
        }
        glib::ControlFlow::Continue
    });
    page
}

const INSPECT: &str = include_str!("inspect.js");

fn inspection_panel(view: &Rc<TabView>, panel: &'static str) -> gtk4::Box {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let controls = toolbar();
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
    // Storage that could not be read says so in place of the text.
    let content = gtk4::Stack::new();
    content.add_named(&scroll, Some("text"));
    let failed = empty_state("dialog-warning-symbolic", "Storage not read", "");
    content.add_named(&failed, Some("failed"));
    let retry = empty_action(&failed, "Try Again");
    let generation = Rc::new(Cell::new(0u64));
    let web = view.web.downgrade();
    let output = text.downgrade();
    let shown = content.downgrade();
    let failure = failed.downgrade();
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
        let (shown, failure) = (shown.clone(), failure.clone());
        web.evaluate_javascript(
            &script,
            Some("bitter-inspection"),
            None,
            gio::Cancellable::NONE,
            move |reply| {
                if latest.get() != current || weak.upgrade().is_none_or(|w| w.uri() != uri) {
                    return;
                }
                let (Some(content), Some(failed)) = (shown.upgrade(), failure.upgrade()) else {
                    return;
                };
                match reply {
                    Ok(result) => {
                        show(&text, &result.to_str());
                        content.set_visible_child_name("text");
                    }
                    Err(err) if panel == "Storage" => {
                        failed.set_description(Some(&glib::markup_escape_text(&err.to_string())));
                        content.set_visible_child_name("failed");
                    }
                    Err(err) => show(&text, &err.to_string()),
                }
            },
        );
    });
    for (label, action) in [("Refresh", "read"), ("Set", "set"), ("Remove", "remove")] {
        if panel == "Performance" && action != "read" {
            continue;
        }
        let button = if action == "read" {
            icon_button("view-refresh-symbolic", label)
        } else {
            let button = gtk4::Button::with_label(label);
            button.add_css_class("flat");
            button
        };
        let run = inspect.clone();
        button.connect_clicked(move |_| run(action));
        controls.append(&button);
    }
    let run = inspect.clone();
    retry.connect_clicked(move |_| run("read"));
    page.append(&scrolling(&controls));
    page.append(&content);
    page.connect_map(move |_| inspect("read"));
    let weak = text.downgrade();
    let shown = content.downgrade();
    let handler = Cell::new(Some(view.web.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Started
            && let (Some(text), Some(content)) = (weak.upgrade(), shown.upgrade())
        {
            show(&text, "Page changed. Refresh to inspect it.");
            content.set_visible_child_name("text");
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
const PANELS: [(&str, &str); 5] = [
    ("console", "Console"),
    ("network", "Network"),
    ("storage", "Storage"),
    ("elements", "Elements"),
    ("performance", "Performance"),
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
        log.console.list(true);
        log.network.list(true);
        log.sent.borrow_mut().clear();
    }
}

impl Browser {
    /// Opens Bitter DevTools of a tab in its dock, on the side and at the
    /// size the dock had last, with `panel` shown, or the panel shown
    /// last. When the panels are open already, shows `panel`. Either way
    /// the focus moves into the panel.
    pub(super) fn show_panels(self: &Rc<Self>, view: &Rc<TabView>, panel: Option<&str>) {
        if let Some(panels) = view.panels.borrow().as_ref() {
            if let Some(panel) = panel {
                panels.stack.set_visible_child_name(panel);
            }
            if let Some(page) = panels.stack.visible_child() {
                page.child_focus(gtk4::DirectionType::TabForward);
            }
            return;
        }
        // The panels take the dock's place from the inspector.
        if view.dock.end_child().is_some()
            && let Some(inspector) = view.web.inspector()
        {
            inspector.close();
        }
        let log = self.start_diagnostics(view);
        Self::observe_current_page(view);
        let stack = gtk4::Stack::builder().vexpand(true).hexpand(true).build();
        for (name, title) in PANELS {
            let page = match name {
                "console" => log_panel(view, &log, false),
                "network" => log_panel(view, &log, true),
                _ => inspection_panel(view, title),
            };
            stack.add_titled(&page, Some(name), title);
        }
        let saved = self.inspector_layout.borrow().panel().to_owned();
        if stack.child_by_name(&saved).is_some() {
            stack.set_visible_child_name(&saved);
        }
        let weak = Rc::downgrade(self);
        stack.connect_visible_child_name_notify(move |stack| {
            if let (Some(browser), Some(name)) = (weak.upgrade(), stack.visible_child_name())
                && let Err(error) = browser.inspector_layout.borrow_mut().set_panel(&name)
            {
                tracing::warn!("Could not save the panel shown last: {error}");
            }
        });
        // Asked for by its command: kept as the panel shown last.
        if let Some(panel) = panel {
            stack.set_visible_child_name(panel);
        }

        let bar = toolbar();
        bar.append(&gtk4::StackSwitcher::builder().stack(&stack).build());
        bar.append(&gtk4::Box::builder().hexpand(true).build());
        let preserve = gtk4::CheckButton::with_label("Preserve log");
        bar.append(&preserve);
        let keep = preserve.downgrade();
        let observed = log.clone();
        let ordinary = view.agent.get().is_none();
        let mut handlers = vec![view.web.connect_load_changed(move |_, event| {
            if ordinary
                && event == webkit6::LoadEvent::Started
                && keep.upgrade().is_some_and(|p| !p.is_active())
            {
                observed.console.list(true);
                observed.network.list(true);
                observed.sent.borrow_mut().clear();
            }
        })];
        let inspect = gtk4::Button::builder()
            .label("Web Inspector")
            .tooltip_text("Open the Web Inspector in this dock")
            .build();
        inspect.add_css_class("flat");
        inspect.set_widget_name("devtools-inspector");
        let tab = Rc::downgrade(view);
        inspect.connect_clicked(move |_| {
            let Some(view) = tab.upgrade() else {
                return;
            };
            close_panels(&view);
            if let Some(inspector) = view.web.inspector() {
                inspector.show();
            }
        });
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
                "Bitter DevTools reads web pages. This tab shows a page of the browser itself.",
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
        frame.append(&scrolling(&bar));
        frame.append(&body);
        view.placing_inspector.set(true);
        view.dock.set_end_child(Some(&frame));
        view.panels.replace(Some(DevtoolsPanels {
            frame,
            stack: stack.clone(),
            handlers,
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
mod tests {
    use super::super::browser_tests::{Fixture, WAIT};
    use super::super::inspector::dock_length;
    use super::*;
    use crate::test_support::{Server, page, wait_until};
    use bitter_core::inspector_layout::{DEFAULT_SHARE, InspectorLayout, Side};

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
        let content = find::<gtk4::Stack>(&console, None).unwrap();
        assert!(wait_until(WAIT, || content.visible_child_name().as_deref()
            == Some("list")));
        let input = console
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
        filter
            .next_sibling()
            .unwrap()
            .downcast::<gtk4::CheckButton>()
            .unwrap()
            .set_active(true);
        let clear = row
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
        // An empty list says so.
        let content = find::<gtk4::Stack>(&panel(&view, "network"), None).unwrap();
        assert!(wait_until(WAIT, || content.visible_child_name().as_deref()
            == Some("empty")));
        for (i, label, expected) in [
            (2, "elements", "BUTTON"),
            (3, "storage", "local"),
            (4, "performance", "/data"),
        ] {
            book.set_visible_child_name(label);
            let page = panel(&view, label);
            let text = find::<gtk4::TextView>(&page, None).unwrap();
            let read = || {
                let b = text.buffer();
                b.text(&b.start_iter(), &b.end_iter(), false).to_string()
            };
            assert!(wait_until(WAIT, || read().contains(expected)), "{}", read());
            if i != 4 {
                let row = controls(&page);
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
    /// they had last, the Web Inspector takes their place from their
    /// toolbar, and a restart on the same profile finds both again.
    #[gtk4::test]
    fn the_panels_dock_and_keep_their_tab_and_size_after_a_restart() {
        let f = Fixture::new();
        // WebKit docks the inspector only beside a page that has room.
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

        // The Web Inspector takes the dock from the panels, at their size.
        toolbar_button(&view, "devtools-inspector").emit_clicked();
        assert!(view.panels.borrow().is_none());
        assert!(!view.recording.get());
        let inspector = view.web.inspector().unwrap();
        assert!(
            wait_until(WAIT, || view.dock.end_child().is_some()
                && view.dock.end_child()
                    == inspector.web_view().map(|web| web.upcast())),
            "the inspector did not dock"
        );
        assert!(
            wait_until(WAIT, || placed(&view, 0.5)),
            "share {}",
            share(&view)
        );

        // And the panels take it back; the inspector closes.
        f.browser.command("diagnostics");
        assert!(panels_docked(&view));
        assert!(wait_until(WAIT, || !inspector
            .web_view()
            .is_some_and(|web| web.is_visible())));
        // WebKit's word that the inspector closed leaves the panels alone.
        wait_until(Duration::from_millis(500), || false);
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
    /// panel or held by the Web Inspector. Open Bitter DevTools keeps
    /// opening the panel shown last.
    #[gtk4::test]
    fn each_panel_opens_from_the_palette_and_from_its_shortcut() {
        let f = Fixture::new();
        // WebKit docks the inspector only beside a page that has room.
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

        // The Web Inspector gives the dock back to the panel asked for,
        // once it has docked. One still opening when the test ends and
        // its page's process is ended crashes WebKitGTK 2.52 (BACKLOG.md,
        // "Engine limits").
        toolbar_button(&view, "devtools-inspector").emit_clicked();
        assert!(view.panels.borrow().is_none());
        let inspector = view.web.inspector().unwrap();
        assert!(
            wait_until(WAIT, || view.dock.end_child().is_some()
                && view.dock.end_child()
                    == inspector.web_view().map(|web| web.upcast())),
            "the inspector did not dock"
        );
        f.browser.command("show_network");
        assert!(shows("network"));
        assert!(wait_until(WAIT, || !inspector
            .web_view()
            .is_some_and(|web| web.is_visible())));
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
