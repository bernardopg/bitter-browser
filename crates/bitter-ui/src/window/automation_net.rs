//! What an automation client may change about the network, and read from
//! it: blocked addresses, offline mode, made-up answers, extra headers,
//! throttling, cookies and response bodies.
//!
//! The engine gives the browser no way to rewrite requests. Blocking and
//! offline mode use a content filter, which holds for every load.
//! Throttling sends the traffic through a small proxy of the browser's
//! own. Made-up answers and extra headers are the work of a script in the
//! page, so they reach only the page's own requests (fetch and
//! XMLHttpRequest); extra headers are also put on the navigations the
//! client starts.

use super::Browser;
use super::automation::{MAX_SCREENSHOT_BYTES, failed, tempfile_dir, within};
use crate::automation::throttle::Throttle;
use crate::preferences;
use crate::webview::agent_log::AgentLog;
use crate::webview::tab::TabView;
use bitter_agent::base64;
use bitter_agent::protocol::{
    Call, Cookie, DEFAULT_TIMEOUT_MS, ErrorKind, MockRule, RewriteRule, RpcError, pattern_to_regex,
};
use gtk4::glib;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use webkit6::prelude::*;

/// The name of the content filter of a client's own rules.
const FILTER_ID: &str = "bitter-agent";
const NET_SCRIPT: &str = include_str!("../automation/net.js");

/// What a client changed about the network, for the whole window.
#[derive(Default)]
pub(super) struct NetState {
    blocked: RefCell<Vec<String>>,
    offline: Cell<bool>,
    mocks: RefCell<Vec<MockRule>>,
    /// Patterns and the addresses their requests are sent to instead.
    redirects: RefCell<Vec<(String, String)>>,
    /// How the page's own requests to some addresses are changed.
    rewrites: RefCell<Vec<RewriteRule>>,
    pub(super) extra_headers: RefCell<Vec<(String, String)>>,
    /// The compiled filter of `blocked` and `offline`.
    filter: RefCell<Option<webkit6::UserContentFilter>>,
    /// Where the engine keeps the compiled filter.
    store: RefCell<Option<(webkit6::UserContentFilterStore, PathBuf)>>,
    throttle: RefCell<Option<Throttle>>,
    /// The web process extension, when it could be installed. With it,
    /// mock rules and extra headers hold for every request; without it
    /// they are the work of a script in the page.
    pub(super) extension: RefCell<Option<Rc<crate::automation::webext::WebExtension>>>,
}

impl Drop for NetState {
    fn drop(&mut self) {
        if let Some((_, folder)) = self.store.borrow_mut().take() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// The content filter rules that block `patterns`, or everything.
fn filter_rules(patterns: &[String], offline: bool) -> Value {
    let block = |regex: String| json!({ "trigger": { "url-filter": regex }, "action": { "type": "block" } });
    if offline {
        return json!([block(".*".to_owned())]);
    }
    patterns
        .iter()
        .map(|pattern| block(format!("^{}$", pattern_to_regex(pattern))))
        .collect()
}

pub(super) fn cookie_json(cookie: &mut webkit6::soup::Cookie) -> Value {
    json!({
        "name": cookie.name().map(String::from),
        "value": cookie.value().map(String::from),
        "domain": cookie.domain().map(String::from),
        "path": cookie.path().map(String::from),
        "secure": cookie.is_secure(),
        "http_only": cookie.is_http_only(),
        "expires": cookie.expires().map(|time| time.to_unix()),
    })
}

/// The body of a recorded request: the copy kept when it finished, else
/// what the engine still has while its page is shown. Shared by
/// `network.body` and the Network panel.
pub(super) async fn request_body(
    entry: &RefCell<crate::webview::agent_log::Request>,
) -> Result<Vec<u8>, RpcError> {
    let (id, resource, kept) = {
        let entry = entry.borrow();
        (entry.id, entry.resource.clone(), entry.kept.clone())
    };
    if let Some(kept) = kept {
        return Ok(kept.to_vec());
    }
    let Some(resource) = resource else {
        return Err(failed(ErrorKind::Internal, "The request has no body."));
    };
    // A small body was kept whole when it arrived; a larger one the
    // engine has while its page is shown. Once the page is gone the
    // engine may answer with nothing that says so.
    within(
        DEFAULT_TIMEOUT_MS,
        "Reading the body",
        resource.data_future(),
    )
    .await?
    .map_err(|error| {
        failed(
            ErrorKind::NoSuchElement,
            format!(
                "The engine no longer has the body of request {id} ({}). Bodies of up to 2 \
                 MiB are kept; larger ones can be read while their page is shown.",
                error.message()
            ),
        )
    })
}

pub(super) fn engine(error: glib::Error) -> RpcError {
    failed(ErrorKind::Internal, error.message().to_owned())
}

impl Browser {
    /// The rewrite rules as the page script reads them.
    fn rewrite_config(&self) -> Vec<Value> {
        self.agent
            .net
            .rewrites
            .borrow()
            .iter()
            .map(|rule| {
                json!({
                    "regex": pattern_to_regex(&rule.pattern),
                    "method": rule.method,
                    "body": rule.body,
                    "set": rule.set,
                })
            })
            .collect()
    }

    /// The page script's view of the rules, as JSON.
    fn net_config(&self) -> Value {
        // With the extension, the script only tells pages about offline
        // mode and changes their own requests; the extension does the
        // rest for every request.
        if self.agent.net.extension.borrow().is_some() {
            return json!({
                "mocks": [],
                "headers": [],
                "redirects": [],
                "rewrites": self.rewrite_config(),
                "offline": self.agent.net.offline.get(),
            });
        }
        let mocks: Vec<Value> = self
            .agent
            .net
            .mocks
            .borrow()
            .iter()
            .map(|rule| {
                json!({
                    "regex": pattern_to_regex(&rule.pattern),
                    "status": rule.status,
                    "content_type": rule.content_type,
                    "body": rule.body,
                })
            })
            .collect();
        let headers: Vec<Value> = self
            .agent
            .net
            .extra_headers
            .borrow()
            .iter()
            .map(|(name, value)| json!([name, value]))
            .collect();
        let redirects: Vec<Value> = self
            .agent
            .net
            .redirects
            .borrow()
            .iter()
            .map(|(pattern, to)| json!([pattern_to_regex(pattern), to]))
            .collect();
        json!({
            "mocks": mocks,
            "headers": headers,
            "redirects": redirects,
            "rewrites": self.rewrite_config(),
            "offline": self.agent.net.offline.get(),
        })
    }

    fn net_is_plain(&self) -> bool {
        let net = &self.agent.net;
        if net.extension.borrow().is_some() {
            // Made-up answers need the script too: it tells pages the
            // address they stand for.
            return !net.offline.get()
                && net.rewrites.borrow().is_empty()
                && net.mocks.borrow().is_empty();
        }
        net.rewrites.borrow().is_empty()
            && net.mocks.borrow().is_empty()
            && net.extra_headers.borrow().is_empty()
            && net.redirects.borrow().is_empty()
            && !net.offline.get()
    }

    /// Gives the mock rules and extra headers to whatever applies them.
    fn apply_net_rules(self: &Rc<Self>) -> Result<(), RpcError> {
        let net = &self.agent.net;
        if let Some(extension) = net.extension.borrow().as_ref() {
            extension
                .set_rules(
                    &net.extra_headers.borrow(),
                    &net.mocks.borrow(),
                    &net.redirects.borrow(),
                )
                .map_err(|reason| failed(ErrorKind::Internal, reason))?;
        }
        // The page script changes the page's own requests, and tells
        // pages about offline mode, also with the extension.
        self.refresh_net_scripts();
        Ok(())
    }

    /// Gives a page the script of the mock rules and extra headers, for
    /// its next loads and for the document it shows now. A page that
    /// never needed the script does not get one.
    pub(super) fn agent_net_script(&self, view: &TabView, log: &AgentLog) {
        let had = log.net_script.borrow_mut().take();
        if had.is_none() && self.net_is_plain() {
            return;
        }
        if let Some(old) = had {
            view.content.remove_script(&old);
        }
        let source = NET_SCRIPT.replace("__CONFIG__", &self.net_config().to_string());
        let script = webkit6::UserScript::new(
            &source,
            webkit6::UserContentInjectedFrames::AllFrames,
            webkit6::UserScriptInjectionTime::Start,
            &[],
            &[],
        );
        view.content.add_script(&script);
        log.net_script.replace(Some(script));
        view.web
            .evaluate_javascript(&source, None, None, gtk4::gio::Cancellable::NONE, |_| {});
    }

    /// Puts the filter of the client's rules on a page, after anything
    /// replaced the page's filters.
    pub(super) fn agent_refilter(&self, view: &TabView) {
        view.content.remove_filter_by_id(FILTER_ID);
        if let Some(filter) = self.agent.net.filter.borrow().as_ref() {
            view.content.add_filter(filter);
        }
    }

    pub(super) fn watched_views(&self) -> Vec<Rc<TabView>> {
        self.all_tabs()
            .into_iter()
            .filter_map(|(_, tab)| tab.view())
            .collect()
    }

    /// Compiles the blocking rules and gives them to every page.
    async fn rebuild_filter(self: &Rc<Self>) -> Result<(), RpcError> {
        let net = &self.agent.net;
        let rules = filter_rules(&net.blocked.borrow(), net.offline.get());
        let filter = if rules.as_array().is_some_and(Vec::is_empty) {
            None
        } else {
            if net.store.borrow().is_none() {
                let folder = tempfile_dir().map_err(|error| {
                    failed(
                        ErrorKind::Internal,
                        format!("The filter could not be stored: {error}"),
                    )
                })?;
                let store = webkit6::UserContentFilterStore::new(&folder.to_string_lossy());
                net.store.replace(Some((store, folder)));
            }
            let store = net.store.borrow().as_ref().map(|(store, _)| store.clone());
            let store = store.expect("made above");
            let bytes = glib::Bytes::from_owned(rules.to_string().into_bytes());
            let compiled = within(
                DEFAULT_TIMEOUT_MS,
                "Compiling the filter",
                store.save_future(FILTER_ID, &bytes),
            )
            .await?
            .map_err(|error| {
                failed(
                    ErrorKind::InvalidParams,
                    format!(
                        "The engine does not accept one of the patterns: {}",
                        error.message()
                    ),
                )
            })?;
            Some(compiled)
        };
        net.filter.replace(filter);
        for view in self.watched_views() {
            self.agent_refilter(&view);
        }
        Ok(())
    }

    /// The address patterns whose requests are blocked in this window.
    pub(super) fn blocked_patterns(&self) -> Vec<String> {
        self.agent.net.blocked.borrow().clone()
    }

    /// Blocks the requests that match `patterns` in every tab of the
    /// window, in place of the patterns before. Automation's
    /// `network.block` and the Network panel's row menu use it.
    pub(super) async fn set_blocked(
        self: &Rc<Self>,
        patterns: Vec<String>,
    ) -> Result<(), RpcError> {
        let net = &self.agent.net;
        let before = net.blocked.replace(patterns);
        if let Err(error) = self.rebuild_filter().await {
            net.blocked.replace(before);
            let _ = self.rebuild_filter().await;
            return Err(error);
        }
        Ok(())
    }

    /// Whether the window's pages are cut off from the network.
    pub(super) fn is_offline(&self) -> bool {
        self.agent.net.offline.get()
    }

    /// Cuts the window's pages off from the network, or connects them
    /// again. Pages that record (automation or Bitter DevTools) are told
    /// through `navigator.onLine` too.
    pub(super) async fn set_offline(self: &Rc<Self>, offline: bool) -> Result<(), RpcError> {
        self.agent.net.offline.set(offline);
        self.rebuild_filter().await?;
        self.refresh_net_scripts();
        Ok(())
    }

    /// The delay of each connection and the speed limit, in kbit/s;
    /// zeros when the network is not slowed down.
    pub(super) fn throttling(&self) -> (u64, u64) {
        self.agent
            .net
            .throttle
            .borrow()
            .as_ref()
            .map_or((0, 0), Throttle::limits)
    }

    /// The address of the throttling proxy while it runs.
    pub(super) fn throttle_proxy(&self) -> Option<String> {
        self.agent
            .net
            .throttle
            .borrow()
            .as_ref()
            .map(Throttle::address)
    }

    /// Slows the window's network down, both its sessions: each
    /// connection waits `latency_ms`, and data moves at most at `kbps`.
    /// Zeros end it.
    pub(super) fn set_throttling(&self, latency_ms: u64, kbps: u64) -> Result<(), RpcError> {
        let net = &self.agent.net;
        let sessions: Vec<webkit6::NetworkSession> = std::iter::once(self.network.clone())
            .chain(self.private_network.borrow().clone())
            .collect();
        if latency_ms == 0 && kbps == 0 {
            if net.throttle.borrow_mut().take().is_some() {
                for session in &sessions {
                    self.apply_network_preferences(
                        session,
                        preferences::current(&self.preferences),
                    );
                }
            }
            return Ok(());
        }
        if net.throttle.borrow().is_none() {
            let proxy = Throttle::start().map_err(|error| {
                failed(
                    ErrorKind::Internal,
                    format!("The throttling proxy could not start: {error}"),
                )
            })?;
            net.throttle.replace(Some(proxy));
            for session in &sessions {
                self.apply_network_preferences(session, preferences::current(&self.preferences));
            }
        }
        if let Some(proxy) = net.throttle.borrow().as_ref() {
            proxy.set(latency_ms, kbps);
        }
        Ok(())
    }

    /// Gives the script of the rules to every page that records. Under
    /// automation that is every page; without it, the pages of open
    /// panels. A page that does not record is left alone, so a panel's
    /// control never starts recording other tabs.
    fn refresh_net_scripts(self: &Rc<Self>) {
        for view in self.watched_views() {
            let log = match (view.agent.get(), view.diagnostics.get()) {
                (Some(log), _) | (None, Some((log, _))) => log.clone(),
                (None, None) => continue,
            };
            self.agent_net_script(&view, &log);
        }
    }

    pub(super) fn cookie_manager(&self) -> Result<webkit6::CookieManager, RpcError> {
        self.network
            .cookie_manager()
            .ok_or_else(|| failed(ErrorKind::Internal, "This session keeps no cookies."))
    }

    pub(super) async fn cookies(
        &self,
        url: Option<&str>,
    ) -> Result<Vec<webkit6::soup::Cookie>, RpcError> {
        let manager = self.cookie_manager()?;
        let found = match url {
            Some(url) => {
                within(
                    DEFAULT_TIMEOUT_MS,
                    "Reading the cookies",
                    manager.cookies_future(url),
                )
                .await?
            }
            None => {
                within(
                    DEFAULT_TIMEOUT_MS,
                    "Reading the cookies",
                    manager.all_cookies_future(),
                )
                .await?
            }
        };
        found.map_err(engine)
    }

    /// Runs a call about the network or the cookies.
    pub(super) async fn automate_network(self: &Rc<Self>, call: Call) -> Result<Value, RpcError> {
        let net = &self.agent.net;
        match call {
            Call::Body { tab, id } => {
                let (_, view) = self.agent_page(tab.as_deref()).await?;
                let (requests, _) = self.agent_watch(&view).network.list(false);
                let entry = requests
                    .into_iter()
                    .find(|request| request.borrow().id == id)
                    .ok_or_else(|| {
                        failed(
                            ErrorKind::NoSuchElement,
                            format!("The network list of this tab has no request {id}."),
                        )
                    })?;
                let (mime, url) = {
                    let entry = entry.borrow();
                    (entry.mime.clone(), entry.url.clone())
                };
                let bytes = request_body(&entry).await?;
                if bytes.len() > MAX_SCREENSHOT_BYTES {
                    return Err(failed(
                        ErrorKind::TooLarge,
                        "The body is too large to send.",
                    ));
                }
                let mut result = json!({
                    "id": id,
                    "url": url,
                    "mime": mime,
                    "size": bytes.len(),
                    "base64": base64::encode(&bytes),
                });
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    result["text"] = json!(text);
                } else {
                    result["message"] = json!(format!(
                        "A body of {} bytes that is not text ({mime}). Save it with -o.",
                        bytes.len()
                    ));
                }
                Ok(result)
            }
            Call::Block { patterns } => {
                self.set_blocked(patterns.clone()).await?;
                Ok(json!({
                    "patterns": patterns,
                    "message": match patterns.len() {
                        0 => "No address is blocked.".to_owned(),
                        count => format!("Blocking requests that match {count} pattern(s)."),
                    },
                }))
            }
            Call::Offline { offline } => {
                self.set_offline(offline).await?;
                Ok(json!({
                    "offline": offline,
                    "message": if offline {
                        "Pages are cut off from the network."
                    } else {
                        "Pages reach the network again."
                    },
                }))
            }
            Call::Mock { rule, clear } => {
                if clear {
                    net.mocks.borrow_mut().clear();
                }
                let added = rule.is_some();
                if let Some(rule) = rule {
                    let mut mocks = net.mocks.borrow_mut();
                    // A new rule for a pattern replaces the old one.
                    mocks.retain(|old| old.pattern != rule.pattern);
                    if mocks.len() >= bitter_agent::protocol::MAX_RULES {
                        return Err(failed(
                            ErrorKind::InvalidParams,
                            "There are too many mock rules. Clear them first.",
                        ));
                    }
                    mocks.push(rule);
                }
                if clear || added {
                    self.apply_net_rules()?;
                }
                let rules: Vec<Value> = net
                    .mocks
                    .borrow()
                    .iter()
                    .map(|rule| {
                        json!({
                            "pattern": rule.pattern,
                            "status": rule.status,
                            "content_type": rule.content_type,
                        })
                    })
                    .collect();
                Ok(json!({
                    "rules": rules,
                    "reach": if net.extension.borrow().is_some() {
                        "every request"
                    } else {
                        "fetch and XMLHttpRequest"
                    },
                }))
            }
            Call::Redirect { rule, clear } => {
                if clear {
                    net.redirects.borrow_mut().clear();
                }
                let added = rule.is_some();
                if let Some((pattern, to)) = rule {
                    // The limits of the session hold for where requests
                    // are sent on to.
                    self.agent_check_host(&to)?;
                    let mut redirects = net.redirects.borrow_mut();
                    // A new rule for a pattern replaces the old one.
                    redirects.retain(|(old, _)| *old != pattern);
                    if redirects.len() >= bitter_agent::protocol::MAX_RULES {
                        return Err(failed(
                            ErrorKind::InvalidParams,
                            "There are too many redirect rules. Clear them first.",
                        ));
                    }
                    redirects.push((pattern, to));
                }
                if clear || added {
                    self.apply_net_rules()?;
                }
                let rules: Vec<Value> = net
                    .redirects
                    .borrow()
                    .iter()
                    .map(|(pattern, to)| json!({ "pattern": pattern, "to": to }))
                    .collect();
                Ok(json!({
                    "redirects": rules,
                    "reach": if net.extension.borrow().is_some() {
                        "every request"
                    } else {
                        "fetch and XMLHttpRequest"
                    },
                }))
            }
            Call::Rewrite { rule, clear } => {
                if clear {
                    net.rewrites.borrow_mut().clear();
                }
                let added = rule.is_some();
                if let Some(rule) = rule {
                    let mut rewrites = net.rewrites.borrow_mut();
                    // A new rule for a pattern replaces the old one.
                    rewrites.retain(|old| old.pattern != rule.pattern);
                    if rewrites.len() >= bitter_agent::protocol::MAX_RULES {
                        return Err(failed(
                            ErrorKind::InvalidParams,
                            "There are too many rewrite rules. Clear them first.",
                        ));
                    }
                    rewrites.push(rule);
                }
                if clear || added {
                    self.apply_net_rules()?;
                }
                let rules: Vec<Value> = net
                    .rewrites
                    .borrow()
                    .iter()
                    .map(|rule| {
                        let set: serde_json::Map<String, Value> =
                            rule.set.iter().cloned().collect();
                        json!({
                            "pattern": rule.pattern,
                            "method": rule.method,
                            "body": rule.body,
                            "set": set,
                        })
                    })
                    .collect();
                Ok(json!({
                    "rewrites": rules,
                    "reach": "fetch, XMLHttpRequest, beacons and form submissions",
                }))
            }
            Call::ExtraHeaders { headers } => {
                if let Some(headers) = headers {
                    net.extra_headers.replace(headers);
                    self.apply_net_rules()?;
                }
                let listed: Vec<Value> = net
                    .extra_headers
                    .borrow()
                    .iter()
                    .map(|(name, value)| json!([name, value]))
                    .collect();
                Ok(json!({ "extra_headers": listed }))
            }
            Call::Throttle { latency_ms, kbps } => {
                self.set_throttling(latency_ms, kbps)?;
                if latency_ms == 0 && kbps == 0 {
                    return Ok(json!({ "message": "The network is not slowed down." }));
                }
                let speed = match kbps {
                    0 => "no speed limit".to_owned(),
                    kbps => format!("at most {kbps} kbit/s"),
                };
                Ok(json!({
                    "latency_ms": latency_ms,
                    "kbps": kbps,
                    "message": format!("Each connection waits {latency_ms} ms, with {speed}."),
                }))
            }
            Call::CookiesList { url, values } => {
                let mut cookies = self.cookies(url.as_deref()).await?;
                let listed: Vec<Value> = cookies
                    .iter_mut()
                    .map(|cookie| {
                        let mut listed = cookie_json(cookie);
                        if !values && let Some(listed) = listed.as_object_mut() {
                            let length = listed
                                .remove("value")
                                .and_then(|value| value.as_str().map(|text| text.chars().count()))
                                .unwrap_or(0);
                            listed.insert("value_length".to_owned(), json!(length));
                        }
                        listed
                    })
                    .collect();
                Ok(json!({ "cookies": listed }))
            }
            Call::CookieSet { cookie } => {
                let Cookie {
                    url,
                    name,
                    value,
                    path,
                    secure,
                    http_only,
                    max_age,
                } = cookie;
                let address = url::Url::parse(&url)
                    .map_err(|_| failed(ErrorKind::InvalidParams, "`url` is not an address."))?;
                let host = address.host_str().unwrap_or_default();
                let mut made = webkit6::soup::Cookie::new(
                    &name,
                    &value,
                    host,
                    path.as_deref().unwrap_or("/"),
                    max_age.map_or(-1, |seconds| seconds as i32),
                );
                made.set_secure(secure);
                made.set_http_only(http_only);
                within(
                    DEFAULT_TIMEOUT_MS,
                    "Storing the cookie",
                    self.cookie_manager()?.add_cookie_future(&made),
                )
                .await?
                .map_err(engine)?;
                Ok(json!({ "message": format!("Stored the cookie {name} for {host}.") }))
            }
            Call::CookieDelete { name, url } => {
                let manager = self.cookie_manager()?;
                let mut deleted = 0;
                for mut cookie in self.cookies(url.as_deref()).await? {
                    if cookie.name().as_deref() == Some(name.as_str()) {
                        within(
                            DEFAULT_TIMEOUT_MS,
                            "Deleting the cookie",
                            manager.delete_cookie_future(&cookie),
                        )
                        .await?
                        .map_err(engine)?;
                        deleted += 1;
                    }
                }
                Ok(json!({
                    "deleted": deleted,
                    "message": format!("Deleted {deleted} cookie(s) named {name}."),
                }))
            }
            Call::CookiesClear => {
                let manager = self.cookie_manager()?;
                let cookies = self.cookies(None).await?;
                let count = cookies.len();
                for cookie in cookies {
                    within(
                        DEFAULT_TIMEOUT_MS,
                        "Deleting the cookie",
                        manager.delete_cookie_future(&cookie),
                    )
                    .await?
                    .map_err(engine)?;
                }
                Ok(json!({
                    "deleted": count,
                    "message": format!("Deleted {count} cookie(s)."),
                }))
            }
            _ => Err(failed(ErrorKind::Internal, "Not a network call.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocking_rules_become_a_content_filter() {
        assert_eq!(filter_rules(&[], false), json!([]));
        assert_eq!(
            filter_rules(
                &["*.png".to_owned(), "https://ads.example/*".to_owned()],
                false
            ),
            json!([
                { "trigger": { "url-filter": "^.*\\.png$" }, "action": { "type": "block" } },
                { "trigger": { "url-filter": "^https:\\/\\/ads\\.example\\/.*$" },
                  "action": { "type": "block" } },
            ])
        );
        assert_eq!(
            filter_rules(&["*.png".to_owned()], true),
            json!([{ "trigger": { "url-filter": ".*" }, "action": { "type": "block" } }])
        );
    }
}
