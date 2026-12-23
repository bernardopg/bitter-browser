//! What a page did while a program controlled its tab: console messages
//! and network requests, for the automation calls that list them.

use gtk4::glib;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

/// How many entries of each kind a tab keeps. Older ones are dropped.
pub const CAPACITY: usize = 500;
/// The longest text of one entry, in characters.
pub const TEXT_LIMIT: usize = 2000;

/// The newest `CAPACITY` entries, and how many were dropped before them.
pub struct Buffer<T> {
    entries: RefCell<VecDeque<T>>,
    /// When each entry was pushed, in microseconds since 1970 (UTC).
    times: RefCell<VecDeque<i64>>,
    dropped: Cell<u64>,
    /// How many entries were ever pushed. Unlike `dropped`, emptying the
    /// buffer does not reset it, so it numbers every entry for a reader
    /// that keeps its own place, such as a panel.
    pushed: Cell<u64>,
}

impl<T> Default for Buffer<T> {
    fn default() -> Self {
        Self {
            entries: RefCell::default(),
            times: RefCell::default(),
            dropped: Cell::new(0),
            pushed: Cell::new(0),
        }
    }
}

impl<T: Clone> Buffer<T> {
    pub fn push(&self, entry: T) {
        let mut entries = self.entries.borrow_mut();
        let mut times = self.times.borrow_mut();
        if entries.len() >= CAPACITY {
            entries.pop_front();
            times.pop_front();
            self.dropped.set(self.dropped.get() + 1);
        }
        entries.push_back(entry);
        times.push_back(glib::real_time());
        self.pushed.set(self.pushed.get() + 1);
    }

    /// How many entries were ever pushed: the number the next one gets.
    pub fn pushed(&self) -> u64 {
        self.pushed.get()
    }

    /// How many entries were dropped since the buffer was last emptied.
    pub fn dropped(&self) -> u64 {
        self.dropped.get()
    }

    /// The entries numbered `from` and later that the buffer still holds,
    /// oldest first, each with its number and when it was pushed, and the
    /// number of the oldest entry held. Nothing changes in the buffer.
    pub fn since(&self, from: u64) -> (u64, Vec<(u64, T, i64)>) {
        let entries = self.entries.borrow();
        let times = self.times.borrow();
        let oldest = self.pushed.get() - entries.len() as u64;
        let skip = from.saturating_sub(oldest) as usize;
        let listed = entries
            .iter()
            .zip(times.iter())
            .enumerate()
            .skip(skip)
            .map(|(index, (entry, time))| (oldest + index as u64, entry.clone(), *time))
            .collect();
        (oldest, listed)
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
            self.times.borrow_mut().clear();
            self.dropped.set(0);
        }
        listed
    }
}

/// What a line of the console is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConsoleKind {
    #[default]
    Message,
    /// `console.table`: the text is rows of columns, the names first.
    Table,
    /// The title of a group (`console.group`), and the group's number.
    Group { id: u64, collapsed: bool },
}

/// How the page wants a part of a message to look (`%c`). The colors are
/// CSS, as the page wrote them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConsoleStyle {
    /// The part of the text, in UTF-16 units, as scripts count.
    pub from: usize,
    pub to: usize,
    pub color: String,
    pub background: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
}

/// One line of the page's console, or an error no script caught.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConsoleMessage {
    pub level: String,
    pub text: String,
    /// Where the page's code wrote it: address, line and column.
    pub source: String,
    pub kind: ConsoleKind,
    /// The numbers of the groups the line is in, outermost first.
    pub groups: Vec<u64>,
    pub styles: Vec<ConsoleStyle>,
}

impl ConsoleMessage {
    /// A message as the page's script reports it (`automation/console.js`).
    /// The page can write anything there, so every part has a limit.
    pub fn reported(message: &serde_json::Value) -> Self {
        let word = |value: &serde_json::Value| value.as_str().unwrap_or("").to_owned();
        let kind = match message["kind"].as_str() {
            Some("table") => ConsoleKind::Table,
            Some(kind @ ("group" | "collapsed")) => ConsoleKind::Group {
                id: message["group"].as_u64().unwrap_or(0),
                collapsed: kind == "collapsed",
            },
            _ => ConsoleKind::Message,
        };
        let text = message["text"].as_str().unwrap_or("");
        let list = |name: &str| message[name].as_array().map_or(&[][..], Vec::as_slice);
        Self {
            level: message["level"]
                .as_str()
                .filter(|level| ["log", "info", "warn", "error", "debug"].contains(level))
                .unwrap_or("log")
                .to_owned(),
            text: if kind == ConsoleKind::Table {
                clip_to(text, 2 * TEXT_LIMIT)
            } else {
                clip(text)
            },
            source: clip(message["source"].as_str().unwrap_or("")),
            kind,
            groups: list("groups")
                .iter()
                .take(32)
                .filter_map(serde_json::Value::as_u64)
                .collect(),
            styles: list("styles")
                .iter()
                .take(100)
                .map(|style| ConsoleStyle {
                    from: style["from"].as_u64().unwrap_or(0) as usize,
                    to: style["to"].as_u64().unwrap_or(0) as usize,
                    color: clip_to(&word(&style["color"]), 100),
                    background: clip_to(&word(&style["background"]), 100),
                    bold: style["weight"] == "bold",
                    italic: style["slant"] == "italic",
                    underline: style["line"] == "underline",
                    strikethrough: style["line"] == "line-through",
                })
                .collect(),
        }
    }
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
    /// Whether the browser blocked it: a content filter, a blocked
    /// address or offline mode. A request a filter blocks before it
    /// starts is never reported by the engine, so it is not recorded;
    /// one blocked after a redirect is.
    pub blocked: bool,
    /// The body, kept when the request finished, so it can be read after
    /// its page is gone. Only small bodies are kept.
    pub kept: Option<glib::Bytes>,
    /// The redirects the request followed, in order: the status of each
    /// redirect and the address it sent the request to. The entry keeps
    /// the first address; its status and headers are the last answer's.
    pub redirects: Vec<(u32, String)>,
}

/// The largest body that is kept when its request finishes.
pub const KEPT_BODY_BYTES: usize = 2 * 1024 * 1024;
/// The most bytes of bodies a page keeps; the oldest go first.
pub const KEPT_BODIES_BYTES: usize = 32 * 1024 * 1024;

/// A request under way: true until it ends, and its entry.
type OpenRequest = (Rc<Cell<bool>>, Weak<RefCell<Request>>);

/// The log of one page.
pub struct AgentLog {
    pub console: Buffer<ConsoleMessage>,
    pub network: Buffer<Rc<RefCell<Request>>>,
    /// How many requests are under way.
    pub in_flight: Cell<u32>,
    /// The requests under way: each flag is true until its request ends.
    open: RefCell<Vec<OpenRequest>>,
    /// How many button releases and key releases of real input the
    /// page reported having handled.
    released: Cell<(u64, u64)>,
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
            open: RefCell::default(),
            released: Cell::new((0, 0)),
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
    /// The page may report the response of its own fetch or XHR. Never
    /// invent a request or replace a usable engine body with page data.
    pub fn record_response(&self, response: &serde_json::Value) {
        let (Some(url), Some(method), Some(status), Some(data)) = (
            response["url"].as_str(),
            response["method"].as_str(),
            response["status"].as_u64(),
            response["data"].as_str(),
        ) else {
            return;
        };
        if data.len() > KEPT_BODY_BYTES.div_ceil(3) * 4 || status == 0 {
            return;
        }
        let (requests, _) = self.network.list(false);
        let Some(entry) = requests.iter().rev().find(|entry| {
            let row = entry.borrow();
            row.url == url && row.method == method
        }) else {
            return;
        };
        {
            let row = entry.borrow();
            let actual = if row.status != 0 {
                row.status
            } else {
                row.resource
                    .as_ref()
                    .and_then(webkit6::WebResource::response)
                    .map_or(0, |response| response.status_code())
            };
            if u64::from(actual) != status || row.error.is_some() {
                return;
            }
        }
        if let Some(bytes) = bitter_agent::base64::decode(data) {
            self.keep_body(entry, bytes, true);
        }
    }

    pub fn keep_body(&self, entry: &RefCell<Request>, bytes: Vec<u8>, page: bool) {
        if bytes.len() > KEPT_BODY_BYTES {
            return;
        }
        {
            let mut row = entry.borrow_mut();
            // WebKitGTK returns a single NUL for discarded subresources.
            // If both sources saw a single NUL it remains intact.
            let missing = |data: &[u8]| data == [0];
            if let Some(old) = &row.kept
                && (if page { !missing(old) } else { missing(&bytes) })
            {
                return;
            }
            row.kept = Some(glib::Bytes::from_owned(bytes));
        }
        let (requests, _) = self.network.list(false);
        let mut total = 0;
        for request in requests.iter().rev() {
            let mut request = request.borrow_mut();
            let size = request.kept.as_ref().map_or(0, |kept| kept.len());
            if total + size > KEPT_BODIES_BYTES {
                request.kept = None;
            } else {
                total += size;
            }
        }
    }

    /// The number of the next request.
    pub fn next_id(&self) -> u64 {
        self.next_id.replace(self.next_id.get() + 1)
    }

    /// The number of the latest request, 0 before the first.
    pub fn last_id(&self) -> u64 {
        self.next_id.get() - 1
    }

    /// A request began. The flag it returns is true until the request
    /// ends: give it to `ended`.
    pub fn began(&self, entry: &Rc<RefCell<Request>>) -> Rc<Cell<bool>> {
        let flag = Rc::new(Cell::new(true));
        let mut open = self.open.borrow_mut();
        open.retain(|(open, _)| open.get());
        open.push((flag.clone(), Rc::downgrade(entry)));
        self.in_flight.set(self.in_flight.get() + 1);
        self.last_activity.set(Some(std::time::Instant::now()));
        flag
    }

    /// A request ended. Only its first end counts.
    pub fn ended(&self, open: &Cell<bool>) {
        if open.replace(false) {
            self.in_flight.set(self.in_flight.get().saturating_sub(1));
            self.last_activity.set(Some(std::time::Instant::now()));
        }
    }

    /// A new page began loading in the tab. The engine forgets every
    /// request it was following then (WebKitGTK clears its list of
    /// resources when a load starts), so a request whose end it learns
    /// afterwards never says that it finished or failed. On a busy
    /// computer, the end of a request the old page cancelled can arrive
    /// after the start of the new load. Such requests no longer count
    /// as under way; otherwise the network would never be idle again.
    pub fn abandon_open(&self) {
        for (open, entry) in self.open.take() {
            if !open.replace(false) {
                continue;
            }
            self.in_flight.set(self.in_flight.get().saturating_sub(1));
            if let Some(entry) = entry.upgrade() {
                let mut entry = entry.borrow_mut();
                if entry.error.is_none() {
                    entry.error = Some(
                        "The engine stopped reporting this request when the next page began \
                         loading."
                            .to_owned(),
                    );
                }
            }
        }
    }

    /// The page handled a real input event of `kind`.
    pub fn note_input(&self, kind: &str) {
        let (mouse, keys) = self.released.get();
        match kind {
            "mouseup" => self.released.set((mouse + 1, keys)),
            "keyup" => self.released.set((mouse, keys + 1)),
            _ => {}
        }
    }

    /// How many real input events of `kind` (`mouseup` or `keyup`) the
    /// page reported having handled.
    pub fn input_seen(&self, kind: &str) -> u64 {
        let (mouse, keys) = self.released.get();
        match kind {
            "mouseup" => mouse,
            "keyup" => keys,
            _ => 0,
        }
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
    clip_to(text, TEXT_LIMIT)
}

fn clip_to(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discarded_resource_data_can_arrive_before_or_after_the_page_copy() {
        let log = AgentLog::default();
        let row = Rc::new(RefCell::new(Request {
            method: "GET".into(),
            url: "https://test.invalid/data".into(),
            status: 503,
            ..Request::default()
        }));
        log.network.push(row.clone());
        let mut report = serde_json::json!({
            "method": "GET", "url": "https://test.invalid/data", "status": 200, "data": "YWJj"
        });
        log.record_response(&report);
        assert!(row.borrow().kept.is_none());
        report["status"] = serde_json::json!(503);
        for before in [false, true] {
            row.borrow_mut().kept = None;
            if before {
                log.keep_body(&row, vec![0], false);
            }
            log.record_response(&report);
            log.keep_body(&row, vec![0], false);
            assert_eq!(row.borrow().kept.as_deref(), Some(b"abc".as_slice()));
        }
        log.keep_body(&row, b"native".to_vec(), false);
        log.record_response(&report);
        assert_eq!(row.borrow().kept.as_deref(), Some(b"native".as_slice()));
        log.network.list(true);
        row.borrow_mut().kept = None;
        log.record_response(&report);
        assert!(row.borrow().kept.is_none());
    }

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

    /// A reader that keeps its own place, as the console panel does, gets
    /// each entry once with its number, and emptying the buffer does not
    /// renumber what comes next.
    #[test]
    fn a_buffer_numbers_every_entry_for_readers_that_keep_their_place() {
        let buffer = Buffer::default();
        for number in 0..CAPACITY + 3 {
            buffer.push(number);
        }
        assert_eq!(buffer.pushed(), CAPACITY as u64 + 3);
        let (oldest, all) = buffer.since(0);
        assert_eq!((oldest, all.len()), (3, CAPACITY));
        assert_eq!((all[0].0, all[0].1), (3, 3));
        assert!(all.windows(2).all(|pair| pair[0].2 <= pair[1].2));
        let (_, newest) = buffer.since(CAPACITY as u64 + 1);
        let numbers: Vec<_> = newest.iter().map(|entry| (entry.0, entry.1)).collect();
        assert_eq!(numbers, [(501, 501), (502, 502)]);
        assert!(buffer.since(buffer.pushed()).1.is_empty());
        buffer.list(true);
        buffer.push(7);
        let (oldest, after) = buffer.since(0);
        assert_eq!((oldest, after[0].0, after[0].1), (503, 503, 7));
    }

    #[test]
    fn the_network_is_idle_some_time_after_the_last_request() {
        let log = AgentLog::default();
        assert_eq!(log.last_id(), 0);
        assert_eq!((log.next_id(), log.next_id()), (1, 2));
        assert_eq!(log.last_id(), 2);
        let quiet = std::time::Duration::from_millis(30);
        assert!(log.idle_for(quiet));
        let entry = Rc::new(RefCell::new(Request::default()));
        let open = log.began(&entry);
        assert!(!log.idle_for(std::time::Duration::ZERO));
        log.ended(&open);
        log.ended(&open);
        assert_eq!(log.in_flight.get(), 0);
        assert!(!log.idle_for(quiet));
        std::thread::sleep(quiet);
        assert!(log.idle_for(quiet));
    }

    #[test]
    fn requests_the_engine_forgets_at_a_new_load_end_there() {
        let log = AgentLog::default();
        let (ended, failed, left) = (
            Rc::new(RefCell::new(Request::default())),
            Rc::new(RefCell::new(Request::default())),
            Rc::new(RefCell::new(Request::default())),
        );
        let first = log.began(&ended);
        let second = log.began(&failed);
        failed.borrow_mut().error = Some("refused".to_owned());
        let third = log.began(&left);
        log.ended(&first);
        assert_eq!(log.in_flight.get(), 2);
        log.abandon_open();
        assert_eq!(log.in_flight.get(), 0);
        assert!(log.idle_for(std::time::Duration::ZERO));
        // An end the engine reports late changes nothing.
        log.ended(&third);
        log.ended(&second);
        assert_eq!(log.in_flight.get(), 0);
        assert!(ended.borrow().error.is_none());
        assert_eq!(failed.borrow().error.as_deref(), Some("refused"));
        assert!(
            left.borrow()
                .error
                .as_deref()
                .unwrap()
                .contains("next page")
        );
        // Requests of the new page count again.
        let next = log.began(&ended);
        assert_eq!(log.in_flight.get(), 1);
        log.ended(&next);
        assert_eq!(log.in_flight.get(), 0);
    }

    #[test]
    fn real_input_the_page_reports_is_counted_by_kind() {
        let log = AgentLog::default();
        for kind in ["mouseup", "keyup", "keyup", "click"] {
            log.note_input(kind);
        }
        assert_eq!(
            (
                log.input_seen("mouseup"),
                log.input_seen("keyup"),
                log.input_seen("click")
            ),
            (1, 2, 0)
        );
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
