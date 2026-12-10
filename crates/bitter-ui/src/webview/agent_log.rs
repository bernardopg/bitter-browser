//! What a page did while a program controlled its tab: console messages
//! and network requests, for the automation calls that list them.

use gtk4::glib;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// How many entries of each kind a tab keeps. Older ones are dropped.
pub const CAPACITY: usize = 500;
/// The longest text of one entry, in characters.
pub const TEXT_LIMIT: usize = 2000;

/// The newest `CAPACITY` entries, and how many were dropped before them.
pub struct Buffer<T> {
    entries: RefCell<VecDeque<T>>,
    dropped: Cell<u64>,
}

impl<T> Default for Buffer<T> {
    fn default() -> Self {
        Self {
            entries: RefCell::default(),
            dropped: Cell::new(0),
        }
    }
}

impl<T: Clone> Buffer<T> {
    pub fn push(&self, entry: T) {
        let mut entries = self.entries.borrow_mut();
        if entries.len() >= CAPACITY {
            entries.pop_front();
            self.dropped.set(self.dropped.get() + 1);
        }
        entries.push_back(entry);
    }

    /// The entries, oldest first, and the number dropped. With `clear`,
    /// the buffer is empty afterwards.
    pub fn list(&self, clear: bool) -> (Vec<T>, u64) {
        let listed = (
            self.entries.borrow().iter().cloned().collect(),
            self.dropped.get(),
        );
        if clear {
            self.entries.borrow_mut().clear();
            self.dropped.set(0);
        }
        listed
    }
}

/// One line of the page's console, or an error no script caught.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleMessage {
    pub level: String,
    pub text: String,
    /// Where the page's code wrote it: address, line and column.
    pub source: String,
}

/// One request of the page.
#[derive(Clone, Debug, Default)]
pub struct Request {
    /// The request's number in its tab, for asking for its body.
    pub id: u64,
    /// Milliseconds from the start of the log to the start of the request.
    pub started_ms: u64,
    /// How long it took, once it has ended.
    pub duration_ms: Option<u64>,
    pub request_headers: Vec<(String, String)>,
    pub response_headers: Vec<(String, String)>,
    /// The engine's object, to read the body from while the page lives.
    pub resource: Option<webkit6::WebResource>,
    pub method: String,
    pub url: String,
    /// The HTTP status, 0 while there is no response.
    pub status: u32,
    pub mime: String,
    /// The size the server announced, 0 when it announced none.
    pub size: u64,
    /// Why the request failed, when it did.
    pub error: Option<String>,
    /// The body, kept when the request finished, so it can be read after
    /// its page is gone. Only small bodies are kept.
    pub kept: Option<glib::Bytes>,
}

/// The largest body that is kept when its request finishes.
pub const KEPT_BODY_BYTES: usize = 2 * 1024 * 1024;
/// The most bytes of bodies a page keeps; the oldest go first.
pub const KEPT_BODIES_BYTES: usize = 32 * 1024 * 1024;

/// The log of one page.
pub struct AgentLog {
    pub console: Buffer<ConsoleMessage>,
    pub network: Buffer<Rc<RefCell<Request>>>,
    /// How many requests are under way.
    pub in_flight: Cell<u32>,
    /// When a request last began or ended.
    pub last_activity: Cell<Option<std::time::Instant>>,
    /// When the log began.
    pub created: std::time::Instant,
    next_id: Cell<u64>,
    /// The script of the mock rules and extra headers given to this page.
    pub net_script: RefCell<Option<webkit6::UserScript>>,
    /// The script that answers this page's questions about the device.
    pub emulate_script: RefCell<Option<webkit6::UserScript>>,
    /// What the page sent with its own requests: method, address and
    /// body, as the page's script reported them. Newest last.
    pub sent: RefCell<VecDeque<(String, String, String)>>,
    /// The scripts that give sites the storage of a loaded state, one
    /// for each site.
    pub state_scripts: RefCell<Vec<webkit6::UserScript>>,
}

impl Default for AgentLog {
    fn default() -> Self {
        Self {
            console: Buffer::default(),
            network: Buffer::default(),
            in_flight: Cell::new(0),
            last_activity: Cell::new(None),
            created: std::time::Instant::now(),
            next_id: Cell::new(1),
            net_script: RefCell::new(None),
            emulate_script: RefCell::new(None),
            sent: RefCell::default(),
            state_scripts: RefCell::default(),
        }
    }
}

impl AgentLog {
    /// The number of the next request.
    pub fn next_id(&self) -> u64 {
        self.next_id.replace(self.next_id.get() + 1)
    }

    /// A request began.
    pub fn began(&self) {
        self.in_flight.set(self.in_flight.get() + 1);
        self.last_activity.set(Some(std::time::Instant::now()));
    }

    /// A request ended.
    pub fn ended(&self) {
        self.in_flight.set(self.in_flight.get().saturating_sub(1));
        self.last_activity.set(Some(std::time::Instant::now()));
    }

    /// Whether no request has been under way for `quiet`.
    pub fn idle_for(&self, quiet: std::time::Duration) -> bool {
        self.in_flight.get() == 0
            && self
                .last_activity
                .get()
                .is_none_or(|last| last.elapsed() >= quiet)
    }
}

/// `text` cut to `TEXT_LIMIT` characters.
pub fn clip(text: &str) -> String {
    match text.char_indices().nth(TEXT_LIMIT) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_keeps_the_newest_entries_and_counts_the_rest() {
        let buffer = Buffer::default();
        for number in 0..CAPACITY + 3 {
            buffer.push(number);
        }
        let (entries, dropped) = buffer.list(false);
        assert_eq!(entries.len(), CAPACITY);
        assert_eq!((entries[0], dropped), (3, 3));
        assert_eq!(buffer.list(true).0.len(), CAPACITY);
        assert_eq!(buffer.list(false), (Vec::new(), 0));
    }

    #[test]
    fn the_network_is_idle_some_time_after_the_last_request() {
        let log = AgentLog::default();
        assert_eq!((log.next_id(), log.next_id()), (1, 2));
        let quiet = std::time::Duration::from_millis(30);
        assert!(log.idle_for(quiet));
        log.began();
        assert!(!log.idle_for(std::time::Duration::ZERO));
        log.ended();
        log.ended();
        assert_eq!(log.in_flight.get(), 0);
        assert!(!log.idle_for(quiet));
        std::thread::sleep(quiet);
        assert!(log.idle_for(quiet));
    }

    #[test]
    fn long_text_is_cut_at_a_character() {
        assert_eq!(clip("short"), "short");
        let long = "é".repeat(TEXT_LIMIT + 5);
        let cut = clip(&long);
        assert_eq!(cut.chars().count(), TEXT_LIMIT + 1);
        assert!(cut.ends_with('…'));
    }
}
