//! What an automation client may do with the window: the browser's side
//! of the calls in `bitter_agent::protocol`.
//!
//! A client works with web pages only. The browser's own pages
//! (`bitter://`) hold the person's history, bookmarks and settings, with
//! actions on them, so a client can neither open nor read them.

use super::Browser;
use crate::webview::tab::{Tab, TabView};
use bitter_agent::base64;
use bitter_agent::protocol::{
    Call, Condition, DEFAULT_TIMEOUT_MS, ErrorKind, Format, PROTOCOL_VERSION, RpcError, Target,
};
use bitter_core::session::WorkspaceId;
use futures_channel::oneshot;
use gtk4::glib;
use gtk4::prelude::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::time::{Duration, Instant};
use webkit6::prelude::*;

/// The script world of the page scripts: it shares the document with the
/// page, not the page's JavaScript objects.
const WORLD: &str = "BitterAgent";
const PAGE_SCRIPT: &str = include_str!("../automation/page.js");

/// How many characters of a tab's id a client sees.
const SHORT_ID: usize = 8;
/// How long a load may take to begin after it was asked for.
const LOAD_START: Duration = Duration::from_millis(1500);
/// How long a click or a key gets to start a navigation.
const ACTION_START: Duration = Duration::from_millis(250);
/// The largest picture sent to a client, in bytes of PNG.
const MAX_SCREENSHOT_BYTES: usize = 32 * 1024 * 1024;

fn failed(kind: ErrorKind, message: impl Into<String>) -> RpcError {
    RpcError::new(kind, message)
}

async fn pause(duration: Duration) {
    glib::timeout_future(duration).await;
}

/// Waits for `future`, but not longer than `timeout_ms`.
async fn within<T: 'static>(
    timeout_ms: u64,
    what: &str,
    future: impl Future<Output = T> + 'static,
) -> Result<T, RpcError> {
    let (sender, receiver) = oneshot::channel();
    let sender = Rc::new(RefCell::new(Some(sender)));
    let done = sender.clone();
    glib::spawn_future_local(async move {
        let value = future.await;
        if let Some(sender) = done.borrow_mut().take() {
            let _ = sender.send(Some(value));
        }
    });
    glib::timeout_add_local_once(Duration::from_millis(timeout_ms), move || {
        if let Some(sender) = sender.borrow_mut().take() {
            let _ = sender.send(None);
        }
    });
    match receiver.await {
        Ok(Some(value)) => Ok(value),
        _ => Err(failed(
            ErrorKind::Timeout,
            format!("{what} did not finish within {timeout_ms} ms."),
        )),
    }
}

/// Waits until the page of `view` has loaded. A load that was just asked
/// for may not have begun: `start` is how long it gets to begin.
async fn loaded(view: &TabView, start: Duration, timeout_ms: u64) -> Result<(), RpcError> {
    let finished = Rc::new(std::cell::Cell::new(false));
    let seen = finished.clone();
    let handler = view.web.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Finished {
            seen.set(true);
        }
    });
    let began = Instant::now();
    let limit = Duration::from_millis(timeout_ms);
    let step = Duration::from_millis(20);
    // The load begins, or ends before anyone saw it begin.
    while !view.web.is_loading() && !finished.get() && began.elapsed() < start.min(limit) {
        pause(step).await;
    }
    // It ends, and no other load follows at once (a redirect by script, or
    // the load that replaced a cancelled one).
    let mut quiet = 0;
    let outcome = loop {
        if view.web.is_loading() {
            quiet = 0;
        } else {
            quiet += 1;
            if quiet >= 3 {
                break Ok(());
            }
        }
        if began.elapsed() >= limit {
            break Err(failed(
                ErrorKind::Timeout,
                format!("The page did not finish loading within {timeout_ms} ms."),
            ));
        }
        pause(step).await;
    };
    view.web.disconnect(handler);
    outcome
}

/// Runs one operation of the page script and returns its result.
async fn page_call(
    view: &TabView,
    operation: &str,
    input: Value,
    timeout_ms: u64,
) -> Result<Value, RpcError> {
    if !view.automation_world.replace(true) {
        // The engine discards a script world that nothing is registered
        // in as soon as a call ends, and with it the element references
        // of the last snapshot. An empty user script keeps the world.
        view.content.add_script(&webkit6::UserScript::for_world(
            "",
            webkit6::UserContentInjectedFrames::TopFrame,
            webkit6::UserScriptInjectionTime::Start,
            WORLD,
            &[],
            &[],
        ));
    }
    let arguments = glib::VariantDict::new(None);
    arguments.insert("operation", operation);
    arguments.insert("input", input.to_string());
    let call = view.web.call_async_javascript_function_future(
        PAGE_SCRIPT,
        Some(&arguments.end()),
        Some(WORLD),
        None,
    );
    let value = within(timeout_ms, "The page script", call)
        .await?
        .map_err(|error| failed(ErrorKind::ScriptError, error.message().to_owned()))?;
    let answer: Value = serde_json::from_str(value.to_str().as_str()).map_err(|error| {
        failed(
            ErrorKind::Internal,
            format!("The page script answered nonsense: {error}"),
        )
    })?;
    if let Some(error) = answer.get("error") {
        let kind = serde_json::from_value(error["kind"].clone()).unwrap_or(ErrorKind::ScriptError);
        return Err(failed(
            kind,
            error["message"]
                .as_str()
                .unwrap_or("The page script failed."),
        ));
    }
    Ok(answer["ok"].clone())
}

fn short(id: &str) -> &str {
    &id[..id.len().min(SHORT_ID)]
}

fn workspace_name(workspace: WorkspaceId) -> &'static str {
    match workspace {
        WorkspaceId::Main => "main",
        WorkspaceId::Second => "second",
    }
}

impl Browser {
    /// Every tab with its workspace, in display order.
    fn all_tabs(&self) -> Vec<(WorkspaceId, Rc<Tab>)> {
        let all = self.workspaces.borrow();
        WorkspaceId::ALL
            .into_iter()
            .flat_map(|workspace| {
                all[workspace.index()]
                    .tabs
                    .iter()
                    .map(move |tab| (workspace, tab.clone()))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The tab a call names by the start of its id, or the active one.
    fn agent_tab(&self, id: Option<&str>) -> Result<Rc<Tab>, RpcError> {
        let Some(id) = id else {
            return self
                .active()
                .ok_or_else(|| failed(ErrorKind::NoSuchTab, "No tab is open."));
        };
        let matching: Vec<Rc<Tab>> = self
            .all_tabs()
            .into_iter()
            .map(|(_, tab)| tab)
            .filter(|tab| id.len() >= 4 && tab.id.starts_with(id))
            .collect();
        match matching.as_slice() {
            [tab] => Ok(tab.clone()),
            [] => Err(failed(
                ErrorKind::NoSuchTab,
                format!("No tab has the id “{id}”. List the tabs to see their ids."),
            )),
            _ => Err(failed(
                ErrorKind::NoSuchTab,
                format!("More than one tab's id starts with “{id}”."),
            )),
        }
    }

    /// The page of a tab, loaded. A tab that was never shown or was
    /// unloaded loads first.
    async fn agent_view(self: &Rc<Self>, tab: &Rc<Tab>) -> Rc<TabView> {
        if let Some(view) = tab.view() {
            return view;
        }
        let view = self.materialize(tab);
        let _ = loaded(&view, LOAD_START, DEFAULT_TIMEOUT_MS).await;
        view
    }

    /// The web page of a tab, for reading and input. The browser's own
    /// pages are refused.
    async fn agent_page(
        self: &Rc<Self>,
        id: Option<&str>,
    ) -> Result<(Rc<Tab>, Rc<TabView>), RpcError> {
        let tab = self.agent_tab(id)?;
        if tab.uri().starts_with("bitter:") {
            return Err(failed(
                ErrorKind::ForbiddenAddress,
                "This tab shows a page of the browser itself, which automation may not read or \
                 use. Go to a web address first.",
            ));
        }
        let view = self.agent_view(&tab).await;
        Ok((tab, view))
    }

    fn describe(&self, tab: &Tab) -> Value {
        json!({ "tab": short(&tab.id), "url": tab.uri(), "title": tab.title() })
    }

    /// The tab after its page loaded, or why the page did not load.
    fn landed(&self, tab: &Tab, view: &TabView) -> Result<Value, RpcError> {
        if view.failed.get() {
            return Err(failed(
                ErrorKind::NavigationFailed,
                format!("The page at {} did not load.", view.requested.borrow()),
            ));
        }
        Ok(self.describe(tab))
    }

    /// Loads `url` in the tab and waits for the page.
    async fn agent_navigate(
        self: &Rc<Self>,
        tab: &Rc<Tab>,
        url: &str,
        timeout_ms: u64,
    ) -> Result<Value, RpcError> {
        let view = self.materialize(tab);
        self.navigate(tab, &view, url);
        loaded(&view, LOAD_START, timeout_ms).await?;
        self.landed(tab, &view)
    }

    /// After a click or a key: when it started a navigation, waits for
    /// the new page, so the next call sees it.
    async fn settle_after_input(&self, tab: &Tab, view: &TabView, mut result: Value) -> Value {
        if loaded(view, ACTION_START, DEFAULT_TIMEOUT_MS).await.is_ok() {
            result["url"] = json!(tab.uri());
        }
        result
    }

    /// Runs one call of an automation client.
    pub(super) async fn automate(self: &Rc<Self>, call: Call) -> Result<Value, RpcError> {
        match call {
            Call::Hello { .. } => Err(failed(
                ErrorKind::InvalidRequest,
                "This connection has said hello already.",
            )),
            Call::Info => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "protocol": PROTOCOL_VERSION,
                "tabs": self.all_tabs().len(),
            })),
            Call::Quit => {
                let window = self.window.clone();
                // After the answer is on its way.
                glib::timeout_add_local_once(Duration::from_millis(50), move || {
                    if let Some(window) = window.upgrade() {
                        match window.application() {
                            Some(app) => app.activate_action("quit", None),
                            None => window.close(),
                        }
                    }
                });
                Ok(json!({ "message": "The browser is closing." }))
            }
            Call::TabsList => {
                let active = self.active().map(|tab| tab.id.clone());
                let tabs: Vec<Value> = self
                    .all_tabs()
                    .into_iter()
                    .map(|(workspace, tab)| {
                        json!({
                            "id": short(&tab.id),
                            "url": tab.uri(),
                            "title": tab.title(),
                            "active": active.as_deref() == Some(tab.id.as_str()),
                            "loading": tab.view().is_some_and(|view| view.web.is_loading()),
                            "workspace": workspace_name(workspace),
                            "private": tab.private,
                        })
                    })
                    .collect();
                Ok(json!({ "tabs": tabs }))
            }
            Call::TabOpen {
                url,
                background,
                timeout_ms,
            } => {
                let workspace = self.workspace.get();
                if !self.new_tab(workspace, &url, !background) {
                    return Err(failed(
                        ErrorKind::Internal,
                        "This workspace has reached its limit of tabs.",
                    ));
                }
                let tab = self.workspaces.borrow()[workspace.index()]
                    .tabs
                    .last()
                    .cloned()
                    .ok_or_else(|| failed(ErrorKind::Internal, "The new tab is missing."))?;
                let view = self.materialize(&tab);
                loaded(&view, LOAD_START, timeout_ms).await?;
                self.landed(&tab, &view)
            }
            Call::TabSelect { tab } => {
                let tab = self.agent_tab(Some(&tab))?;
                self.select_id(&tab.id);
                Ok(json!({
                    "message": format!("Tab {} is on screen.", short(&tab.id)),
                    "tab": short(&tab.id),
                }))
            }
            Call::TabClose { tab } => {
                let tab = self.agent_tab(Some(&tab))?;
                self.close(&tab.id);
                Ok(json!({ "message": format!("Closed tab {}.", short(&tab.id)) }))
            }
            Call::Navigate {
                tab,
                url,
                timeout_ms,
            } => {
                let tab = self.agent_tab(tab.as_deref())?;
                self.agent_navigate(&tab, &url, timeout_ms).await
            }
            Call::Back { tab, timeout_ms } => self.agent_history(tab, false, timeout_ms).await,
            Call::Forward { tab, timeout_ms } => self.agent_history(tab, true, timeout_ms).await,
            Call::Reload { tab, timeout_ms } => {
                let tab = self.agent_tab(tab.as_deref())?;
                let view = self.agent_view(&tab).await;
                self.retry(&tab, &view);
                loaded(&view, LOAD_START, timeout_ms).await?;
                self.landed(&tab, &view)
            }
            Call::Wait {
                tab,
                condition,
                timeout_ms,
            } => {
                let (_, view) = self.agent_page(tab.as_deref()).await?;
                let (input, what) = match &condition {
                    Condition::Load => {
                        loaded(&view, Duration::ZERO, timeout_ms).await?;
                        return Ok(json!({ "message": "The page has loaded." }));
                    }
                    Condition::Selector(selector) => (
                        json!({ "selector": selector }),
                        format!("An element matches “{selector}”."),
                    ),
                    Condition::Text(text) => {
                        (json!({ "text": text }), format!("The page shows “{text}”."))
                    }
                };
                let began = Instant::now();
                loop {
                    // While the page changes, the script can fail: only a
                    // wrong selector ends the wait.
                    match page_call(&view, "check", input.clone(), DEFAULT_TIMEOUT_MS).await {
                        Ok(Value::Bool(true)) => return Ok(json!({ "message": what })),
                        Err(error) if error.kind == ErrorKind::InvalidParams => return Err(error),
                        _ => {}
                    }
                    if began.elapsed() >= Duration::from_millis(timeout_ms) {
                        return Err(failed(
                            ErrorKind::Timeout,
                            format!("Nothing matched within {timeout_ms} ms."),
                        ));
                    }
                    pause(Duration::from_millis(100)).await;
                }
            }
            Call::Snapshot { tab, max_chars } => {
                let (tab, view) = self.agent_page(tab.as_deref()).await?;
                let mut result = page_call(
                    &view,
                    "snapshot",
                    json!({ "max_chars": max_chars }),
                    DEFAULT_TIMEOUT_MS,
                )
                .await?;
                merge(&mut result, self.describe(&tab));
                Ok(result)
            }
            Call::Read {
                tab,
                format,
                max_chars,
            } => {
                let (tab, view) = self.agent_page(tab.as_deref()).await?;
                let format = match format {
                    Format::Markdown => "markdown",
                    Format::Text => "text",
                    Format::Html => "html",
                };
                let mut result = page_call(
                    &view,
                    "read",
                    json!({ "format": format, "max_chars": max_chars }),
                    DEFAULT_TIMEOUT_MS,
                )
                .await?;
                merge(&mut result, self.describe(&tab));
                Ok(result)
            }
            Call::Evaluate {
                tab,
                script,
                timeout_ms,
            } => {
                let (tab, view) = self.agent_page(tab.as_deref()).await?;
                // The script runs in the page's own world, as a page's
                // script would. It is an expression or a function.
                let body = format!(
                    "let value = (\n{script}\n);\n\
                     value = typeof value === 'function' ? await value() : await value;\n\
                     const json = JSON.stringify(value === undefined ? null : value);\n\
                     return json === undefined ? 'null' : json;"
                );
                let call = view
                    .web
                    .call_async_javascript_function_future(&body, None, None, None);
                let value = within(timeout_ms, "The script", call)
                    .await?
                    .map_err(|error| {
                        failed(
                            ErrorKind::ScriptError,
                            format!(
                                "{} The script must be an expression or a function.",
                                error.message()
                            ),
                        )
                    })?;
                let value: Value =
                    serde_json::from_str(value.to_str().as_str()).unwrap_or(Value::Null);
                Ok(json!({ "value": value, "url": tab.uri() }))
            }
            Call::Click { tab, target } => {
                self.agent_input(tab, "click", json!({ "target": target.to_json() }))
                    .await
            }
            Call::Fill { tab, target, value } => {
                self.agent_input(
                    tab,
                    "fill",
                    json!({ "target": target.to_json(), "value": value }),
                )
                .await
            }
            Call::SelectOption { tab, target, value } => {
                self.agent_input(
                    tab,
                    "select_option",
                    json!({ "target": target.to_json(), "value": value }),
                )
                .await
            }
            Call::Press { tab, key, target } => {
                self.agent_input(
                    tab,
                    "press",
                    json!({ "key": key, "target": target.as_ref().map(Target::to_json) }),
                )
                .await
            }
            Call::Screenshot { tab, full_page } => {
                let (tab, view) = self.agent_page(tab.as_deref()).await?;
                // Only a page on screen is drawn.
                if !self.on_screen(&tab) {
                    self.select_id(&tab.id);
                    pause(Duration::from_millis(150)).await;
                }
                let region = if full_page {
                    webkit6::SnapshotRegion::FullDocument
                } else {
                    webkit6::SnapshotRegion::Visible
                };
                let picture = view
                    .web
                    .snapshot_future(region, webkit6::SnapshotOptions::NONE);
                let texture = within(DEFAULT_TIMEOUT_MS, "The screenshot", picture)
                    .await?
                    .map_err(|error| {
                        failed(
                            ErrorKind::Internal,
                            format!("The page could not be drawn: {}", error.message()),
                        )
                    })?;
                let png = texture.save_to_png_bytes();
                if png.len() > MAX_SCREENSHOT_BYTES {
                    return Err(failed(
                        ErrorKind::TooLarge,
                        "The picture is too large to send. Take one of the part on screen.",
                    ));
                }
                Ok(json!({
                    "png_base64": base64::encode(&png),
                    "width": texture.width(),
                    "height": texture.height(),
                }))
            }
        }
    }

    /// Goes back or forward in a tab's history and waits for the page.
    async fn agent_history(
        self: &Rc<Self>,
        tab: Option<String>,
        forward: bool,
        timeout_ms: u64,
    ) -> Result<Value, RpcError> {
        let tab = self.agent_tab(tab.as_deref())?;
        let view = self.agent_view(&tab).await;
        let possible = if forward {
            view.web.can_go_forward()
        } else {
            view.web.can_go_back()
        };
        if !possible {
            return Err(failed(
                ErrorKind::NavigationFailed,
                if forward {
                    "There is no page to go forward to."
                } else {
                    "There is no page to go back to."
                },
            ));
        }
        if forward {
            view.web.go_forward();
        } else {
            view.web.go_back();
        }
        loaded(&view, LOAD_START, timeout_ms).await?;
        self.landed(&tab, &view)
    }

    /// Runs an input operation of the page script and waits for a
    /// navigation it may have started.
    async fn agent_input(
        self: &Rc<Self>,
        tab: Option<String>,
        operation: &str,
        input: Value,
    ) -> Result<Value, RpcError> {
        let (tab, view) = self.agent_page(tab.as_deref()).await?;
        let result = page_call(&view, operation, input, DEFAULT_TIMEOUT_MS).await?;
        Ok(self.settle_after_input(&tab, &view, result).await)
    }
}

/// Adds the members of `extra` to `result`.
fn merge(result: &mut Value, extra: Value) {
    if let (Some(result), Value::Object(extra)) = (result.as_object_mut(), extra) {
        result.extend(extra);
    }
}

#[cfg(test)]
mod tests {
    use super::super::browser_tests::Fixture;
    use super::*;
    use crate::test_support::{Server, page, wait_until};

    const SHOP: &str = r#"<main><h1>Shop</h1><p>Buy <a href="/about">more</a> <b>now</b>.</p>
<ul><li>Apples</li><li>Pears</li></ul>
<form action="/about"><label for="q">Search</label><input id="q" name="q">
<input type="password" aria-label="Secret" value="hunter2">
<select aria-label="Size" name="size"><option value="s">Small</option><option value="l">Large</option></select>
<label><input type="checkbox" id="gift"> Gift</label>
<button>Go</button></form>
<button id="show" onclick="document.getElementById('out').textContent = 'shown ' + document.getElementById('q').value">Show</button>
<button id="off" disabled>Off</button>
<button id="late" onclick="setTimeout(() => document.body.insertAdjacentHTML('beforeend', '<p id=done>Saved</p>'), 200)">Later</button>
<p id="out"></p><div hidden>invisible</div></main>"#;

    fn site() -> Server {
        Server::start(|head| {
            let target = head.split(' ').nth(1).unwrap_or("/");
            let path = target.split('?').next().unwrap_or("/");
            match path {
                "/" => page("Shop", &[], SHOP),
                "/about" => page(
                    "About",
                    &[],
                    &format!("<h1>About</h1><p id=asked>{}</p>", target.replace('<', "")),
                ),
                other => page(&format!("Page {other}"), &[], "<p>plain</p>"),
            }
        })
    }

    /// Runs one call the way the control socket does.
    fn run(f: &Fixture, method: &str, params: Value) -> Result<Value, RpcError> {
        let call = Call::parse(method, &params)?;
        let outcome = Rc::new(RefCell::new(None));
        let (slot, browser) = (outcome.clone(), f.browser.clone());
        glib::spawn_future_local(async move {
            let result = browser.automate(call).await;
            *slot.borrow_mut() = Some(result);
        });
        assert!(
            wait_until(Duration::from_secs(45), || outcome.borrow().is_some()),
            "{method} did not answer"
        );
        outcome.borrow_mut().take().unwrap()
    }

    fn ok(f: &Fixture, method: &str, params: Value) -> Value {
        run(f, method, params.clone()).unwrap_or_else(|error| panic!("{method} {params}: {error}"))
    }

    fn kind(f: &Fixture, method: &str, params: Value) -> ErrorKind {
        match run(f, method, params.clone()) {
            Err(error) => error.kind,
            Ok(result) => panic!("{method} {params} worked: {result}"),
        }
    }

    fn text(value: &Value) -> &str {
        value
            .as_str()
            .unwrap_or_else(|| panic!("not text: {value}"))
    }

    #[gtk4::test]
    fn tabs_are_listed_opened_selected_navigated_and_closed() {
        let server = site();
        let (shop, about) = (
            format!("{}/", server.base),
            format!("{}/about", server.base),
        );
        let f = Fixture::new();
        let tabs = ok(&f, "tabs.list", json!({}));
        let first = text(&tabs["tabs"][0]["id"]).to_owned();
        assert_eq!(tabs["tabs"].as_array().unwrap().len(), 1);
        assert_eq!(first.len(), 8);
        assert_eq!(tabs["tabs"][0]["active"], true);
        assert_eq!(tabs["tabs"][0]["workspace"], "main");
        assert_eq!(ok(&f, "browser.info", json!({}))["tabs"], 1);
        // The browser's own pages are not for automation.
        assert_eq!(
            kind(&f, "page.snapshot", json!({})),
            ErrorKind::ForbiddenAddress
        );
        assert_eq!(
            kind(&f, "page.navigate", json!({ "url": "bitter://history" })),
            ErrorKind::ForbiddenAddress
        );

        let landed = ok(&f, "page.navigate", json!({ "url": shop }));
        assert_eq!(
            landed,
            json!({ "tab": first, "url": shop, "title": "Shop" })
        );
        // A background tab loads without coming on screen.
        let opened = ok(&f, "tabs.open", json!({ "url": about, "background": true }));
        let second = text(&opened["tab"]).to_owned();
        assert_eq!(opened["title"], "About");
        let tabs = ok(&f, "tabs.list", json!({}));
        assert_eq!(tabs["tabs"][0]["active"], true);
        assert_eq!(tabs["tabs"][1]["id"], second.as_str());
        assert_eq!(tabs["tabs"][1]["active"], false);
        assert_eq!(tabs["tabs"][1]["url"], about.as_str());
        // A call can name a tab that is not on screen.
        let read = ok(&f, "page.read", json!({ "tab": second, "format": "text" }));
        assert!(text(&read["content"]).starts_with("About"), "{read}");

        ok(&f, "tabs.select", json!({ "tab": second }));
        assert_eq!(f.active().id[..8], second);
        assert_eq!(
            kind(&f, "page.back", json!({})),
            ErrorKind::NavigationFailed
        );
        assert_eq!(
            kind(&f, "page.forward", json!({})),
            ErrorKind::NavigationFailed
        );
        ok(&f, "page.navigate", json!({ "url": shop }));
        assert_eq!(ok(&f, "page.back", json!({}))["title"], "About");
        assert_eq!(ok(&f, "page.forward", json!({}))["title"], "Shop");
        assert_eq!(ok(&f, "page.reload", json!({}))["title"], "Shop");
        assert_eq!(
            text(&ok(&f, "page.wait", json!({}))["message"]),
            "The page has loaded."
        );

        // A page that does not load is an error, and the tab stays usable.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let dead = format!("http://127.0.0.1:{port}/");
        assert_eq!(
            kind(&f, "page.navigate", json!({ "url": dead })),
            ErrorKind::NavigationFailed
        );
        assert_eq!(
            ok(&f, "page.navigate", json!({ "url": about }))["title"],
            "About"
        );

        assert_eq!(
            text(&ok(&f, "tabs.close", json!({ "tab": second }))["message"]),
            format!("Closed tab {second}.")
        );
        assert_eq!(
            ok(&f, "tabs.list", json!({}))["tabs"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        for unknown in [second.as_str(), "zzzzzzzz", "ab"] {
            assert_eq!(
                kind(&f, "tabs.select", json!({ "tab": unknown })),
                ErrorKind::NoSuchTab
            );
        }
        assert_eq!(
            kind(&f, "session.hello", json!({ "token": "x" })),
            ErrorKind::InvalidRequest
        );
        assert_eq!(
            text(&ok(&f, "browser.quit", json!({}))["message"]),
            "The browser is closing."
        );
    }

    #[gtk4::test]
    fn a_page_is_read_as_a_snapshot_markdown_text_and_html() {
        let server = site();
        let shop = format!("{}/", server.base);
        let f = Fixture::new();
        ok(&f, "page.navigate", json!({ "url": shop }));

        let snapshot = ok(&f, "page.snapshot", json!({}));
        assert_eq!(snapshot["url"], shop.as_str());
        assert_eq!(snapshot["title"], "Shop");
        assert_eq!(snapshot["truncated"], false);
        let expected = format!(
            "- main\n  \
               - heading \"Shop\" [level=1]\n  \
               - paragraph\n    \
                 - text: Buy\n    \
                 - link \"more\" [ref=e1] [href={base}/about]\n    \
                 - text: now .\n  \
               - list\n    \
                 - listitem: Apples\n    \
                 - listitem: Pears\n  \
               - form\n    \
                 - text: Search\n    \
                 - textbox \"Search\" [ref=e2]\n    \
                 - textbox \"Secret\" [ref=e3]: ••••\n    \
                 - combobox \"Size\" [ref=e4]: Small\n      \
                   - option \"Small\" [ref=e5] [selected]\n      \
                   - option \"Large\" [ref=e6]\n    \
                 - checkbox \"Gift\" [ref=e7]\n    \
                 - text: Gift\n    \
                 - button \"Go\" [ref=e8]\n  \
               - button \"Show\" [ref=e9]\n  \
               - button \"Off\" [ref=e10] [disabled]\n  \
               - button \"Later\" [ref=e11]",
            base = server.base
        );
        assert_eq!(text(&snapshot["snapshot"]), expected);
        // The same element keeps its reference in the next snapshot.
        assert_eq!(
            ok(&f, "page.snapshot", json!({}))["snapshot"],
            expected.as_str()
        );
        let short = ok(&f, "page.snapshot", json!({ "max_chars": 40 }));
        assert_eq!(short["snapshot"], "- main\n  - heading \"Shop\" [level=1]");
        assert_eq!(short["truncated"], true);

        let markdown = ok(&f, "page.read", json!({}));
        assert_eq!(markdown["format"], "markdown");
        assert_eq!(
            text(&markdown["content"]),
            format!(
                "# Shop\n\nBuy [more]({}/about) **now**.\n\n- Apples\n- Pears\n\nSearch Gift",
                server.base
            )
        );
        let plain = ok(&f, "page.read", json!({ "format": "text" }));
        let plain = text(&plain["content"]);
        assert!(plain.starts_with("Shop\n\nBuy more now."), "{plain}");
        assert!(
            !plain.contains("invisible") && !plain.contains("hunter2"),
            "{plain}"
        );
        let html = ok(
            &f,
            "page.read",
            json!({ "format": "html", "max_chars": 2_000_000 }),
        );
        assert!(text(&html["content"]).contains("<h1>Shop</h1>"));
        let cut = ok(&f, "page.read", json!({ "format": "text", "max_chars": 6 }));
        assert_eq!(
            (text(&cut["content"]), &cut["truncated"]),
            ("Shop", &json!(true))
        );

        // Waiting sees what the page adds later.
        ok(&f, "page.click", json!({ "target": "#late" }));
        assert_eq!(
            text(&ok(&f, "page.wait", json!({ "selector": "#done" }))["message"]),
            "An element matches “#done”."
        );
        assert_eq!(
            text(&ok(&f, "page.wait", json!({ "text": "Saved" }))["message"]),
            "The page shows “Saved”."
        );
        assert_eq!(
            kind(
                &f,
                "page.wait",
                json!({ "text": "Never", "timeout_ms": 300 })
            ),
            ErrorKind::Timeout
        );
        assert_eq!(
            kind(
                &f,
                "page.wait",
                json!({ "selector": "p[", "timeout_ms": 300 })
            ),
            ErrorKind::InvalidParams
        );
    }

    #[gtk4::test]
    fn input_and_scripts_change_the_page() {
        let server = site();
        let shop = format!("{}/", server.base);
        let f = Fixture::new();
        ok(&f, "page.navigate", json!({ "url": shop }));
        let value =
            |script: &str| ok(&f, "page.evaluate", json!({ "script": script }))["value"].clone();

        assert_eq!(
            text(
                &ok(
                    &f,
                    "page.fill",
                    json!({ "target": "#q", "value": "red apples" })
                )["message"]
            ),
            "Filled the textbox “Search”."
        );
        assert_eq!(
            text(&ok(&f, "page.click", json!({ "target": "#show" }))["message"]),
            "Clicked the button “Show”."
        );
        assert_eq!(
            value("document.getElementById('out').textContent"),
            "shown red apples"
        );
        // A reference from the snapshot names the same field.
        ok(&f, "page.snapshot", json!({}));
        ok(&f, "page.fill", json!({ "target": "e2", "value": "pears" }));
        assert_eq!(value("document.getElementById('q').value"), "pears");
        ok(&f, "page.press", json!({ "key": "s", "target": "#q" }));
        ok(&f, "page.press", json!({ "key": "!" }));
        ok(&f, "page.press", json!({ "key": "Backspace" }));
        assert_eq!(value("document.getElementById('q').value"), "pearss");

        assert_eq!(
            text(
                &ok(
                    &f,
                    "page.select_option",
                    json!({ "target": "select", "value": "Large" })
                )["message"]
            ),
            "Selected “Large” in the combobox “Size”."
        );
        assert_eq!(value("document.querySelector('select').value"), "l");
        ok(
            &f,
            "page.select_option",
            json!({ "target": "select", "value": "s" }),
        );
        assert_eq!(value("() => document.querySelector('select').value"), "s");
        ok(&f, "page.click", json!({ "target": "#gift" }));
        assert_eq!(value("document.getElementById('gift').checked"), true);
        ok(
            &f,
            "page.press",
            json!({ "key": "Space", "target": "#gift" }),
        );
        assert_eq!(value("document.getElementById('gift').checked"), false);
        ok(
            &f,
            "page.press",
            json!({ "key": "Shift+Tab", "target": "#gift" }),
        );
        assert_eq!(value("document.activeElement.name"), "size");

        // Scripts: expressions, functions, promises, and what is not JSON.
        assert_eq!(value("1 + 1"), 2);
        assert_eq!(
            value("async () => { await null; return [1, 'a', { b: null }]; }"),
            json!([1, "a", { "b": null }])
        );
        assert_eq!(value("Promise.resolve('later')"), "later");
        assert_eq!(value("undefined"), Value::Null);
        assert_eq!(value("() => {}"), Value::Null);
        for script in [
            "const a = 1; a",
            "nothing.here",
            "(() => { throw new Error('no'); })()",
        ] {
            assert_eq!(
                kind(&f, "page.evaluate", json!({ "script": script })),
                ErrorKind::ScriptError,
                "{script}"
            );
        }
        assert_eq!(
            kind(
                &f,
                "page.evaluate",
                json!({ "script": "new Promise(() => {})", "timeout_ms": 300 })
            ),
            ErrorKind::Timeout
        );

        // What cannot be done says why.
        for (method, params, expected) in [
            (
                "page.click",
                json!({ "target": "#missing" }),
                ErrorKind::NoSuchElement,
            ),
            (
                "page.click",
                json!({ "target": "e999" }),
                ErrorKind::NoSuchElement,
            ),
            (
                "page.click",
                json!({ "target": "p[" }),
                ErrorKind::InvalidParams,
            ),
            (
                "page.click",
                json!({ "target": "#off" }),
                ErrorKind::NotActionable,
            ),
            (
                "page.click",
                json!({ "target": "div[hidden]" }),
                ErrorKind::NotActionable,
            ),
            (
                "page.fill",
                json!({ "target": "#gift", "value": "x" }),
                ErrorKind::InvalidParams,
            ),
            (
                "page.fill",
                json!({ "target": "select", "value": "x" }),
                ErrorKind::InvalidParams,
            ),
            (
                "page.fill",
                json!({ "target": "h1", "value": "x" }),
                ErrorKind::NotActionable,
            ),
            (
                "page.select_option",
                json!({ "target": "#q", "value": "x" }),
                ErrorKind::InvalidParams,
            ),
            (
                "page.select_option",
                json!({ "target": "select", "value": "Huge" }),
                ErrorKind::NoSuchElement,
            ),
            (
                "page.press",
                json!({ "key": "Hyper+a" }),
                ErrorKind::InvalidParams,
            ),
            (
                "page.press",
                json!({ "key": "Launch" }),
                ErrorKind::InvalidParams,
            ),
        ] {
            assert_eq!(
                kind(&f, method, params.clone()),
                expected,
                "{method} {params}"
            );
        }

        // Enter in a field sends its form, and the call waits for the page.
        let sent = ok(&f, "page.press", json!({ "key": "Enter", "target": "#q" }));
        assert_eq!(
            text(&sent["url"]),
            format!("{}/about?q=pearss&size=s", server.base)
        );
        assert_eq!(
            value("document.getElementById('asked').textContent"),
            "/about?q=pearss&size=s"
        );
        // The references of the page before are gone.
        assert_eq!(
            kind(&f, "page.click", json!({ "target": "e2" })),
            ErrorKind::NoSuchElement
        );
        // A click on a link loads its page too.
        ok(&f, "page.navigate", json!({ "url": shop }));
        let followed = ok(&f, "page.click", json!({ "target": "a" }));
        assert_eq!(text(&followed["url"]), format!("{}/about", server.base));
    }

    #[gtk4::test]
    fn a_screenshot_is_a_png_of_the_page() {
        let server = site();
        let f = Fixture::new();
        ok(
            &f,
            "page.navigate",
            json!({ "url": format!("{}/", server.base) }),
        );
        let opened = ok(
            &f,
            "tabs.open",
            json!({ "url": format!("{}/other", server.base), "background": true }),
        );
        for params in [
            json!({}),
            json!({ "full_page": true, "tab": opened["tab"] }),
        ] {
            let shot = ok(&f, "page.screenshot", params);
            let png = base64::decode(text(&shot["png_base64"])).expect("base64");
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
            assert!(shot["width"].as_u64().unwrap() > 100, "{}", shot["width"]);
            assert!(shot["height"].as_u64().unwrap() > 100, "{}", shot["height"]);
        }
        // The tab that was drawn came on screen.
        assert_eq!(f.active().id[..8], *text(&opened["tab"]));
    }
}
