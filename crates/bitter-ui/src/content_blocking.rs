//! Ad and tracker blocking with WebKit content filters.
//!
//! A small list compiled into the browser works immediately. EasyList and
//! EasyPrivacy are downloaded into the profile, converted, compiled by WebKit
//! and refreshed every few days. Compiled filters are cached by WebKit, so a
//! restart only loads them.
//!
//! Each list has two filters. Its network rules are in a page only on sites
//! where blocking is on, and the browser switches them as a page changes
//! sites. Its element hiding is in every page, with the sites where the
//! user turned blocking off compiled in: WebKit picks a document's hiding
//! when it requests the document, with the filters of the page that starts
//! the navigation, which is too early for the browser to switch them.

use bitter_adblock::{BUILTIN_LIST, CONVERTER_VERSION, REMOTE_LISTS, RemoteList};
use gtk4::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};
use webkit6::{UserContentFilter, UserContentFilterStore, UserContentManager};

/// How old a downloaded list may get before it is refreshed.
const REFRESH_AFTER: Duration = Duration::from_secs(4 * 24 * 60 * 60);
/// How often the browser checks whether lists need refreshing.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Upper bound for a downloaded filter list before conversion. EasyList and
/// EasyPrivacy are a few megabytes; anything much larger is treated as invalid
/// or hostile input rather than read into memory.
const MAX_FILTER_LIST_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    /// Compiling filters; blocking may be incomplete.
    Preparing,
    Updating,
    /// Blocking with the built-in list and the maintained lists that loaded.
    Ready {
        lists: Vec<&'static str>,
        updated: Option<SystemTime>,
    },
    Failed(String),
}

impl Status {
    pub fn describe(&self) -> String {
        match self {
            Self::Off => crate::i18n::tr("Off").into(),
            Self::Preparing => crate::i18n::tr("Preparing filter lists…").into(),
            Self::Updating => crate::i18n::tr("Updating filter lists…").into(),
            Self::Ready { lists, .. } if lists.is_empty() => crate::i18n::tr(
                "Built-in list only. EasyList and EasyPrivacy will download when online.",
            )
            .into(),
            Self::Ready { lists, updated } => {
                let age = updated.and_then(|time| time.elapsed().ok()).map(|elapsed| {
                    match elapsed.as_secs() / 86_400 {
                        0 => crate::i18n::tr("updated today").to_owned(),
                        1 => crate::i18n::tr("updated yesterday").to_owned(),
                        days => crate::i18n::tr("updated {days} days ago")
                            .replace("{days}", &days.to_string()),
                    }
                });
                let names = lists.join(crate::i18n::tr(" and "));
                match age {
                    Some(age) => format!("{names}, {age}"),
                    None => names,
                }
            }
            Self::Failed(error) => crate::i18n::tr("Using saved lists. Update failed: {error}")
                .replace("{error}", error),
        }
    }
}

pub struct ContentBlocker {
    store: UserContentFilterStore,
    lists: PathBuf,
    enabled: Cell<bool>,
    /// The network rules of each list, by the list's filter ID. A page has
    /// them only on sites where blocking is on.
    filters: RefCell<Vec<(String, UserContentFilter)>>,
    /// The element hiding of each list, by the list's filter ID, with the
    /// current site exceptions compiled in. Every page has it.
    hiding: RefCell<Vec<(String, UserContentFilter)>>,
    /// Hosts where the user turned blocking off.
    exceptions: RefCell<Vec<String>>,
    /// The hiding filter each list should have now, by the list's filter
    /// ID: one made for older exceptions or an older list is dropped.
    hiding_wanted: RefCell<BTreeMap<String, String>>,
    /// Every hiding filter this blocker gave pages, so `apply` can take
    /// out one that newer exceptions replaced.
    hiding_ids: RefCell<BTreeSet<String>>,
    /// Hiding filters being made for the current exceptions.
    hiding_pending: Cell<usize>,
    /// Run once every hiding filter has the current exceptions.
    hiding_waiting: RefCell<Vec<Box<dyn FnOnce()>>>,
    status: RefCell<Status>,
    downloads_pending: Cell<usize>,
    /// Lists being converted and compiled: the status is not ready until
    /// every one is installed.
    compiles_pending: Cell<usize>,
    listeners: RefCell<Vec<Box<dyn Fn()>>>,
    generation: Cell<u64>,
    revision: Cell<u64>,
    /// A loopback server that stands in for the lists' sites in tests.
    #[cfg(test)]
    list_origin: RefCell<Option<String>>,
}

impl ContentBlocker {
    pub fn new(compiled: &Path, lists: PathBuf) -> Rc<Self> {
        remove_unfinished(compiled);
        let blocker = Rc::new(Self {
            store: UserContentFilterStore::new(&compiled.to_string_lossy()),
            lists,
            enabled: Cell::new(false),
            filters: RefCell::default(),
            hiding: RefCell::default(),
            exceptions: RefCell::default(),
            hiding_wanted: RefCell::default(),
            hiding_ids: RefCell::default(),
            hiding_pending: Cell::new(0),
            hiding_waiting: RefCell::default(),
            status: RefCell::new(Status::Off),
            downloads_pending: Cell::new(0),
            compiles_pending: Cell::new(0),
            listeners: RefCell::default(),
            generation: Cell::new(0),
            revision: Cell::new(0),
            #[cfg(test)]
            list_origin: RefCell::default(),
        });
        let weak = Rc::downgrade(&blocker);
        glib::timeout_add_local(CHECK_EVERY, move || {
            let Some(blocker) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if blocker.enabled.get() {
                blocker.refresh_stale();
            }
            glib::ControlFlow::Continue
        });
        blocker
    }

    /// Called whenever the set of filters changes.
    pub fn connect_changed(&self, f: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Box::new(f));
    }

    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.get()
    }

    pub fn set_enabled(self: &Rc<Self>, enabled: bool) {
        if self.enabled.replace(enabled) == enabled {
            return;
        }
        self.generation.set(self.generation.get() + 1);
        if enabled {
            self.set_status(Status::Preparing);
            self.load_all();
        } else {
            self.filters.borrow_mut().clear();
            self.hiding.borrow_mut().clear();
            self.hiding_pending.set(0);
            self.set_status(Status::Off);
            self.notify();
            self.run_hiding_waiting();
        }
    }

    /// Sets the hosts where the user turned blocking off. Element hiding
    /// is compiled again with them, because WebKit chooses a document's
    /// hiding when it requests the document: before the browser can switch
    /// a page's filters for the site a link or a script leads to.
    pub fn set_exceptions(self: &Rc<Self>, hosts: &[String]) {
        let mut hosts = hosts.to_vec();
        hosts.sort();
        hosts.dedup();
        if *self.exceptions.borrow() == hosts {
            return;
        }
        self.exceptions.replace(hosts);
        if self.enabled.get() {
            for (id, source) in self.sources() {
                self.load_hiding(id, source, self.generation.get());
            }
        }
    }

    /// Runs `f` once every page's element hiding has the current site
    /// exceptions, such as before reloading a page whose exception changed.
    pub fn when_hiding_ready(&self, f: impl FnOnce() + 'static) {
        if self.hiding_pending.get() == 0 {
            f();
        } else {
            self.hiding_waiting.borrow_mut().push(Box::new(f));
        }
    }

    /// Puts the current filters into a page's content manager. `blocked`
    /// is false for sites where the user turned blocking off: the page
    /// loads without the network rules. Element hiding stays, as it holds
    /// the exceptions itself.
    pub fn apply(&self, manager: &UserContentManager, blocked: bool) {
        // This blocker's filters only: the filters of HTTPS-only mode and of
        // automation stay in place, with no moment without them.
        manager.remove_filter_by_id(&Self::builtin_id());
        for list in &REMOTE_LISTS {
            manager.remove_filter_by_id(&Self::compiled_id(list.id));
        }
        for id in self.hiding_ids.borrow().iter() {
            manager.remove_filter_by_id(id);
        }
        if self.enabled.get() {
            for (_, filter) in self.hiding.borrow().iter() {
                manager.add_filter(filter);
            }
            if blocked {
                for (_, filter) in self.filters.borrow().iter() {
                    manager.add_filter(filter);
                }
            }
        }
    }

    /// Downloads the maintained lists again now.
    pub fn update_now(self: &Rc<Self>) {
        if self.enabled.get() {
            for list in &REMOTE_LISTS {
                self.download(list);
            }
        }
    }

    /// Changes whenever the filters do, so pages know to update theirs.
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    fn notify(&self) {
        self.revision.set(self.revision.get() + 1);
        for listener in self.listeners.borrow().iter() {
            listener();
        }
    }

    fn set_status(&self, status: Status) {
        *self.status.borrow_mut() = status;
    }

    fn compiled_id(list: &str) -> String {
        format!("{list}-v{CONVERTER_VERSION}")
    }

    /// Names the built-in list by its contents, so an update recompiles it.
    fn builtin_id() -> String {
        format!("builtin-{:016x}-v{CONVERTER_VERSION}", fnv(BUILTIN_LIST))
    }

    /// Names a list's hiding filter by the list's text and the exceptions
    /// compiled into it, as the one this list should have now. The store
    /// is shared by every profile.
    fn want_hiding(&self, id: &str, list: &str) -> String {
        let exceptions = self.exceptions.borrow().join("\n");
        let hiding_id = format!(
            "{id}-hiding-{:016x}",
            fnv(&format!("{list}\n\n{exceptions}"))
        );
        self.hiding_wanted
            .borrow_mut()
            .insert(id.to_owned(), hiding_id.clone());
        hiding_id
    }

    fn source_path(&self, list: &RemoteList) -> PathBuf {
        self.lists.join(format!("{}.txt", list.id))
    }

    /// Each list's filter ID and saved text, `None` for the built-in list.
    fn sources(&self) -> Vec<(String, Option<PathBuf>)> {
        std::iter::once((Self::builtin_id(), None))
            .chain(
                REMOTE_LISTS
                    .iter()
                    .map(|list| (Self::compiled_id(list.id), Some(self.source_path(list)))),
            )
            .collect()
    }

    fn load_all(self: &Rc<Self>) {
        tracing::debug!("Filter lists in {}", self.lists.display());
        let generation = self.generation.get();
        for (id, source) in self.sources() {
            self.load_or_compile(id.clone(), source.clone(), generation);
            self.load_hiding(id, source, generation);
        }
        self.remove_stale_filters();
        self.refresh_stale();
    }

    /// Loads a compiled filter, compiling its source when WebKit has none.
    fn load_or_compile(self: &Rc<Self>, id: String, source: Option<PathBuf>, generation: u64) {
        let weak = Rc::downgrade(self);
        let store_id = id.clone();
        self.store
            .load(&store_id, gio::Cancellable::NONE, move |result| {
                let Some(blocker) = weak.upgrade() else {
                    return;
                };
                if blocker.generation.get() != generation {
                    return;
                }
                match result {
                    Ok(filter) => blocker.install(id, filter),
                    Err(error) => match source {
                        None => {
                            tracing::debug!("No compiled filter {id}: {error}");
                            blocker.compile(id, BUILTIN_LIST.to_owned(), generation)
                        }
                        Some(path) => match std::fs::read_to_string(&path) {
                            Ok(text) => {
                                tracing::debug!("No compiled filter {id}: {error}");
                                blocker.compile(id, text, generation)
                            }
                            // Not downloaded yet; the refresh fetches it.
                            Err(_) => blocker.refresh_status(),
                        },
                    },
                }
            });
    }

    fn compile(self: &Rc<Self>, id: String, list: String, generation: u64) {
        self.compiles_pending.set(self.compiles_pending.get() + 1);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let Ok(conversion) = gio::spawn_blocking(move || {
                let conversion = bitter_adblock::convert(&list);
                tracing::info!(
                    "Converted filter list: {} rules, {} hiding rules, {} filters skipped",
                    conversion.rules,
                    conversion.hiding.rules,
                    conversion.skipped
                );
                (conversion.json, conversion.hiding, list)
            })
            .await
            else {
                if let Some(blocker) = weak.upgrade() {
                    blocker.compiled();
                }
                return;
            };
            let Some(blocker) = weak.upgrade() else {
                return;
            };
            let (json, hiding, list) = conversion;
            blocker.save(id.clone(), json, generation);
            // The list changed, so its hiding did as well.
            blocker.make_hiding(id, list, Some(hiding), generation);
        });
    }

    /// Compiles a list's network rules and installs them.
    fn save(self: &Rc<Self>, id: String, json: String, generation: u64) {
        // WebKit refuses a filter without rules: a list that only hides
        // elements has none.
        if json == "[]" {
            self.compiled();
            self.store.remove(&id, gio::Cancellable::NONE, |_| {});
            self.filters.borrow_mut().retain(|(known, _)| *known != id);
            self.refresh_status();
            self.notify();
            return;
        }
        let weak = Rc::downgrade(self);
        let bytes = glib::Bytes::from_owned(json.into_bytes());
        let store_id = id.clone();
        self.store
            .save(&store_id, &bytes, gio::Cancellable::NONE, move |result| {
                let Some(blocker) = weak.upgrade() else {
                    return;
                };
                blocker.compiled();
                if blocker.generation.get() != generation {
                    return;
                }
                match result {
                    Ok(filter) => blocker.install(id, filter),
                    Err(error) => {
                        tracing::warn!("Could not compile {id}: {error}");
                        blocker.set_status(Status::Failed(error.to_string()));
                    }
                }
            });
    }

    /// Loads a list's hiding filter for the current exceptions, compiling
    /// it when WebKit has none.
    fn load_hiding(self: &Rc<Self>, id: String, source: Option<PathBuf>, generation: u64) {
        let text = match &source {
            None => BUILTIN_LIST.to_owned(),
            Some(path) => match std::fs::read_to_string(path) {
                Ok(text) => text,
                // Not downloaded yet, or removed: no hiding until a
                // download is compiled, rather than hiding that misses
                // the exceptions.
                Err(_) => {
                    self.hiding_wanted.borrow_mut().remove(&id);
                    let had = {
                        let mut hiding = self.hiding.borrow_mut();
                        let before = hiding.len();
                        hiding.retain(|(known, _)| *known != id);
                        hiding.len() != before
                    };
                    if had {
                        self.notify();
                    }
                    return;
                }
            },
        };
        let hiding_id = self.want_hiding(&id, &text);
        self.hiding_started();
        let weak = Rc::downgrade(self);
        let store_id = hiding_id.clone();
        self.store
            .load(&store_id, gio::Cancellable::NONE, move |result| {
                let Some(blocker) = weak.upgrade() else {
                    return;
                };
                match result {
                    Ok(filter) if blocker.generation.get() == generation => {
                        blocker.install_hiding(id, hiding_id, Some(filter));
                    }
                    Ok(_) => {}
                    Err(_) if blocker.generation.get() == generation => {
                        blocker.make_hiding(id, text, None, generation);
                    }
                    Err(_) => {}
                }
                blocker.hiding_ended();
            });
    }

    /// Compiles a list's hiding, converted from `list` unless given, with
    /// the current exceptions.
    fn make_hiding(
        self: &Rc<Self>,
        id: String,
        list: String,
        hiding: Option<bitter_adblock::Hiding>,
        generation: u64,
    ) {
        let hiding_id = self.want_hiding(&id, &list);
        let exceptions = self.exceptions.borrow().clone();
        self.hiding_started();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let json = gio::spawn_blocking(move || {
                let hiding = hiding.unwrap_or_else(|| bitter_adblock::element_hiding(&list));
                (hiding.rules > 0)
                    .then(|| bitter_adblock::with_site_exceptions(&hiding, &exceptions))
            })
            .await;
            let Some(blocker) = weak.upgrade() else {
                return;
            };
            match json {
                Ok(Some(json)) if blocker.generation.get() == generation => {
                    blocker.save_hiding(id, hiding_id, json, generation);
                }
                // A list that hides nothing needs no filter: WebKit refuses
                // one without rules.
                Ok(None) if blocker.generation.get() == generation => {
                    blocker.install_hiding(id, hiding_id, None);
                }
                _ => {}
            }
            blocker.hiding_ended();
        });
    }

    fn save_hiding(self: &Rc<Self>, id: String, hiding_id: String, json: String, generation: u64) {
        self.hiding_started();
        let weak = Rc::downgrade(self);
        let bytes = glib::Bytes::from_owned(json.into_bytes());
        let store_id = hiding_id.clone();
        self.store
            .save(&store_id, &bytes, gio::Cancellable::NONE, move |result| {
                let Some(blocker) = weak.upgrade() else {
                    return;
                };
                match result {
                    Ok(filter) if blocker.generation.get() == generation => {
                        blocker.install_hiding(id, hiding_id, Some(filter));
                    }
                    Ok(_) => {}
                    // The network rules still block; only hiding is missing.
                    Err(error) => tracing::warn!("Could not compile {hiding_id}: {error}"),
                }
                blocker.hiding_ended();
            });
    }

    fn hiding_started(&self) {
        self.hiding_pending.set(self.hiding_pending.get() + 1);
        self.compiles_pending.set(self.compiles_pending.get() + 1);
    }

    fn hiding_ended(&self) {
        self.hiding_pending
            .set(self.hiding_pending.get().saturating_sub(1));
        self.compiled();
        self.refresh_status();
        if self.hiding_pending.get() == 0 {
            self.run_hiding_waiting();
        }
    }

    fn run_hiding_waiting(&self) {
        let waiting = self.hiding_waiting.take();
        for f in waiting {
            f();
        }
    }

    /// Compiles `list` in place of the first maintained list, as if it had
    /// been downloaded: tests block loopback addresses with it.
    #[cfg(test)]
    pub fn install_test_list(self: &Rc<Self>, list: &str) {
        std::fs::create_dir_all(&self.lists).unwrap();
        std::fs::write(self.source_path(&REMOTE_LISTS[0]), list).unwrap();
        let id = Self::compiled_id(REMOTE_LISTS[0].id);
        self.compile(id, list.to_owned(), self.generation.get());
    }

    /// One compilation that `compile` began has ended.
    fn compiled(&self) {
        self.compiles_pending
            .set(self.compiles_pending.get().saturating_sub(1));
    }

    fn install(&self, id: String, filter: UserContentFilter) {
        {
            let mut filters = self.filters.borrow_mut();
            filters.retain(|(known, _)| *known != id);
            filters.push((id, filter));
        }
        self.refresh_status();
        self.notify();
    }

    /// Puts a list's hiding filter in place, if it still has the current
    /// exceptions and the list's current text, and removes the one it
    /// replaces from the store.
    fn install_hiding(&self, id: String, hiding_id: String, filter: Option<UserContentFilter>) {
        if self.hiding_wanted.borrow().get(&id) != Some(&hiding_id) {
            return;
        }
        let replaced = {
            let mut hiding = self.hiding.borrow_mut();
            if let Some((_, current)) = hiding.iter().find(|(known, _)| *known == id)
                && current.identifier().as_deref() == Some(hiding_id.as_str())
            {
                return;
            }
            let replaced = hiding
                .iter()
                .find(|(known, _)| *known == id)
                .and_then(|(_, filter)| filter.identifier())
                .map(|replaced| replaced.to_string());
            hiding.retain(|(known, _)| *known != id);
            if let Some(filter) = filter {
                hiding.push((id.clone(), filter));
                self.hiding_ids.borrow_mut().insert(hiding_id.clone());
            }
            replaced
        };
        if let Some(replaced) = replaced
            && replaced != hiding_id
        {
            self.store.remove(&replaced, gio::Cancellable::NONE, |_| {});
        }
        self.notify();
    }

    fn refresh_status(&self) {
        if !self.enabled.get()
            || self.downloads_pending.get() > 0
            || self.compiles_pending.get() > 0
        {
            return;
        }
        if matches!(*self.status.borrow(), Status::Failed(_)) {
            return;
        }
        let filters = self.filters.borrow();
        let hiding = self.hiding.borrow();
        let lists = REMOTE_LISTS
            .iter()
            .filter(|list| {
                let id = Self::compiled_id(list.id);
                filters
                    .iter()
                    .chain(hiding.iter())
                    .any(|(known, _)| *known == id)
            })
            .map(|list| list.name)
            .collect();
        let updated = REMOTE_LISTS
            .iter()
            .filter_map(|list| modified(&self.source_path(list)))
            .min();
        self.set_status(Status::Ready { lists, updated });
    }

    /// Downloads lists that are missing or older than [`REFRESH_AFTER`].
    fn refresh_stale(self: &Rc<Self>) {
        for list in &REMOTE_LISTS {
            let fresh = modified(&self.source_path(list))
                .and_then(|time| time.elapsed().ok())
                .is_some_and(|age| age < REFRESH_AFTER);
            if !fresh {
                tracing::debug!("Filter list {} is missing or stale", list.id);
                self.download(list);
            }
        }
    }

    /// Where `list` is downloaded from; none while lists stay offline.
    fn list_url(&self, list: &RemoteList) -> Option<String> {
        #[cfg(test)]
        if let Some(origin) = self.list_origin.borrow().as_deref() {
            return Some(format!("{origin}/{}.txt", list.id));
        }
        // Tests and offline builds block with the built-in list only.
        if std::env::var_os("BITTER_OFFLINE_FILTER_LISTS").is_some() {
            return None;
        }
        Some(list.url.to_owned())
    }

    fn download(self: &Rc<Self>, list: &'static RemoteList) {
        let Some(url) = self.list_url(list) else {
            self.refresh_status();
            return;
        };
        if let Err(error) = std::fs::create_dir_all(&self.lists) {
            self.set_status(Status::Failed(error.to_string()));
            return;
        }
        // An ephemeral session keeps list updates out of the user's
        // downloads, cookies and cache.
        let session = webkit6::NetworkSession::new_ephemeral();
        let Some(download) = session.download_uri(&url) else {
            return;
        };
        self.downloads_pending.set(self.downloads_pending.get() + 1);
        self.set_status(Status::Updating);
        let partial = self.lists.join(format!("{}.txt.part", list.id));
        download.set_allow_overwrite(true);
        let destination = partial.clone();
        download.connect_decide_destination(move |download, _| {
            download.set_destination(&destination.to_string_lossy());
            true
        });
        let failure: Rc<RefCell<Option<String>>> = Rc::default();
        let failed = failure.clone();
        download.connect_failed(move |_, error| {
            failed.replace(Some(error.to_string()));
        });
        let weak = Rc::downgrade(self);
        let generation = self.generation.get();
        download.connect_finished(move |_| {
            // Keep the session alive until the transfer ends.
            let _session = &session;
            let Some(blocker) = weak.upgrade() else {
                return;
            };
            blocker
                .downloads_pending
                .set(blocker.downloads_pending.get().saturating_sub(1));
            let outcome = match failure.take() {
                Some(error) => Err(error),
                None => blocker.accept_download(list, &partial),
            };
            let _ = std::fs::remove_file(&partial);
            match outcome {
                Ok(text) if blocker.generation.get() == generation => {
                    blocker.compile(Self::compiled_id(list.id), text, generation);
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!("Could not update {}: {error}", list.name);
                    blocker.set_status(Status::Failed(error));
                    if blocker.downloads_pending.get() == 0 {
                        blocker.notify();
                    }
                }
            }
        });
    }

    /// Replaces the saved list with a download that looks like a filter list.
    fn accept_download(&self, list: &RemoteList, partial: &Path) -> Result<String, String> {
        let size = std::fs::metadata(partial)
            .map_err(|error| error.to_string())?
            .len();
        if size > MAX_FILTER_LIST_BYTES {
            return Err(crate::i18n::tr(
                "{address} exceeded the limit of {bytes} bytes for a filter list",
            )
            .replace("{address}", list.url)
            .replace("{bytes}", &MAX_FILTER_LIST_BYTES.to_string()));
        }
        let text = std::fs::read_to_string(partial).map_err(|error| error.to_string())?;
        if !bitter_adblock::looks_like_filter_list(&text) {
            return Err(crate::i18n::tr("{address} did not return a filter list")
                .replace("{address}", list.url));
        }
        std::fs::rename(partial, self.source_path(list)).map_err(|error| error.to_string())?;
        if matches!(*self.status.borrow(), Status::Failed(_)) {
            self.set_status(Status::Updating);
        }
        Ok(text)
    }

    /// Drops filters compiled from older lists or by an older converter.
    fn remove_stale_filters(&self) {
        let mut stale: Vec<String> = (1..CONVERTER_VERSION)
            .flat_map(|version| {
                REMOTE_LISTS
                    .iter()
                    .map(move |list| format!("{}-v{version}", list.id))
            })
            .collect();
        let marker = self.lists.join("builtin-filter");
        let current = Self::builtin_id();
        if let Ok(previous) = std::fs::read_to_string(&marker)
            && previous.trim() != current
        {
            stale.push(previous.trim().to_owned());
        }
        if std::fs::create_dir_all(&self.lists).is_ok()
            && let Err(error) = std::fs::write(&marker, &current)
        {
            tracing::warn!("Could not record the built-in filter version: {error}");
        }
        // With the hiding filters made from those lists.
        let hiding: Vec<String> = self
            .store
            .path()
            .and_then(|path| std::fs::read_dir(path.as_str()).ok())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let id = name.strip_prefix("ContentRuleList-")?;
                stale
                    .iter()
                    .any(|list| id.starts_with(&format!("{list}-hiding-")))
                    .then(|| id.to_owned())
            })
            .collect();
        for id in stale.into_iter().chain(hiding) {
            self.store.remove(&id, gio::Cancellable::NONE, |_| {});
        }
    }
}

/// FNV-1a: stable across builds, unlike the standard library hasher.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Removes what the engine left of compilations that never finished,
/// such as in a browser that was killed: a file of a random name for each.
/// Every profile shares the store, so only files of an hour ago go: one
/// that another browser writes now is kept.
fn remove_unfinished(compiled: &Path) {
    for entry in std::fs::read_dir(compiled).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(suffix) = name
            .to_str()
            .and_then(|name| name.strip_prefix("ContentRuleList-"))
        else {
            continue;
        };
        // The names this browser gives filters have a hyphen.
        let unfinished = suffix.len() == 6 && suffix.chars().all(|c| c.is_ascii_alphanumeric());
        let old = modified(&entry.path())
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(60 * 60));
        if unfinished && old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // `ContentBlocker::new` creates a WebKit filter store and adds a timer
    // to the global GLib main context. Those tests run on the GTK test
    // thread, which is also WebKit's main thread in the other modules.
    use crate::test_support::gtk_lock as webkit_lock;

    #[test]
    fn status_describes_lists_and_their_age() {
        assert_eq!(Status::Off.describe(), "Off");
        let day = Duration::from_secs(86_400);
        let ready = |lists, age: Option<Duration>| Status::Ready {
            lists,
            updated: age.map(|age| SystemTime::now() - age),
        };
        assert_eq!(ready(vec!["EasyList"], None).describe(), "EasyList");
        assert_eq!(
            ready(vec!["EasyList", "EasyPrivacy"], Some(day * 3)).describe(),
            "EasyList and EasyPrivacy, updated 3 days ago"
        );
        assert_eq!(
            ready(vec!["EasyList"], Some(day * 2)).describe(),
            "EasyList, updated 2 days ago"
        );
        assert_eq!(
            ready(vec!["EasyList"], Some(Duration::from_secs(60))).describe(),
            "EasyList, updated today"
        );
        assert!(
            ready(vec![], None)
                .describe()
                .starts_with("Built-in list only")
        );
        assert!(
            Status::Failed("offline".into())
                .describe()
                .ends_with("offline")
        );
    }

    #[test]
    fn unfinished_compilations_of_an_hour_ago_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let hour_ago = SystemTime::now() - Duration::from_secs(2 * 60 * 60);
        let file = |name: &str, old: bool| {
            let path = dir.path().join(name);
            std::fs::write(&path, b"x").unwrap();
            if old {
                std::fs::File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(hour_ago)
                    .unwrap();
            }
            path
        };
        let left = file("ContentRuleList-AbC123", true);
        let writing = file("ContentRuleList-XyZ789", false);
        let compiled = file("ContentRuleList-easylist-v1", true);
        let other = file("notes", true);
        remove_unfinished(dir.path());
        assert!(!left.exists());
        assert!(writing.exists(), "a file another browser writes now stays");
        assert!(compiled.exists() && other.exists());
        // A store that does not exist yet is no error.
        remove_unfinished(&dir.path().join("missing"));
    }

    #[test]
    fn filter_ids_are_namespaced_and_deterministic() {
        assert_eq!(ContentBlocker::compiled_id("easylist"), "easylist-v2");
        assert_eq!(ContentBlocker::compiled_id("easyprivacy"), "easyprivacy-v2");
        let builtin = ContentBlocker::builtin_id();
        assert!(builtin.starts_with("builtin-"));
        assert!(builtin.ends_with("-v2"));
        assert_eq!(builtin.len(), "builtin-".len() + 16 + 3);
        assert!(builtin[8..24].chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    #[gtk4::test]
    fn accept_download_renames_validated_lists() {
        let _webkit = webkit_lock();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("filter-lists")).unwrap();
        let blocker = ContentBlocker::new(
            &dir.path().join("compiled"),
            dir.path().join("filter-lists"),
        );
        let list = &REMOTE_LISTS[0];
        let partial = dir.path().join("easylist.txt.part");
        let mut text = String::from("[Adblock Plus 2.0]\n! comment\n");
        for index in 0..12 {
            text.push_str(&format!("||rule{index}.test^\n"));
        }
        std::fs::write(&partial, &text).unwrap();
        let text = blocker.accept_download(list, &partial).unwrap();
        assert!(text.starts_with("[Adblock Plus 2.0]"));
        assert!(blocker.source_path(list).is_file());
        // Anything that is not a filter list is rejected.
        std::fs::write(&partial, "not a filter list").unwrap();
        assert!(blocker.accept_download(list, &partial).is_err());
        std::fs::write(&partial, "[Adblock Plus 2.0]\n||too-few.test^\n").unwrap();
        assert!(blocker.accept_download(list, &partial).is_err());
        // A missing file is an error, too.
        assert!(
            blocker
                .accept_download(list, &dir.path().join("missing.part"))
                .is_err()
        );
    }

    #[gtk4::test]
    fn accept_download_rejects_oversized_lists() {
        let _webkit = webkit_lock();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("filter-lists")).unwrap();
        let blocker = ContentBlocker::new(
            &dir.path().join("compiled"),
            dir.path().join("filter-lists"),
        );
        let list = &REMOTE_LISTS[0];
        let partial = dir.path().join("easylist.txt.part");
        let file = std::fs::File::create(&partial).unwrap();
        file.set_len(MAX_FILTER_LIST_BYTES + 1).unwrap();
        let error = blocker.accept_download(list, &partial).unwrap_err();
        assert!(error.contains("exceeded the limit of"));
        assert!(!blocker.source_path(list).exists());
    }

    /// A filter list with a rule for `blocked` and enough others to pass
    /// the format check.
    fn filter_list(blocked: &str) -> String {
        let mut text = format!("[Adblock Plus 2.0]\n! Title: Test list\n{blocked}\n");
        for index in 0..12 {
            text.push_str(&format!("||rule{index}.example.test^\n"));
        }
        text
    }

    /// Two updated lists are compiled at once, and the second takes longer
    /// than the first. Until it is installed the blocker still has its
    /// old rules, so the status must not say ready (6ffc6b2). The second
    /// compilation is held back by doing by hand what `compile` does:
    /// count it as begun, and save its rules only once the first list is
    /// installed. Nothing depends on how long either takes.
    #[gtk4::test]
    fn the_status_is_not_ready_while_a_list_is_still_being_compiled() {
        use crate::test_support::wait_until;
        let _webkit = webkit_lock();
        const WAIT: Duration = Duration::from_secs(30);
        let dir = tempfile::tempdir().unwrap();
        let blocker = ContentBlocker::new(&dir.path().join("compiled"), dir.path().join("lists"));
        // Turned on without loading or downloading anything: the test
        // starts the compilations itself.
        blocker.enabled.set(true);
        blocker.set_status(Status::Updating);
        let generation = blocker.generation.get();
        let (first, second) = (
            ContentBlocker::compiled_id(REMOTE_LISTS[0].id),
            ContentBlocker::compiled_id(REMOTE_LISTS[1].id),
        );
        let installed = |id: &str| {
            blocker
                .filters
                .borrow()
                .iter()
                .any(|(known, _)| known == id)
        };

        // The second list's compilation has begun; its rules are held back.
        blocker
            .compiles_pending
            .set(blocker.compiles_pending.get() + 1);
        // The first list is converted, compiled and installed.
        blocker.compile(
            first.clone(),
            filter_list("||first-list.example.test^"),
            generation,
        );
        assert!(wait_until(WAIT, || installed(&first)));
        crate::test_support::settle();
        assert!(!installed(&second));
        assert_eq!(
            blocker.status(),
            Status::Updating,
            "ready with one list still compiling"
        );

        // The second list's rules arrive, as `compile` saves them once it
        // has converted the list: now the blocker is ready, with both.
        let rules = bitter_adblock::convert(&filter_list("||second-list.example.test^")).json;
        blocker.save(second.clone(), rules, generation);
        assert!(
            wait_until(WAIT, || matches!(
                blocker.status(),
                Status::Ready { lists, .. } if lists == ["EasyList", "EasyPrivacy"]
            )),
            "{:?}",
            blocker.status()
        );
        assert!(installed(&first) && installed(&second));
        assert_eq!(blocker.compiles_pending.get(), 0);
    }

    /// Element hiding is compiled with the site exceptions, again when
    /// they change. The hiding filter a change replaces leaves the store,
    /// as do those of lists an older version made.
    #[gtk4::test]
    fn element_hiding_is_compiled_with_the_site_exceptions() {
        use crate::test_support::wait_until;
        let _webkit = webkit_lock();
        const WAIT: Duration = Duration::from_secs(30);
        let dir = tempfile::tempdir().unwrap();
        let compiled = dir.path().join("compiled");
        let blocker = ContentBlocker::new(&compiled, dir.path().join("lists"));
        // Turned on without loading or downloading anything.
        blocker.enabled.set(true);
        let list = ContentBlocker::compiled_id(REMOTE_LISTS[0].id);
        let current = || {
            blocker
                .hiding
                .borrow()
                .iter()
                .find(|(id, _)| *id == list)
                .and_then(|(_, filter)| filter.identifier())
                .map(|id| id.to_string())
        };
        let stored = |id: &str| compiled.join(format!("ContentRuleList-{id}")).exists();
        let ready = || {
            let ready = Rc::new(Cell::new(false));
            let done = ready.clone();
            blocker.when_hiding_ready(move || done.set(true));
            ready
        };

        blocker.install_test_list(&filter_list("##.ad"));
        assert!(wait_until(WAIT, || current().is_some()));
        let first = current().unwrap();
        assert!(first.starts_with(&format!("{list}-hiding-")), "{first}");
        assert!(stored(&first));

        // New exceptions: a new filter, and the one before leaves the store.
        blocker.set_exceptions(&["news.example.test".into(), "news.example.test".into()]);
        let compiled_again = ready();
        assert!(!compiled_again.get());
        assert!(wait_until(WAIT, || compiled_again.get()));
        let second = current().unwrap();
        assert_ne!(second, first);
        assert!(stored(&second));
        assert!(wait_until(WAIT, || !stored(&first)));
        assert!(blocker.hiding_ids.borrow().contains(&first));

        // The same exceptions change nothing.
        blocker.set_exceptions(&["news.example.test".into()]);
        assert!(ready().get());
        assert_eq!(current().as_deref(), Some(second.as_str()));

        // Back to none: the first filter's name again.
        blocker.set_exceptions(&[]);
        let compiled_again = ready();
        assert!(wait_until(WAIT, || compiled_again.get()));
        assert_eq!(current().as_deref(), Some(first.as_str()));

        // Without the list's text, no hiding rather than stale exceptions.
        std::fs::remove_file(blocker.source_path(&REMOTE_LISTS[0])).unwrap();
        blocker.set_exceptions(&["other.example.test".into()]);
        assert_eq!(current(), None);
        let compiled_again = ready();
        assert!(wait_until(WAIT, || compiled_again.get()));

        // Hiding made from a list an older version compiled is removed.
        let old = "builtin-0000000000000000-v2";
        std::fs::write(blocker.lists.join("builtin-filter"), old).unwrap();
        let old_hiding = format!("{old}-hiding-0123456789abcdef");
        std::fs::copy(
            compiled.join(format!("ContentRuleList-{first}")),
            compiled.join(format!("ContentRuleList-{old_hiding}")),
        )
        .unwrap();
        blocker.remove_stale_filters();
        assert!(wait_until(WAIT, || !stored(&old_hiding)));

        // Turned off, nothing waits.
        blocker.set_exceptions(&["news.example.test".into()]);
        blocker.set_enabled(false);
        assert!(ready().get());
        assert!(blocker.hiding.borrow().is_empty());
    }

    #[gtk4::test]
    fn maintained_lists_are_downloaded_checked_kept_and_refreshed() {
        use crate::test_support::{Server, page, response, settle, wait_until};
        use std::sync::{Arc, Mutex};
        let _webkit = webkit_lock();
        const WAIT: Duration = Duration::from_secs(30);
        let dir = tempfile::tempdir().unwrap();
        // What the lists' stand-in site answers, and the page that loads a
        // script the downloaded list blocks.
        let answer = Arc::new(Mutex::new(response(
            "text/plain",
            &[],
            &filter_list("/blocked-by-list.js"),
        )));
        let served = answer.clone();
        let lists = Server::start(move |_| served.lock().unwrap().clone());
        let site = Server::start(|head| {
            if head.starts_with("GET / ") {
                page(
                    "Site",
                    &[],
                    r#"<script src="/blocked-by-list.js"></script>"#,
                )
            } else {
                response("text/javascript", &[], "document.title = 'Loaded';")
            }
        });
        let blocker = ContentBlocker::new(&dir.path().join("compiled"), dir.path().join("lists"));
        blocker.list_origin.replace(Some(lists.base.clone()));
        let ready = |blocker: &ContentBlocker| matches!(blocker.status(), Status::Ready { lists, .. } if lists == ["EasyList", "EasyPrivacy"]);
        let failed = |blocker: &ContentBlocker, text: &str| matches!(blocker.status(), Status::Failed(error) if error.contains(text));
        let blocks = |blocker: &ContentBlocker| -> bool {
            let session = webkit6::NetworkSession::new_ephemeral();
            let manager = UserContentManager::new();
            blocker.apply(&manager, true);
            let web = webkit6::WebView::builder()
                .network_session(&session)
                .user_content_manager(&manager)
                .build();
            let asked = site.requests_for("/").len();
            let before = site.requests_for("/blocked-by-list.js").len();
            use webkit6::prelude::*;
            web.load_uri(&format!("{}/", site.base));
            assert!(wait_until(WAIT, || site.requests_for("/").len() > asked
                && !web.is_loading()));
            settle();
            let blocked = site.requests_for("/blocked-by-list.js").len() == before;
            web.terminate_web_process();
            blocked
        };

        // Both lists are downloaded, saved and compiled.
        blocker.set_enabled(true);
        assert!(
            wait_until(WAIT, || ready(&blocker)),
            "{:?}",
            blocker.status()
        );
        assert_eq!(lists.requests_for("/easylist.txt").len(), 1);
        assert_eq!(lists.requests_for("/easyprivacy.txt").len(), 1);
        let saved = std::fs::read_to_string(blocker.source_path(&REMOTE_LISTS[0])).unwrap();
        assert!(saved.contains("/blocked-by-list.js"));
        assert!(blocks(&blocker), "the downloaded rule did not block");

        // Fresh lists are not downloaded again.
        blocker.refresh_stale();
        settle();
        assert_eq!(lists.requests().len(), 2);

        // An answer that is not a filter list, one over the size limit and
        // an unreachable site fail the update; the saved lists stay and
        // keep blocking.
        let attempts: [(Vec<u8>, &str); 2] = [
            (
                page("Sign in", &[], "<p>portal</p>"),
                "did not return a filter list",
            ),
            (
                response(
                    "text/plain",
                    &[],
                    &filter_list(&"!".repeat(MAX_FILTER_LIST_BYTES as usize)),
                ),
                "bytes for a filter list",
            ),
        ];
        for (body, error) in attempts {
            *answer.lock().unwrap() = body;
            let asked = lists.requests().len();
            blocker.update_now();
            assert!(
                wait_until(WAIT, || failed(&blocker, error)),
                "{:?}",
                blocker.status()
            );
            assert!(lists.requests().len() > asked);
            assert_eq!(
                std::fs::read_to_string(blocker.source_path(&REMOTE_LISTS[0])).unwrap(),
                saved
            );
            assert!(blocks(&blocker), "a failed update dropped the saved rule");
        }
        let offline = format!("http://127.0.0.1:{}", {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        });
        blocker.list_origin.replace(Some(offline));
        blocker.update_now();
        assert!(
            wait_until(WAIT, || matches!(blocker.status(), Status::Failed(_))),
            "{:?}",
            blocker.status()
        );
        assert!(blocks(&blocker));

        // A list older than the refresh age is downloaded again, and a
        // good answer ends the failure with the new rules.
        *answer.lock().unwrap() = response("text/plain", &[], &filter_list("/newer-rule.js"));
        blocker.list_origin.replace(Some(lists.base.clone()));
        let old = SystemTime::now() - REFRESH_AFTER - Duration::from_secs(60);
        for list in &REMOTE_LISTS {
            std::fs::File::options()
                .write(true)
                .open(blocker.source_path(list))
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        let asked = lists.requests().len();
        blocker.refresh_stale();
        assert!(
            wait_until(WAIT, || ready(&blocker)),
            "{:?}",
            blocker.status()
        );
        assert_eq!(lists.requests().len(), asked + 2);
        let saved = std::fs::read_to_string(blocker.source_path(&REMOTE_LISTS[0])).unwrap();
        assert!(saved.contains("/newer-rule.js"));
        assert!(!blocks(&blocker), "the replaced rule still blocked");
    }
}
