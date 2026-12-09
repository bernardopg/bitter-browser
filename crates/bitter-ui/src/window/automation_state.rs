//! The storage state of an automation session: the cookies of the
//! session and the local storage of its sites, saved to load again in
//! another session.
//!
//! Cookies are stored at once. The engine has no way to write the local
//! storage of a site that is not open, so a loaded state waits: a script
//! gives each site its items when a page of that site next starts, before
//! the page's own scripts run.

use super::Browser;
use super::automation::{failed, page_call, within};
use super::automation_net::{cookie_json, engine};
use crate::webview::agent_log::AgentLog;
use crate::webview::tab::TabView;
use bitter_agent::protocol::{
    DEFAULT_TIMEOUT_MS, ErrorKind, RpcError, STATE_VERSION, StateCookie, StateOrigin,
};
use serde_json::{Map, Value, json};
use std::rc::Rc;
use webkit6::prelude::*;

/// Writes the items of the page's site, at the start of a page.
const STATE_SCRIPT: &str = "(() => { const items = (__CONFIG__)[location.origin]; \
    if (!items) { return; } \
    try { for (const [key, value] of items[0]) { localStorage.setItem(key, value); } \
    for (const [key, value] of items[1]) { sessionStorage.setItem(key, value); } } catch {} })();";

/// What a site kept: its local storage, and the session storage of a tab
/// of it.
pub(super) type Stored = (Vec<(String, String)>, Vec<(String, String)>);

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
    /// Gives a page the script of the local storage that waits for its
    /// site, or takes the script away when nothing waits.
    pub(super) fn agent_state_script(&self, view: &TabView, log: &AgentLog) {
        if let Some(old) = log.state_script.borrow_mut().take() {
            view.content.remove_script(&old);
        }
        let pending = self.agent.pending_storage.borrow();
        if pending.is_empty() {
            return;
        }
        let config: Map<String, Value> = pending
            .iter()
            .map(|(origin, items)| (origin.clone(), json!(items)))
            .collect();
        let script = webkit6::UserScript::new(
            &STATE_SCRIPT.replace("__CONFIG__", &Value::Object(config).to_string()),
            webkit6::UserContentInjectedFrames::TopFrame,
            webkit6::UserScriptInjectionTime::Start,
            &[],
            &[],
        );
        view.content.add_script(&script);
        log.state_script.replace(Some(script));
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
            .retain(|origin, _| !shown.contains(origin));
        if self.agent.pending_storage.borrow().len() != before {
            self.refresh_state_scripts();
        }
    }

    /// The cookies of the session and the local storage of the open
    /// sites.
    pub(super) async fn state_save(self: &Rc<Self>) -> Result<Value, RpcError> {
        let mut cookies = self.cookies(None).await?;
        let cookies: Vec<Value> = cookies.iter_mut().map(cookie_json).collect();
        // What was loaded and not opened yet is still part of the state.
        let mut origins: std::collections::BTreeMap<String, (Value, Value)> = self
            .agent
            .pending_storage
            .borrow()
            .iter()
            .map(|(origin, (local, session))| (origin.clone(), (object(local), object(session))))
            .collect();
        for view in self.watched_views() {
            if view.web.is_loading() || origin_of(&view.web.uri().unwrap_or_default()).is_none() {
                continue;
            }
            // A page that cannot be asked, such as one that crashed, has
            // no storage to save.
            let Ok(read) = page_call(&view, "storage", json!({}), DEFAULT_TIMEOUT_MS).await else {
                continue;
            };
            let filled = |name: &str| {
                read[name]
                    .as_object()
                    .is_some_and(|items| !items.is_empty())
            };
            if let Some(origin) = read["origin"].as_str()
                && (filled("items") || filled("session"))
            {
                // The local storage is the site's; the session storage is
                // this tab's, and the first tab of a site gives it.
                let entry = origins
                    .entry(origin.to_owned())
                    .or_insert_with(|| (json!({}), json!({})));
                entry.0 = read["items"].clone();
                if entry.1.as_object().is_none_or(Map::is_empty) {
                    entry.1 = read["session"].clone();
                }
            }
        }
        let origins: Vec<Value> = origins
            .into_iter()
            .map(|(origin, (local, session))| {
                let mut entry = json!({ "origin": origin, "local_storage": local });
                if session.as_object().is_some_and(|items| !items.is_empty()) {
                    entry["session_storage"] = session;
                }
                entry
            })
            .collect();
        Ok(json!({
            "cookies_saved": cookies.len(),
            "origins_saved": origins.len(),
            "state": { "version": STATE_VERSION, "cookies": cookies, "origins": origins },
        }))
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
        {
            let mut pending = self.agent.pending_storage.borrow_mut();
            for origin in origins {
                if !origin.local_storage.is_empty() || !origin.session_storage.is_empty() {
                    pending.insert(
                        origin.origin,
                        (origin.local_storage, origin.session_storage),
                    );
                }
            }
        }
        // A site that is open gets its items now.
        for view in self.watched_views() {
            let Some(origin) = origin_of(&view.web.uri().unwrap_or_default()) else {
                continue;
            };
            let items = self.agent.pending_storage.borrow().get(&origin).cloned();
            if let Some((local, session)) = items.filter(|_| !view.web.is_loading()) {
                page_call(
                    &view,
                    "storage",
                    json!({ "items": object(&local), "session": object(&session) }),
                    DEFAULT_TIMEOUT_MS,
                )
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
            }
        }
        self.refresh_state_scripts();
        self.settle_storage();
        let mut message = format!(
            "Stored {stored} cookie(s); the local storage of {sites} site(s) is given to them \
             when they are opened."
        );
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
