//! Portable backups of bookmarks and history.
//!
//! Two formats are read and written:
//!
//! - **Bookmarks as HTML**, the Netscape bookmark file every browser
//!   imports and exports. Folders are flattened: Bitter Browser keeps one
//!   list.
//! - **A JSON backup** of bookmarks and history with their times and visit
//!   counts, for moving a profile or keeping a copy.
//!
//! A backup file is untrusted input, also when the browser wrote it: it may
//! have been edited or come from someone else. Files are size-capped, every
//! record is validated, and anything that is not a plain web address is
//! left out and counted instead of being imported.

use crate::bookmarks::BookmarkRecord;
use crate::history::HistoryRecord;
use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// The largest backup file that is read.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// The most bookmarks, and the most history entries, taken from one file.
pub const MAX_RECORDS: usize = 100_000;
const MAX_URL_BYTES: usize = 4096;
const MAX_TITLE_CHARS: usize = 512;
/// 9999-12-31, the last time a record may claim.
const MAX_TIME: i64 = 253_402_300_799;
const FORMAT: &str = "bitter-browser-backup";
const VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{}", tr("the file is larger than 32 MiB"))]
    TooLarge,
    #[error("{}", tr("the file is not text in UTF-8"))]
    NotText,
    #[error("{}", tr("the file is not a bookmark file or a Bitter Browser backup"))]
    UnknownFormat,
    #[error("{}", tr("the backup could not be read: {error}").replace("{error}", &.0))]
    Json(String),
    #[error(
        "{}",
        tr("the backup was written by a newer version of Bitter Browser")
    )]
    NewerVersion,
}

/// What a backup file holds after validation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backup {
    pub bookmarks: Vec<BookmarkRecord>,
    pub history: Vec<HistoryRecord>,
    /// Records left out: not a web address, a duplicate, or over a limit.
    pub skipped: usize,
}

#[derive(Deserialize, Serialize)]
struct Document {
    format: String,
    version: u32,
    /// When the backup was written (Unix seconds).
    #[serde(default)]
    exported: i64,
    #[serde(default)]
    bookmarks: Vec<SavedBookmark>,
    #[serde(default)]
    history: Vec<SavedVisit>,
}

#[derive(Deserialize, Serialize)]
struct SavedBookmark {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    added: i64,
}

#[derive(Deserialize, Serialize)]
struct SavedVisit {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default = "one")]
    visits: i64,
    #[serde(default)]
    last_visit: i64,
}

fn one() -> i64 {
    1
}

/// A web address that may be stored: `http` or `https` with a host, without
/// credentials or control characters, in its normalized spelling.
fn clean_url(url: &str) -> Option<String> {
    let url = url.trim();
    if url.len() > MAX_URL_BYTES || url.chars().any(char::is_control) {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    (matches!(parsed.scheme(), "http" | "https")
        && parsed.host().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none())
    .then(|| parsed.into())
}

fn clean_title(title: &str) -> String {
    title
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_TITLE_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn clean_time(time: i64) -> i64 {
    time.clamp(0, MAX_TIME)
}

/// Validates records one by one, keeping the first of each address.
struct Collector<T> {
    seen: HashSet<String>,
    records: Vec<T>,
    skipped: usize,
}

impl<T> Collector<T> {
    fn new() -> Self {
        Self {
            seen: HashSet::new(),
            records: Vec::new(),
            skipped: 0,
        }
    }

    fn push(&mut self, url: &str, build: impl FnOnce(String) -> T) {
        match clean_url(url) {
            Some(url) if self.records.len() < MAX_RECORDS && self.seen.insert(url.clone()) => {
                self.records.push(build(url));
            }
            _ => self.skipped += 1,
        }
    }
}

/// Writes bookmarks as a Netscape bookmark file.
pub fn bookmarks_to_html(bookmarks: &[BookmarkRecord]) -> String {
    let mut html = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <!-- This is an automatically generated file.\n     \
         It will be read and overwritten.\n     \
         DO NOT EDIT! -->\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Bookmarks</TITLE>\n\
         <H1>Bookmarks</H1>\n\
         <DL><p>\n",
    );
    for bookmark in bookmarks {
        let title = if bookmark.title.trim().is_empty() {
            &bookmark.url
        } else {
            &bookmark.title
        };
        html.push_str(&format!(
            "    <DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
            escape(&bookmark.url),
            clean_time(bookmark.added),
            escape(title),
        ));
    }
    html.push_str("</DL><p>\n");
    html
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            ch => escaped.push(ch),
        }
    }
    escaped
}

/// Decodes the character references bookmark files use.
fn unescape(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        let reference = rest[1..]
            .find(';')
            .filter(|end| *end <= 10)
            .map(|end| &rest[1..=end]);
        let character = reference.and_then(|name| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => {
                let number = name.strip_prefix('#')?;
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        match (character, reference) {
            (Some(character), Some(name)) => {
                decoded.push(character);
                rest = &rest[name.len() + 2..];
            }
            _ => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

/// The value of `name` in the attribute text of a tag, quoted or bare.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let lower = attributes.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(name) {
        let start = from + found;
        let end = start + name.len();
        from = end;
        // The name must be a whole attribute name followed by `=`.
        let boundary = start == 0 || lower.as_bytes()[start - 1].is_ascii_whitespace();
        let value = attributes[end..].trim_start();
        let Some(value) = value.strip_prefix('=').filter(|_| boundary) else {
            continue;
        };
        let value = value.trim_start();
        let raw = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => value[1..].split(quote).next().unwrap_or_default(),
            _ => value.split(char::is_whitespace).next().unwrap_or_default(),
        };
        return Some(unescape(raw));
    }
    None
}

/// Reads the links of a Netscape bookmark file. Folders, separators and
/// anything that is not a web address are left out.
pub fn bookmarks_from_html(input: &str) -> Backup {
    let lower = input.to_ascii_lowercase();
    let mut collector = Collector::new();
    let mut position = 0;
    while let Some(found) = lower[position..].find("<a") {
        let start = position + found;
        position = start + 2;
        // `<a` must be a whole tag name: `<a href…>`, not `<abbr>`.
        if !lower
            .as_bytes()
            .get(position)
            .is_some_and(u8::is_ascii_whitespace)
        {
            continue;
        }
        let Some(close) = lower[position..].find('>') else {
            break;
        };
        let attributes = &input[position..position + close];
        let text_start = position + close + 1;
        let text_end = lower[text_start..]
            .find("</a")
            .map_or(input.len(), |end| text_start + end);
        position = text_end;
        let Some(address) = attribute(attributes, "href") else {
            collector.skipped += 1;
            continue;
        };
        let added = attribute(attributes, "add_date")
            .and_then(|date| date.trim().parse::<i64>().ok())
            .unwrap_or(0);
        // Titles may hold inline tags such as `<b>`; keep their text.
        let mut title = String::new();
        let mut in_tag = false;
        for ch in input[text_start..text_end].chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                ch if !in_tag => title.push(ch),
                _ => {}
            }
        }
        let title = clean_title(&unescape(&title));
        collector.push(&address, |url| BookmarkRecord {
            title: if title == url { String::new() } else { title },
            url,
            added: clean_time(added),
        });
    }
    Backup {
        bookmarks: collector.records,
        history: Vec::new(),
        skipped: collector.skipped,
    }
}

/// Writes bookmarks and history as a JSON backup.
pub fn to_json(bookmarks: &[BookmarkRecord], history: &[HistoryRecord], exported: i64) -> Vec<u8> {
    let document = Document {
        format: FORMAT.to_owned(),
        version: VERSION,
        exported,
        bookmarks: bookmarks
            .iter()
            .map(|record| SavedBookmark {
                url: record.url.clone(),
                title: record.title.clone(),
                added: record.added,
            })
            .collect(),
        history: history
            .iter()
            .map(|record| SavedVisit {
                url: record.url.clone(),
                title: record.title.clone(),
                visits: record.visits,
                last_visit: record.last_visit,
            })
            .collect(),
    };
    let mut bytes = serde_json::to_vec_pretty(&document).expect("backup records are plain data");
    bytes.push(b'\n');
    bytes
}

/// Reads and validates a JSON backup.
pub fn from_json(bytes: &[u8]) -> Result<Backup, BackupError> {
    let document: Document =
        serde_json::from_slice(bytes).map_err(|error| BackupError::Json(error.to_string()))?;
    if document.format != FORMAT {
        return Err(BackupError::UnknownFormat);
    }
    if document.version == 0 || document.version > VERSION {
        return Err(BackupError::NewerVersion);
    }
    let mut bookmarks = Collector::new();
    for saved in &document.bookmarks {
        bookmarks.push(&saved.url, |url| BookmarkRecord {
            url,
            title: clean_title(&saved.title),
            added: clean_time(saved.added),
        });
    }
    let mut history = Collector::new();
    for saved in &document.history {
        history.push(&saved.url, |url| HistoryRecord {
            url,
            title: clean_title(&saved.title),
            visits: saved.visits.clamp(1, i64::from(u32::MAX)),
            last_visit: clean_time(saved.last_visit),
        });
    }
    Ok(Backup {
        bookmarks: bookmarks.records,
        history: history.records,
        skipped: bookmarks.skipped + history.skipped,
    })
}

/// Reads a backup of either format from bytes, by looking at its content.
pub fn parse(bytes: &[u8]) -> Result<Backup, BackupError> {
    if bytes.len() > MAX_BYTES {
        return Err(BackupError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| BackupError::NotText)?;
    let start = text.trim_start_matches('\u{feff}').trim_start();
    if start.starts_with('{') {
        return from_json(start.as_bytes());
    }
    let head: String = start
        .chars()
        .take(2048)
        .collect::<String>()
        .to_ascii_lowercase();
    if head.contains("netscape-bookmark-file") || head.contains("<dl") || head.contains("<a ") {
        return Ok(bookmarks_from_html(start));
    }
    Err(BackupError::UnknownFormat)
}

/// Reads a backup file of either format. At most [`MAX_BYTES`] are read.
pub fn read(path: &Path) -> Result<Backup, BackupError> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, tr("not a regular file")).into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes)?;
    parse(&bytes)
}

/// Writes a backup file next to its final name and renames it into place,
/// so a failed write never leaves half a file.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    crate::config::stage(parent, ".backup-", bytes)?
        .persist(path)
        .map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bookmark(url: &str, title: &str, added: i64) -> BookmarkRecord {
        BookmarkRecord {
            url: url.into(),
            title: title.into(),
            added,
        }
    }

    #[test]
    fn bookmarks_round_trip_through_the_netscape_format() {
        let bookmarks = [
            bookmark(
                "https://example.test/?a=1&b=<2>",
                "Tom & \"Jerry\" <3 'x'",
                1_700_000_000,
            ),
            bookmark("http://plain.example.test/", "", 5),
        ];
        let html = bookmarks_to_html(&bookmarks);
        assert!(html.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
        assert!(html.contains(
            r#"<DT><A HREF="https://example.test/?a=1&amp;b=&lt;2&gt;" ADD_DATE="1700000000">Tom &amp; &quot;Jerry&quot; &lt;3 &#39;x&#39;</A>"#
        ));
        // A bookmark without a title is written with its address as the text.
        assert!(html.contains(r#">http://plain.example.test/</A>"#));

        let read = parse(html.as_bytes()).unwrap();
        assert_eq!(read.skipped, 0);
        assert!(read.history.is_empty());
        assert_eq!(read.bookmarks[0].url, "https://example.test/?a=1&b=%3C2%3E");
        assert_eq!(read.bookmarks[0].title, "Tom & \"Jerry\" <3 'x'");
        assert_eq!(read.bookmarks[0].added, 1_700_000_000);
        assert_eq!(
            read.bookmarks[1],
            bookmark("http://plain.example.test/", "", 5)
        );
    }

    #[test]
    fn files_from_other_browsers_are_read_and_folders_are_flattened() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks Menu</H1>
<DL><p>
    <DT><H3 ADD_DATE="1" LAST_MODIFIED="2" PERSONAL_TOOLBAR_FOLDER="true">Toolbar</H3>
    <DL><p>
        <DT><A HREF="https://news.example.test/" ADD_DATE="1600000000" LAST_MODIFIED="1600000001" ICON="data:image/png;base64,AAAA">News &#38; <b>more</b> &#x263A;</A>
        <DT><a href='https://single.example.test/path' add_date=1600000002 >Single quotes</a>
        <DD>A description that is not a link
    </DL><p>
    <HR>
    <DT><A HREF="place:sort=8&maxResults=10">Most Visited</A>
    <DT><A HREF="javascript:alert(1)">Bookmarklet</A>
    <DT><A HREF="file:///etc/passwd">Local file</A>
    <DT><A HREF="https://user:secret@example.test/">With credentials</A>
    <DT><A HREF="https://news.example.test/">Duplicate</A>
    <DT><A NAME="anchor">No address</A>
    <DT><A HREF="https://untitled.example.test/"></A>
    <DT><A HREF="https://last.example.test/" ADD_DATE="not a number">Unclosed
"#;
        let read = parse(html.as_bytes()).unwrap();
        let rows: Vec<_> = read
            .bookmarks
            .iter()
            .map(|record| (record.url.as_str(), record.title.as_str(), record.added))
            .collect();
        assert_eq!(
            rows,
            [
                ("https://news.example.test/", "News & more ☺", 1_600_000_000),
                (
                    "https://single.example.test/path",
                    "Single quotes",
                    1_600_000_002
                ),
                ("https://untitled.example.test/", "", 0),
                ("https://last.example.test/", "Unclosed", 0),
            ]
        );
        assert_eq!(read.skipped, 6);
    }

    #[test]
    fn json_backups_round_trip_bookmarks_and_history() {
        let bookmarks = [bookmark("https://example.test/", "Example", 10)];
        let history = [HistoryRecord {
            url: "https://example.test/read".into(),
            title: "Reading".into(),
            visits: 7,
            last_visit: 20,
        }];
        let bytes = to_json(&bookmarks, &history, 30);
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains(r#""format": "bitter-browser-backup""#));
        assert!(text.contains(r#""version": 1"#));
        assert!(text.ends_with('\n'));
        let read = parse(&bytes).unwrap();
        assert_eq!(read.bookmarks, bookmarks);
        assert_eq!(read.history, history);
        assert_eq!(read.skipped, 0);
        // A byte order mark and leading space are tolerated.
        let mut marked = "\u{feff}  ".as_bytes().to_vec();
        marked.extend_from_slice(&bytes);
        assert_eq!(parse(&marked).unwrap(), read);
    }

    #[test]
    fn hostile_json_records_are_cleaned_or_left_out() {
        let long_title = "t".repeat(2000);
        let long_url = format!("https://example.test/{}", "a".repeat(5000));
        let json = serde_json::json!({
            "format": "bitter-browser-backup",
            "version": 1,
            "bookmarks": [
                {"url": "  HTTPS://Example.test/A  ", "title": "  line\nbreak\u{0007}  ", "added": -5},
                {"url": "https://example.test/A", "title": "duplicate"},
                {"url": "javascript:alert(1)"},
                {"url": "bitter://history/delete?url=x"},
                {"url": "https://exa\nmple.test/"},
                {"url": long_url},
                {"url": "https://ok.example.test/", "title": long_title, "added": i64::MAX},
            ],
            "history": [
                {"url": "https://example.test/h", "visits": -3, "last_visit": 99},
                {"url": "https://example.test/many", "visits": i64::MAX},
                {"url": "ftp://example.test/"},
                {"url": "https://a:b@example.test/"},
            ],
        });
        let read = parse(json.to_string().as_bytes()).unwrap();
        assert_eq!(read.bookmarks.len(), 2);
        assert_eq!(
            read.bookmarks[0],
            bookmark("https://example.test/A", "linebreak", 0)
        );
        assert_eq!(read.bookmarks[1].title.chars().count(), 512);
        assert_eq!(read.bookmarks[1].added, MAX_TIME);
        assert_eq!(read.history.len(), 2);
        assert_eq!(read.history[0].visits, 1);
        assert_eq!(read.history[0].last_visit, 99);
        assert_eq!(read.history[1].visits, i64::from(u32::MAX));
        assert_eq!(read.skipped, 7);
    }

    #[test]
    fn unreadable_backups_are_rejected_with_a_reason() {
        let reject = |bytes: &[u8]| parse(bytes).unwrap_err().to_string();
        assert_eq!(reject(b"\xff\xfe\x00"), "the file is not text in UTF-8");
        assert_eq!(
            reject(b"just some text"),
            "the file is not a bookmark file or a Bitter Browser backup"
        );
        assert_eq!(
            reject(br#"{"format":"something-else","version":1}"#),
            "the file is not a bookmark file or a Bitter Browser backup"
        );
        assert_eq!(
            reject(br#"{"format":"bitter-browser-backup","version":2}"#),
            "the backup was written by a newer version of Bitter Browser"
        );
        assert_eq!(
            reject(br#"{"format":"bitter-browser-backup","version":0}"#),
            "the backup was written by a newer version of Bitter Browser"
        );
        assert!(
            reject(br#"{"format":"bitter-browser-backup","version":1,"bookmarks":7}"#)
                .starts_with("the backup could not be read: ")
        );
        assert!(reject(b"{ truncated").starts_with("the backup could not be read: "));
        let oversized = vec![b' '; MAX_BYTES + 1];
        assert_eq!(reject(&oversized), "the file is larger than 32 MiB");
        // An empty JSON backup is valid and holds nothing.
        let empty = parse(br#"{"format":"bitter-browser-backup","version":1}"#).unwrap();
        assert_eq!(empty, Backup::default());
    }

    #[test]
    fn one_file_gives_at_most_the_record_limit() {
        let mut html = String::from("<DL>");
        for index in 0..MAX_RECORDS + 25 {
            html.push_str(&format!(
                "<DT><A HREF=\"https://example.test/{index}\">x</A>\n"
            ));
        }
        let read = parse(html.as_bytes()).unwrap();
        assert_eq!(read.bookmarks.len(), MAX_RECORDS);
        assert_eq!(read.skipped, 25);
    }

    #[test]
    fn character_references_and_attributes_are_decoded_carefully() {
        assert_eq!(
            unescape("a &amp; b &lt;c&gt; &quot;d&quot; &apos;e&apos;&nbsp;f"),
            "a & b <c> \"d\" 'e' f"
        );
        assert_eq!(unescape("&#65;&#x42;&#X43;"), "ABC");
        // Unknown, unterminated and invalid references stay as written.
        assert_eq!(
            unescape("&unknown; & &#xZZ; &#1114112; &amp"),
            "&unknown; & &#xZZ; &#1114112; &amp"
        );
        assert_eq!(
            attribute(r#" data-href="no" HREF="yes""#, "href").as_deref(),
            Some("yes")
        );
        assert_eq!(
            attribute(" href = bare other=1", "href").as_deref(),
            Some("bare")
        );
        assert_eq!(attribute(" href", "href"), None);
        assert_eq!(attribute(r#" title="href""#, "href"), None);
        assert_eq!(
            attribute(r#" href="a&amp;b""#, "href").as_deref(),
            Some("a&b")
        );
    }

    #[test]
    fn files_are_written_atomically_and_read_with_a_size_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.json");
        let bytes = to_json(&[bookmark("https://example.test/", "Example", 1)], &[], 2);
        write(&path, &bytes).unwrap();
        write(&path, &bytes).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(read(&path).unwrap().bookmarks.len(), 1);
        // No temporary file is left next to the backup.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        assert!(matches!(
            read(&dir.path().join("missing.json")),
            Err(BackupError::Io(_))
        ));
        assert!(matches!(read(dir.path()), Err(BackupError::Io(_))));
        assert!(write(&dir.path().join("missing").join("x.json"), &bytes).is_err());
        let large = dir.path().join("large.html");
        std::fs::write(&large, vec![b'a'; MAX_BYTES + 10]).unwrap();
        assert!(matches!(read(&large), Err(BackupError::TooLarge)));
    }
}
