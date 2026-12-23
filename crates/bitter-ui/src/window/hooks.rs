//! What the preferences dialog reads from and changes in the browser.

use super::*;
use crate::preferences::{BackupPreview, ClearRequest, ExportKind, Hooks};
use bitter_core::backup;
use bitter_core::records::SitePermission;
use std::path::Path;
use webkit6::WebsiteDataTypes;

struct BrowserHooks(Weak<Browser>);

/// What *Cookies and site data* removes besides the cookies: in the
/// preferences' *Clear Browsing Data* and in the Storage panel's *Clear
/// Site Data*.
pub(super) const SITE_DATA: WebsiteDataTypes = WebsiteDataTypes::LOCAL_STORAGE
    .union(WebsiteDataTypes::SESSION_STORAGE)
    .union(WebsiteDataTypes::INDEXEDDB_DATABASES)
    .union(WebsiteDataTypes::SERVICE_WORKER_REGISTRATIONS)
    .union(WebsiteDataTypes::DOM_CACHE)
    .union(WebsiteDataTypes::OFFLINE_APPLICATION_CACHE)
    .union(WebsiteDataTypes::ITP)
    .union(WebsiteDataTypes::DEVICE_ID_HASH_SALT);

impl Browser {
    pub(super) fn hooks(self: &Rc<Self>) -> Rc<dyn Hooks> {
        Rc::new(BrowserHooks(Rc::downgrade(self)))
    }

    /// Removes the requested data. `done` gets the first error, if any.
    fn clear_data(&self, request: ClearRequest, done: Box<dyn FnOnce(Result<(), String>)>) {
        // Site data goes in the network process, after the history: the
        // log says when all of it is gone (the smoke test waits for it).
        let done: Box<dyn FnOnce(Result<(), String>)> = Box::new(move |result| {
            match &result {
                Ok(()) => tracing::info!("Browsing data cleared"),
                Err(error) => tracing::warn!("Some browsing data could not be cleared: {error}"),
            }
            done(result);
        });
        let mut error = None;
        // WebKitGTK can only delete all cookies, not those set in a time
        // range. For a range, remove the cookies of the sites visited in it,
        // which must be read before the history is cleared.
        let cookie_hosts = match (request.site_data, request.since) {
            (true, Some(since)) => match self.history.urls_since(since) {
                Ok(urls) => Some(visited_hosts(&urls)),
                Err(failure) => {
                    error = Some(failure.to_string());
                    Some(Vec::new())
                }
            },
            _ => None,
        };
        if request.history {
            if let Err(failure) = self.history.clear_since(request.since) {
                tracing::warn!("Could not clear history: {failure}");
                error.get_or_insert(failure.to_string());
            }
            // The icon database keeps the address of every page with an
            // icon. WebKit can only empty it, so a range removes them all;
            // an icon comes back with the next visit.
            self.favicons.borrow_mut().clear();
            if let Some(icons) = self
                .network
                .website_data_manager()
                .and_then(|data| data.favicon_database())
            {
                icons.clear();
            }
            // Closed tabs and the New Tab page would show cleared pages.
            self.closed.borrow_mut().clear();
            self.refresh_new_tab_pages();
        }
        if request.downloads {
            self.downloads.clear_finished();
        }
        // What the open panels of Bitter DevTools recorded is page
        // activity too: messages, addresses and bodies (ADR 0002).
        for (_, tab) in self.all_tabs() {
            if let Some(view) = tab.view() {
                super::panels::clear_panel_data(&view);
            }
        }
        let Some(manager) = self.network.website_data_manager() else {
            done(Err(crate::i18n::tr("Website data is unavailable").into()));
            return;
        };
        let everything = glib::TimeSpan(0);
        let range = glib::TimeSpan(request.since.map_or(0, |since| {
            (glib::real_time() / 1_000_000 - since).max(1) * 1_000_000
        }));
        let mut first = Vec::new();
        let mut last = Vec::new();
        if request.cache {
            // Always all of it: WebKit reads the age of a cached file from
            // an attribute it does not write on Linux, so for a range it
            // kept every file (WebKitGTK 2.54.5, 2026-12-22).
            first.push((
                WebsiteDataTypes::DISK_CACHE | WebsiteDataTypes::MEMORY_CACHE,
                everything,
            ));
        }
        if request.site_data {
            // The sites that asked for HTTPS only (HSTS) are a list of
            // sites visited.
            let types = SITE_DATA | WebsiteDataTypes::HSTS_CACHE;
            if cookie_hosts.is_none() {
                first.push((types | WebsiteDataTypes::COOKIES, everything));
            } else {
                // Tracking prevention, when it is cleared, notes the sites
                // that still have cookies: it goes after the cookies.
                first.push((types.difference(WebsiteDataTypes::ITP), range));
                last.push((WebsiteDataTypes::ITP, range));
            }
        }
        let then = {
            let manager = manager.clone();
            move |error| {
                let hosts = cookie_hosts.unwrap_or_default();
                let after = manager.clone();
                remove_cookies(
                    &manager,
                    hosts,
                    error,
                    Box::new(move |result| clear_in_turn(&after, last, result.err(), done)),
                );
            }
        };
        clear_in_turn(
            &manager,
            first,
            error,
            Box::new(move |result| then(result.err())),
        );
    }

    /// Writes bookmarks, or bookmarks and history, to a file.
    fn export(&self, kind: ExportKind, path: &Path) -> Result<String, String> {
        let bookmarks = self.bookmarks.export().map_err(|error| error.to_string())?;
        let (bytes, message) = match kind {
            ExportKind::Bookmarks => (
                backup::bookmarks_to_html(&bookmarks).into_bytes(),
                crate::i18n::tr("Exported {items}")
                    .replace("{items}", &count(bookmarks.len(), "bookmark")),
            ),
            ExportKind::Backup => {
                let history = self.history.export().map_err(|error| error.to_string())?;
                (
                    backup::to_json(&bookmarks, &history, glib::real_time() / 1_000_000),
                    crate::i18n::tr("Exported {bookmarks} and {history}")
                        .replace("{bookmarks}", &count(bookmarks.len(), "bookmark"))
                        .replace("{history}", &count_entries(history.len())),
                )
            }
        };
        backup::write(path, &bytes).map_err(|error| error.to_string())?;
        Ok(message)
    }

    /// Adds the bookmarks and history of a backup file to the profile.
    fn import_backup(&self, path: &Path) -> Result<String, String> {
        let backup = backup::read(path).map_err(|error| error.to_string())?;
        let bookmarks = self
            .bookmarks
            .import(&backup.bookmarks)
            .map_err(|error| error.to_string())?;
        let history = self
            .history
            .import(&backup.history)
            .map_err(|error| error.to_string())?;
        self.refresh_internal_pages();
        if let Some(tab) = self.active() {
            self.refresh_bookmark(&tab.uri());
        }
        let mut message = crate::i18n::tr("Imported {items}")
            .replace("{items}", &count(bookmarks.added, "bookmark"));
        if !backup.history.is_empty() {
            message.push_str(
                &crate::i18n::tr(" and {items}").replace("{items}", &count_entries(history.added)),
            );
        }
        let kept = bookmarks.kept + history.kept;
        if kept > 0 {
            message.push_str("; ");
            message.push_str(
                &crate::i18n::tr("{kept} already here").replace("{kept}", &kept.to_string()),
            );
        }
        Ok(message)
    }

    /// Reloads open internal pages after their lists changed.
    fn refresh_internal_pages(&self) {
        for group in self.workspaces.borrow().iter() {
            for tab in &group.tabs {
                if let Some(view) = tab.view() {
                    self.reload_internal_page(tab, &view);
                }
            }
        }
    }

    /// Reloads open New Tab pages so their frequent sites stay current.
    pub(super) fn refresh_new_tab_pages(&self) {
        for group in self.workspaces.borrow().iter() {
            for tab in &group.tabs {
                if tab.uri() == HOME_URI
                    && let Some(view) = tab.view()
                {
                    self.reload_internal_page(tab, &view);
                }
            }
        }
    }
}

impl Hooks for BrowserHooks {
    fn applied(&self, preferences: Preferences) {
        if let Some(browser) = self.0.upgrade() {
            browser.apply_preferences(preferences);
        }
    }

    fn site_permissions(&self) -> Vec<SitePermission> {
        self.0
            .upgrade()
            .map(|browser| browser.sites.borrow().permissions().to_vec())
            .unwrap_or_default()
    }

    fn set_permission(&self, origin: &str, permission: Permission, allowed: Option<bool>) {
        if let Some(browser) = self.0.upgrade() {
            browser.set_site_permission(origin, permission, allowed);
        }
    }

    fn reset_permissions(&self) {
        if let Some(browser) = self.0.upgrade() {
            browser.reset_site_permissions();
        }
    }

    fn unblocked_sites(&self) -> Vec<String> {
        self.0
            .upgrade()
            .map(|browser| browser.sites.borrow().unblocked().to_vec())
            .unwrap_or_default()
    }

    fn set_unblocked(&self, host: &str, unblocked: bool) {
        if let Some(browser) = self.0.upgrade() {
            browser.set_unblocked(host, unblocked);
        }
    }

    fn blocking_status(&self) -> String {
        self.0
            .upgrade()
            .map(|browser| browser.blocker.status().describe())
            .unwrap_or_default()
    }

    fn update_filter_lists(&self) {
        if let Some(browser) = self.0.upgrade() {
            browser.blocker.update_now();
        }
    }

    fn export(&self, kind: ExportKind, path: &Path) -> Result<String, String> {
        match self.0.upgrade() {
            Some(browser) => browser.export(kind, path),
            None => Err(crate::i18n::tr(CLOSED).into()),
        }
    }

    fn preview_backup(&self, path: &Path) -> Result<BackupPreview, String> {
        let backup = backup::read(path).map_err(|error| error.to_string())?;
        Ok(BackupPreview {
            bookmarks: backup.bookmarks.len(),
            history: backup.history.len(),
            skipped: backup.skipped,
        })
    }

    fn import_backup(&self, path: &Path) -> Result<String, String> {
        match self.0.upgrade() {
            Some(browser) => browser.import_backup(path),
            None => Err(crate::i18n::tr(CLOSED).into()),
        }
    }

    fn start_address(&self) -> Option<String> {
        self.0.upgrade().and_then(|browser| browser.start_address())
    }

    fn set_start_address(&self, address: Option<String>) -> Result<(), String> {
        let browser = self.0.upgrade().ok_or(crate::i18n::tr(CLOSED))?;
        let page = match address {
            Some(address) => bitter_core::new_tab::StartPage::Address(address),
            None => bitter_core::new_tab::StartPage::Builtin,
        };
        browser.set_start_page(page)
    }

    fn show_shortcuts(&self, parent: &adw::PreferencesDialog) {
        if let Some(browser) = self.0.upgrade() {
            browser.show_shortcuts(Some(parent.upcast_ref()));
        }
    }

    fn clear_data(&self, request: ClearRequest, done: Box<dyn FnOnce(Result<(), String>)>) {
        match self.0.upgrade() {
            Some(browser) => browser.clear_data(request, done),
            None => done(Err(crate::i18n::tr(CLOSED).into())),
        }
    }
}

const CLOSED: &str = "The browser window closed";

fn count(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {}", crate::i18n::tr(noun)),
        count => format!("{count} {}", crate::i18n::tr(&format!("{noun}s"))),
    }
}

fn count_entries(entries: usize) -> String {
    match entries {
        1 => format!("1 {}", crate::i18n::tr("history entry")),
        entries => format!("{entries} {}", crate::i18n::tr("history entries")),
    }
}

/// Hosts of visited addresses, without duplicates.
fn visited_hosts(urls: &[String]) -> Vec<String> {
    let mut hosts: Vec<String> = urls
        .iter()
        .filter_map(|url| url::Url::parse(url).ok())
        .filter_map(|url| url.host_str().map(str::to_ascii_lowercase))
        .collect();
    hosts.sort();
    hosts.dedup();
    hosts
}

/// Whether WebKit's cookie domain (`example.com`, or `.example.com`) covers
/// a visited host.
pub(super) fn covers(domain: &str, host: &str) -> bool {
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
}

/// Clears each set of types for its time span, one after the other, also
/// after one failed. `done` gets the first error.
fn clear_in_turn(
    manager: &webkit6::WebsiteDataManager,
    mut steps: Vec<(WebsiteDataTypes, glib::TimeSpan)>,
    error: Option<String>,
    done: Box<dyn FnOnce(Result<(), String>)>,
) {
    if steps.is_empty() {
        done(error.map_or(Ok(()), Err));
        return;
    }
    let (types, span) = steps.remove(0);
    let next = manager.clone();
    // WebKit calls back on this thread; the guard only satisfies `Send`.
    let rest = glib::thread_guard::ThreadGuard::new((next, steps, error, done));
    manager.clear(types, span, gio::Cancellable::NONE, move |result| {
        let (manager, steps, error, done) = rest.into_inner();
        let error = error.or_else(|| result.err().map(|failure| failure.to_string()));
        clear_in_turn(&manager, steps, error, done);
    });
}

fn remove_cookies(
    manager: &webkit6::WebsiteDataManager,
    hosts: Vec<String>,
    error: Option<String>,
    done: Box<dyn FnOnce(Result<(), String>)>,
) {
    if hosts.is_empty() {
        done(error.map_or(Ok(()), Err));
        return;
    }
    let remover = manager.clone();
    manager.fetch(
        WebsiteDataTypes::COOKIES,
        gio::Cancellable::NONE,
        move |result| {
            let sites = match result {
                Ok(sites) => sites,
                Err(failure) => {
                    done(Err(error.unwrap_or_else(|| failure.to_string())));
                    return;
                }
            };
            let matching: Vec<_> = sites
                .iter()
                .filter(|site| {
                    site.name()
                        .is_some_and(|name| hosts.iter().any(|host| covers(&name, host)))
                })
                .collect();
            if matching.is_empty() {
                done(error.map_or(Ok(()), Err));
                return;
            }
            let finish = glib::thread_guard::ThreadGuard::new((done, error));
            remover.remove(
                WebsiteDataTypes::COOKIES,
                &matching,
                gio::Cancellable::NONE,
                move |result| {
                    let (done, error) = finish.into_inner();
                    done(match (error, result) {
                        (Some(error), _) => Err(error),
                        (None, Err(failure)) => Err(failure.to_string()),
                        (None, Ok(())) => Ok(()),
                    });
                },
            );
        },
    );
}

#[cfg(test)]
mod tests {
    use super::{covers, visited_hosts};

    #[test]
    fn cookie_domains_cover_visited_hosts_and_their_parents_only() {
        let hosts = visited_hosts(&[
            "https://Mail.Example.com/inbox".into(),
            "https://mail.example.com/other".into(),
            "http://127.0.0.1:8080/".into(),
            "not a url".into(),
        ]);
        assert_eq!(hosts, ["127.0.0.1", "mail.example.com"]);
        assert!(covers("example.com", "mail.example.com"));
        assert!(covers(".example.com", "mail.example.com"));
        assert!(covers("mail.example.com", "mail.example.com"));
        assert!(covers("127.0.0.1", "127.0.0.1"));
        assert!(!covers("other.com", "mail.example.com"));
        assert!(!covers("ample.com", "mail.example.com"));
        assert!(!covers("", "mail.example.com"));
    }

    #[test]
    fn visited_hosts_normalizes_dedups_and_ignores_invalid_urls() {
        let hosts = visited_hosts(&[
            "https://EXAMPLE.com/page".into(),
            "http://example.com/other".into(),
            "https://sub.example.com/".into(),
            "ftp://files.example.com/".into(),
            "not a url".into(),
            "".into(),
            "about:blank".into(),
        ]);
        assert_eq!(
            hosts,
            ["example.com", "files.example.com", "sub.example.com"]
        );
        assert!(visited_hosts(&[]).is_empty());
    }

    #[test]
    fn covers_handles_case_boundaries_and_empty_values() {
        assert!(covers("Example.COM", "mail.example.com"));
        assert!(covers(".Example.com", "example.com"));
        assert!(!covers("example.com", "notexample.com"));
        assert!(!covers("example.com", "example.com.evil.test"));
        assert!(!covers(".", "example.com"));
        assert!(!covers("", ""));
    }
}
