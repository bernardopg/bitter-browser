//! The storage state of an automation session: the cookies of the
//! session and the local storage, session storage and IndexedDB
//! databases of its sites, saved to load again in another session.
//!
//! Cookies are stored at once. The engine has no way to write the storage
//! of a site that is not open, so a loaded state waits: a script gives
//! each site its storage when a page of that site next starts, before the
//! page's own scripts run.
//!
//! Frames of other sites keep their storage apart for each site they are
//! in: their entries name that site's origin (`top_origin`), and they are
//! given back only to frames of their origin in a page of that origin.
//!
//! The engine cannot read the storage of a site that is not open either.
//! To save it, the browser shows an empty document of that site in a view
//! that is in no window, loaded from no server, and reads the storage
//! there.

use super::Browser;
use super::automation::{failed, page_call, pause, web_call, within};
use super::automation_net::{cookie_json, engine};
use crate::webview::agent_log::AgentLog;
use crate::webview::tab::TabView;
use bitter_agent::protocol::{
    DEFAULT_TIMEOUT_MS, ErrorKind, RpcError, STATE_VERSION, StateCookie, StateOrigin,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::{Duration, Instant};
use webkit6::prelude::*;

/// Reads and writes IndexedDB databases; shared with the page script.
const IDB_SCRIPT: &str = include_str!("../automation/idb.js");

/// Writes the storage of the page's site, at the start of a page or of a
/// frame. A frame's storage goes only to a frame in a page of its top
/// origin, as `location.ancestorOrigins` names it.
const STATE_SCRIPT: &str = "const saved = (__CONFIG__); \
    if (location.origin !== saved.origin) { return; } \
    if (saved.top) { const above = location.ancestorOrigins; \
      if (window === window.top || !above || above[above.length - 1] !== saved.top) { return; } } \
    try { for (const [key, value] of saved.local) { localStorage.setItem(key, value); } \
    for (const [key, value] of saved.session) { sessionStorage.setItem(key, value); } } catch {} \
    if (saved.indexed_db.length) { try { idbWrite(saved.indexed_db).catch(() => {}); } catch {} } \
    if (saved.cache_storage.length) { try { cachesWrite(saved.cache_storage).catch(() => {}); } catch {} } \
    if (saved.service_workers.length) { workersWrite(saved.service_workers); } \
    try { window.webkit?.messageHandlers?.bitterAgentConsole?.postMessage( \
      JSON.stringify({ state_applied: saved.key })); } catch {}";

/// The key of a pending entry: the origin, and for a frame the origin of
/// the page it is in.
fn pending_key(origin: &str, top: Option<&str>) -> String {
    match top {
        Some(top) => format!("{origin} in {top}"),
        None => origin.to_owned(),
    }
}

/// The most sites that are not open whose storage a save reads.
const MAX_CLOSED_SITES: usize = 200;
/// How long reading the storage of the sites that are not open may take.
const CLOSED_SITES_TIME: Duration = Duration::from_secs(60);

/// What a site kept: its local storage, the session storage of a tab of
/// it, its IndexedDB databases, its caches and its service workers. For a
/// frame of another site, also the origin of the page it was in.
#[derive(Clone, Default)]
pub(super) struct Stored {
    pub(super) origin: String,
    pub(super) top: Option<String>,
    pub(super) local: Vec<(String, String)>,
    pub(super) session: Vec<(String, String)>,
    pub(super) indexed_db: Vec<Value>,
    pub(super) cache_storage: Vec<Value>,
    pub(super) service_workers: Vec<Value>,
}

impl Stored {
    /// The entry of a saved state.
    fn to_entry(&self) -> Value {
        let mut entry = json!({ "origin": self.origin, "local_storage": object(&self.local) });
        if let Some(top) = &self.top {
            entry["top_origin"] = json!(top);
        }
        for (name, list) in [
            ("indexed_db", &self.indexed_db),
            ("cache_storage", &self.cache_storage),
            ("service_workers", &self.service_workers),
        ] {
            if !list.is_empty() {
                entry[name] = json!(list);
            }
        }
        if !self.session.is_empty() {
            entry["session_storage"] = object(&self.session);
        }
        entry
    }

    /// What a page script read, as an entry; None for nothing worth
    /// keeping.
    fn from_read(read: &Value, top: Option<String>) -> Option<Self> {
        let origin = read["origin"].as_str()?.to_owned();
        let pairs = |name: &str| -> Vec<(String, String)> {
            read[name]
                .as_object()
                .map(|items| {
                    items
                        .iter()
                        .map(|(key, value)| (key.clone(), value.as_str().unwrap_or("").to_owned()))
                        .collect()
                })
                .unwrap_or_default()
        };
        let list = |name: &str| read[name].as_array().cloned().unwrap_or_default();
        let stored = Self {
            origin,
            top,
            local: pairs("items"),
            session: pairs("session"),
            indexed_db: list("indexed_db"),
            cache_storage: list("cache_storage")
                .into_iter()
                .filter(|cache| {
                    cache["entries"]
                        .as_array()
                        .is_some_and(|entries| !entries.is_empty())
                })
                .collect(),
            service_workers: list("service_workers"),
        };
        (!stored.local.is_empty()
            || !stored.session.is_empty()
            || !stored.indexed_db.is_empty()
            || !stored.cache_storage.is_empty()
            || !stored.service_workers.is_empty())
        .then_some(stored)
    }
}

fn object(items: &[(String, String)]) -> Value {
    Value::Object(
        items
            .iter()
            .map(|(key, value)| (key.clone(), json!(value)))
            .collect(),
    )
}

/// The origin of a web address, such as `https://example.org`.
fn origin_of(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .then(|| url.origin().ascii_serialization())
}

/// Whether a cookie of `domain` reaches one of `hosts` or their
/// subdomains: a cookie of the host itself, of one of its subdomains, or
/// of a domain the host belongs to (`.google.com` for
/// `accounts.google.com`).
pub(super) fn sent_to(domain: &str, hosts: &[String]) -> bool {
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    if domain.is_empty() || !domain.contains('.') {
        return false;
    }
    hosts.iter().any(|host| {
        let host = host.to_ascii_lowercase();
        domain == host
            || domain.ends_with(&format!(".{host}"))
            || host.ends_with(&format!(".{domain}"))
    })
}

impl Browser {
    /// Gives a page the scripts of the storage that waits for its sites,
    /// or takes them away when nothing waits.
    pub(super) fn agent_state_script(&self, view: &TabView, log: &AgentLog) {
        for old in log.state_scripts.borrow_mut().drain(..) {
            view.content.remove_script(&old);
        }
        for stored in self.agent.pending_storage.borrow().values() {
            let Ok(url) = url::Url::parse(&stored.origin) else {
                continue;
            };
            let config = json!({
                "key": pending_key(&stored.origin, stored.top.as_deref()),
                "origin": stored.origin,
                "top": stored.top,
                "local": stored.local,
                "session": stored.session,
                "indexed_db": stored.indexed_db,
                "cache_storage": stored.cache_storage,
                "service_workers": stored.service_workers,
            });
            let source = format!(
                "(() => {{\n{IDB_SCRIPT}\n{}\n}})();",
                STATE_SCRIPT.replace("__CONFIG__", &config.to_string())
            );
            // Only the pages of the site get the script; a pattern has no
            // port, so the script checks the origin again.
            let pattern = format!("{}://{}/*", url.scheme(), url.host_str().unwrap_or(""));
            let frames = if stored.top.is_some() {
                webkit6::UserContentInjectedFrames::AllFrames
            } else {
                webkit6::UserContentInjectedFrames::TopFrame
            };
            let script = webkit6::UserScript::new(
                &source,
                frames,
                webkit6::UserScriptInjectionTime::Start,
                &[pattern.as_str()],
                &[],
            );
            view.content.add_script(&script);
            log.state_scripts.borrow_mut().push(script);
        }
    }

    /// A page or a frame took the storage that waited for it: what it
    /// changes from now on is its own.
    pub(super) fn state_applied(self: &Rc<Self>, key: &str) {
        if self
            .agent
            .pending_storage
            .borrow_mut()
            .remove(key)
            .is_some()
        {
            self.refresh_state_scripts();
        }
    }

    fn refresh_state_scripts(self: &Rc<Self>) {
        for view in self.watched_views() {
            let log = self.agent_watch(&view);
            self.agent_state_script(&view, &log);
        }
    }

    /// Forgets the local storage of the sites that have been opened since
    /// it was loaded: they have it now, and what they change is theirs.
    pub(super) fn settle_storage(self: &Rc<Self>) {
        if self.agent.pending_storage.borrow().is_empty() {
            return;
        }
        let shown: Vec<String> = self
            .watched_views()
            .iter()
            .filter(|view| !view.web.is_loading())
            .filter_map(|view| origin_of(&view.web.uri().unwrap_or_default()))
            .collect();
        let before = self.agent.pending_storage.borrow().len();
        self.agent
            .pending_storage
            .borrow_mut()
            // A frame's entry waits until its frame says it took it.
            .retain(|_, stored| stored.top.is_some() || !shown.contains(&stored.origin));
        if self.agent.pending_storage.borrow().len() != before {
            self.refresh_state_scripts();
        }
    }

    /// The sites, other than `open`, whose storage the profile keeps: the
    /// sites of the history and of the tabs for which the engine has
    /// local storage or IndexedDB databases.
    async fn closed_sites(&self, open: &BTreeSet<String>) -> Vec<String> {
        let Some(manager) = self.network.website_data_manager() else {
            return Vec::new();
        };
        let types = webkit6::WebsiteDataTypes::LOCAL_STORAGE
            | webkit6::WebsiteDataTypes::INDEXEDDB_DATABASES;
        let Ok(Ok(records)) = within(
            DEFAULT_TIMEOUT_MS,
            "Listing the sites with storage",
            manager.fetch_future(types),
        )
        .await
        else {
            return Vec::new();
        };
        // The engine names the site a record belongs to, such as
        // `example.org`, not the origins of its storage.
        let names: Vec<String> = records
            .iter()
            .filter_map(|record| record.name())
            .map(|name| name.to_ascii_lowercase())
            .collect();
        if names.is_empty() {
            return Vec::new();
        }
        let mut seen: Vec<String> = self.history.urls_since(0).unwrap_or_default();
        seen.extend(
            self.all_tabs()
                .iter()
                .filter_map(|(_, tab)| tab.view())
                .filter_map(|view| view.web.uri().map(|uri| uri.to_string())),
        );
        let mut sites = BTreeSet::new();
        for uri in seen {
            let Some(origin) = origin_of(&uri) else {
                continue;
            };
            let host = url::Url::parse(&origin)
                .ok()
                .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
                .unwrap_or_default();
            let kept = names
                .iter()
                .any(|name| host == *name || host.ends_with(&format!(".{name}")));
            if kept && !open.contains(&origin) {
                sites.insert(origin);
            }
        }
        sites.into_iter().take(MAX_CLOSED_SITES).collect()
    }

    /// Reads the storage of sites that are not open: an empty document of
    /// each, from no server, in a view in no window.
    async fn read_closed_sites(&self, sites: &[String]) -> Vec<Value> {
        if sites.is_empty() {
            return Vec::new();
        }
        let settings = webkit6::Settings::new();
        settings.set_enable_javascript(true);
        let content = webkit6::UserContentManager::new();
        let web = webkit6::WebView::builder()
            .network_session(&self.network)
            .settings(&settings)
            .user_content_manager(&content)
            .build();
        let began = Instant::now();
        let mut read = Vec::new();
        for site in sites {
            if began.elapsed() > CLOSED_SITES_TIME {
                break;
            }
            let address = format!("{site}/");
            web.load_html("<!doctype html><title></title>", Some(&address));
            let started = Instant::now();
            while (web.is_loading() || web.uri().as_deref() != Some(address.as_str()))
                && started.elapsed() < Duration::from_secs(5)
            {
                pause(Duration::from_millis(20)).await;
            }
            if let Ok(found) = web_call(&web, "storage", json!({}), DEFAULT_TIMEOUT_MS).await {
                read.push(found);
            }
        }
        web.try_close();
        read
    }

    /// The cookies of the session and the storage of the sites: of those
    /// open in a tab as their pages have it, with their frames of other
    /// sites, of the others as the profile keeps it.
    pub(super) async fn state_save(self: &Rc<Self>) -> Result<Value, RpcError> {
        let mut cookies = self.cookies(None).await?;
        let cookies: Vec<Value> = cookies.iter_mut().map(cookie_json).collect();
        // What was loaded and not opened yet is still part of the state.
        let mut origins: BTreeMap<String, Stored> = self.agent.pending_storage.borrow().clone();
        let mut open = BTreeSet::new();
        let mut skipped = Vec::new();
        let mut take = |read: &Value, top: Option<String>, from_tab: bool| {
            let Some(origin) = read["origin"].as_str() else {
                return;
            };
            for (field, kind) in [
                ("indexed_db_skipped", "databases"),
                ("cache_storage_skipped", "cache entries"),
            ] {
                if let Some(names) = read[field].as_array().filter(|list| !list.is_empty()) {
                    skipped.push(json!({ "origin": origin, kind: names }));
                }
            }
            let Some(stored) = Stored::from_read(read, top.clone()) else {
                return;
            };
            let key = pending_key(origin, top.as_deref());
            // The local storage and the rest are the site's; the session
            // storage is a tab's, and the first tab of a site gives it.
            match origins.get_mut(&key) {
                Some(known) if from_tab && !known.session.is_empty() => {
                    let session = std::mem::take(&mut known.session);
                    *known = stored;
                    known.session = session;
                }
                _ => {
                    origins.insert(key, stored);
                }
            }
        };
        for view in self.watched_views() {
            let Some(origin) = origin_of(&view.web.uri().unwrap_or_default()) else {
                continue;
            };
            if view.web.is_loading() {
                continue;
            }
            // A page that cannot be asked, such as one that crashed, has
            // no storage to save.
            let Ok(read) = page_call(
                &view,
                "storage",
                json!({ "frames": true }),
                DEFAULT_TIMEOUT_MS,
            )
            .await
            else {
                continue;
            };
            take(&read, None, true);
            for frame in read["frames"].as_array().into_iter().flatten() {
                if frame["origin"]
                    .as_str()
                    .is_some_and(|inner| inner != origin)
                {
                    take(frame, Some(origin.clone()), true);
                }
            }
            open.insert(origin);
        }
        let closed = self.closed_sites(&open).await;
        for read in self.read_closed_sites(&closed).await {
            take(&read, None, false);
        }
        let entries: Vec<Value> = origins.values().map(Stored::to_entry).collect();
        let count = |field: &str| -> usize {
            entries
                .iter()
                .filter_map(|entry| entry[field].as_array())
                .map(Vec::len)
                .sum()
        };
        let mut result = json!({
            "cookies_saved": cookies.len(),
            "origins_saved": entries.len(),
            "databases_saved": count("indexed_db"),
            "caches_saved": count("cache_storage"),
            "service_workers_saved": count("service_workers"),
            "state": { "version": STATE_VERSION, "cookies": cookies, "origins": entries },
        });
        if !skipped.is_empty() {
            // Too large for one save: named, not left out in silence.
            result["indexed_db_skipped"] = json!(skipped);
        }
        Ok(result)
    }

    /// The cookies that `hosts`, their subdomains and the sites they
    /// belong to get, as a storage state without local storage: the
    /// sign-ins a person shares with the `Agent` profile.
    pub(super) async fn sign_in_state(
        self: &Rc<Self>,
        hosts: &[String],
    ) -> Result<Value, RpcError> {
        let mut cookies = self.cookies(None).await?;
        let cookies: Vec<Value> = cookies
            .iter_mut()
            .filter_map(|cookie| {
                let domain = cookie.domain()?;
                sent_to(domain.as_str(), hosts).then(|| cookie_json(cookie))
            })
            .collect();
        Ok(json!({
            "version": STATE_VERSION,
            "cookies": cookies,
            "origins": [],
        }))
    }

    /// Stores the cookies of a saved state and keeps the local storage of
    /// its sites for when they are opened.
    pub(super) async fn state_load(
        self: &Rc<Self>,
        cookies: Vec<StateCookie>,
        origins: Vec<StateOrigin>,
    ) -> Result<Value, RpcError> {
        let manager = self.cookie_manager()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);
        let (mut stored, mut expired) = (0, 0);
        for cookie in cookies {
            let max_age = match cookie.expires {
                Some(expires) if expires <= now => {
                    expired += 1;
                    continue;
                }
                Some(expires) => i32::try_from(expires - now).unwrap_or(i32::MAX),
                None => -1,
            };
            let mut made = webkit6::soup::Cookie::new(
                &cookie.name,
                &cookie.value,
                &cookie.domain,
                &cookie.path,
                max_age,
            );
            made.set_secure(cookie.secure);
            made.set_http_only(cookie.http_only);
            within(
                DEFAULT_TIMEOUT_MS,
                "Storing the cookie",
                manager.add_cookie_future(&made),
            )
            .await?
            .map_err(engine)?;
            stored += 1;
        }
        let sites = origins.len();
        let mut frame_writes = Vec::new();
        {
            let mut pending = self.agent.pending_storage.borrow_mut();
            for origin in origins {
                let stored = Stored {
                    origin: origin.origin,
                    top: origin.top_origin,
                    local: origin.local_storage,
                    session: origin.session_storage,
                    indexed_db: origin.indexed_db,
                    cache_storage: origin.cache_storage,
                    service_workers: origin.service_workers,
                };
                if Stored::from_read(
                    &json!({
                        "origin": stored.origin,
                        "items": object(&stored.local),
                        "session": object(&stored.session),
                        "indexed_db": stored.indexed_db,
                        "cache_storage": stored.cache_storage,
                        "service_workers": stored.service_workers,
                    }),
                    None,
                )
                .is_none()
                {
                    continue;
                }
                if stored.top.is_some() {
                    frame_writes.push(stored.clone());
                }
                pending.insert(pending_key(&stored.origin, stored.top.as_deref()), stored);
            }
        }
        // A site that is open gets its storage now, and so do its frames.
        let mut waiting = Vec::new();
        for view in self.watched_views() {
            let Some(origin) = origin_of(&view.web.uri().unwrap_or_default()) else {
                continue;
            };
            if view.web.is_loading() {
                continue;
            }
            let stored = self.agent.pending_storage.borrow().get(&origin).cloned();
            let frames: Vec<Value> = frame_writes
                .iter()
                .filter(|frame| frame.top.as_deref() == Some(origin.as_str()))
                .map(Stored::to_entry)
                .collect();
            if stored.is_none() && frames.is_empty() {
                continue;
            }
            let mut input = json!({ "frame_writes": frames });
            if let Some(stored) = &stored {
                input["items"] = object(&stored.local);
                input["session"] = object(&stored.session);
                input["indexed_db"] = json!(stored.indexed_db);
                input["cache_storage"] = json!(stored.cache_storage);
                input["service_workers"] = json!(stored.service_workers);
            }
            let written = page_call(&view, "storage", input, DEFAULT_TIMEOUT_MS)
                .await
                .map_err(|error| {
                    failed(
                        ErrorKind::Internal,
                        format!(
                            "The storage of {origin} could not be written: {}",
                            error.message
                        ),
                    )
                })?;
            match written["indexed_db"].as_str() {
                Some("waiting") => waiting.push(origin),
                Some(problem) if problem.starts_with("not written") => {
                    return Err(failed(
                        ErrorKind::Internal,
                        format!("The IndexedDB of {origin} is {problem}"),
                    ));
                }
                _ => {}
            }
        }
        self.refresh_state_scripts();
        self.settle_storage();
        let mut message = format!(
            "Stored {stored} cookie(s); the storage of {sites} site(s) is given to them \
             when they are opened."
        );
        if !waiting.is_empty() {
            message.push_str(&format!(
                " The IndexedDB of {} is written when its page closes its databases.",
                waiting.join(", ")
            ));
        }
        if expired > 0 {
            message.push_str(&format!(
                " {expired} cookie(s) had expired and were left out."
            ));
        }
        Ok(json!({
            "cookies_stored": stored,
            "cookies_expired": expired,
            "origins": sites,
            "message": message,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::sent_to;

    #[test]
    fn shared_sign_ins_are_the_cookies_the_sites_get() {
        let hosts = ["github.com".to_owned(), "accounts.google.com".to_owned()];
        for (domain, sent) in [
            ("github.com", true),
            (".github.com", true),
            ("api.github.com", true),
            ("GitHub.COM", true),
            ("notgithub.com", false),
            ("github.com.evil.example", false),
            // The site the host belongs to.
            (".google.com", true),
            ("google.com", true),
            ("mail.google.com", false),
            ("com", false),
            (".com", false),
            ("", false),
        ] {
            assert_eq!(sent_to(domain, &hosts), sent, "{domain}");
        }
    }
}
