//! What a page did while a program controlled its tab: console messages
//! and network requests, for the automation calls that list them.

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
}

/// One request of the page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub url: String,
    /// The HTTP status, 0 while there is no response.
    pub status: u32,
    pub mime: String,
    /// The size the server announced, 0 when it announced none.
    pub size: u64,
    /// Why the request failed, when it did.
    pub error: Option<String>,
}

/// The log of one page.
#[derive(Default)]
pub struct AgentLog {
    pub console: Buffer<ConsoleMessage>,
    pub network: Buffer<Rc<RefCell<Request>>>,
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
    fn long_text_is_cut_at_a_character() {
        assert_eq!(clip("short"), "short");
        let long = "é".repeat(TEXT_LIMIT + 5);
        let cut = clip(&long);
        assert_eq!(cut.chars().count(), TEXT_LIMIT + 1);
        assert!(cut.ends_with('…'));
    }
}
