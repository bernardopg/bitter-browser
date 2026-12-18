//! The control protocol between an automation client and the browser.
//!
//! Messages are JSON-RPC 2.0 objects, one per line, over a Unix stream
//! socket. The first request of a connection must be `session.hello` with
//! the session token. Every other request names a tab or acts on the tab
//! on screen.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// The version of this protocol. A client and a browser with different
/// versions refuse to talk.
pub const PROTOCOL_VERSION: u32 = 1;

/// The longest request line the browser reads.
pub const MAX_REQUEST_BYTES: usize = 1024 * 1024;

/// The longest response line a client reads: a full-page screenshot is
/// large.
pub const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
/// The most pictures a second of a video.
pub const MAX_VIDEO_FPS: u32 = 30;
/// The largest video sent to a client, in bytes: as base64 it fits in a
/// response.
pub const MAX_VIDEO_BYTES: usize = 40 * 1024 * 1024;

/// How long a call waits when it gives no timeout, in milliseconds.
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;

/// The longest timeout a call may ask for, in milliseconds.
pub const MAX_TIMEOUT_MS: u64 = 300_000;

/// The most characters `page.read` and `page.snapshot` return by default.
pub const DEFAULT_MAX_CHARS: usize = 100_000;

/// The most characters `page.read` and `page.snapshot` return at all.
pub const MAX_CHARS: usize = 2_000_000;
/// The farthest place in a page's text a client may go on from.
pub const MAX_OFFSET: usize = 100_000_000;
/// The longest schema of an extract.
pub const MAX_SCHEMA_BYTES: usize = 64 * 1024;

/// Why a call failed, as a stable name a program can act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The line was not JSON.
    ParseError,
    /// The JSON was not a request.
    InvalidRequest,
    /// The browser has no such method.
    UnknownMethod,
    /// A parameter is missing or has the wrong type or value.
    InvalidParams,
    /// The browser failed in a way the client cannot correct.
    Internal,
    /// The connection has not said `session.hello` with the right token.
    Unauthorized,
    /// The address is one an automation client may not open.
    ForbiddenAddress,
    /// No open tab has this id.
    NoSuchTab,
    /// No element matches the reference or selector.
    NoSuchElement,
    /// The element is hidden, disabled or covered.
    NotActionable,
    /// The condition did not come true in time.
    Timeout,
    /// The page did not load.
    NavigationFailed,
    /// The script threw, or its result is not JSON.
    ScriptError,
    /// The message or the result is larger than the protocol allows.
    TooLarge,
    /// The client and the browser speak different protocol versions.
    VersionMismatch,
    /// Another client has the browser for itself, or this one asked for
    /// that while others are connected.
    Busy,
}

impl ErrorKind {
    /// The JSON-RPC error code: the standard one where JSON-RPC defines
    /// it, otherwise a positive number of this protocol.
    pub fn code(self) -> i64 {
        match self {
            Self::ParseError => -32700,
            Self::InvalidRequest => -32600,
            Self::UnknownMethod => -32601,
            Self::InvalidParams => -32602,
            Self::Internal => -32603,
            Self::Unauthorized => 1,
            Self::ForbiddenAddress => 2,
            Self::NoSuchTab => 3,
            Self::NoSuchElement => 4,
            Self::NotActionable => 5,
            Self::Timeout => 6,
            Self::NavigationFailed => 7,
            Self::ScriptError => 8,
            Self::TooLarge => 9,
            Self::VersionMismatch => 10,
            Self::Busy => 11,
        }
    }

    /// The name on the wire, such as `no_such_tab`.
    pub fn name(self) -> &'static str {
        match self {
            Self::ParseError => "parse_error",
            Self::InvalidRequest => "invalid_request",
            Self::UnknownMethod => "unknown_method",
            Self::InvalidParams => "invalid_params",
            Self::Internal => "internal",
            Self::Unauthorized => "unauthorized",
            Self::ForbiddenAddress => "forbidden_address",
            Self::NoSuchTab => "no_such_tab",
            Self::NoSuchElement => "no_such_element",
            Self::NotActionable => "not_actionable",
            Self::Timeout => "timeout",
            Self::NavigationFailed => "navigation_failed",
            Self::ScriptError => "script_error",
            Self::TooLarge => "too_large",
            Self::VersionMismatch => "version_mismatch",
            Self::Busy => "busy",
        }
    }
}

/// A failed call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpcError {
    pub kind: ErrorKind,
    pub message: String,
}

impl RpcError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidParams, message)
    }

    /// The JSON-RPC `error` member.
    pub fn to_json(&self) -> Value {
        json!({
            "code": self.kind.code(),
            "message": self.message,
            "data": { "kind": self.kind.name() },
        })
    }

    /// Reads a JSON-RPC `error` member. An error without a known kind is
    /// an internal one.
    pub fn from_json(error: &Value) -> Self {
        let kind = error
            .pointer("/data/kind")
            .cloned()
            .and_then(|kind| serde_json::from_value(kind).ok())
            .unwrap_or(ErrorKind::Internal);
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("The browser reported an error without a message.");
        Self::new(kind, message)
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.kind.name())
    }
}

impl std::error::Error for RpcError {}

/// One request line.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub id: u64,
    pub method: String,
    pub params: Value,
}

impl Request {
    /// The request as one line, without the newline.
    pub fn to_line(&self) -> String {
        json!({
            "jsonrpc": "2.0",
            "id": self.id,
            "method": self.method,
            "params": self.params,
        })
        .to_string()
    }

    /// Reads one line. The error carries the id when the line had one, so
    /// the answer can name the request.
    pub fn parse(line: &str) -> Result<Self, (Option<u64>, RpcError)> {
        let value: Value = serde_json::from_str(line).map_err(|error| {
            (
                None,
                RpcError::new(
                    ErrorKind::ParseError,
                    format!("The request is not JSON: {error}"),
                ),
            )
        })?;
        let id = value.get("id").and_then(Value::as_u64);
        let invalid = |message: &str| {
            (
                id,
                RpcError::new(ErrorKind::InvalidRequest, message.to_owned()),
            )
        };
        let Some(id) = id else {
            return Err(invalid("The request needs a numeric `id`."));
        };
        let method = value
            .get("method")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("The request needs a `method`."))?;
        let params = match value.get("params") {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(Value::Object(params)) => Value::Object(params.clone()),
            Some(_) => return Err(invalid("`params` must be an object.")),
        };
        Ok(Self {
            id,
            method: method.to_owned(),
            params,
        })
    }
}

/// The response line for a result or an error, without the newline.
pub fn response_line(id: Option<u64>, outcome: &Result<Value, RpcError>) -> String {
    let mut message = Map::new();
    message.insert("jsonrpc".to_owned(), json!("2.0"));
    message.insert("id".to_owned(), json!(id));
    match outcome {
        Ok(result) => message.insert("result".to_owned(), result.clone()),
        Err(error) => message.insert("error".to_owned(), error.to_json()),
    };
    Value::Object(message).to_string()
}

/// Reads a response line: the id it answers and its outcome.
pub fn parse_response(line: &str) -> Result<(Option<u64>, Result<Value, RpcError>), String> {
    let value: Value =
        serde_json::from_str(line).map_err(|error| format!("The answer is not JSON: {error}"))?;
    let id = value.get("id").and_then(Value::as_u64);
    if let Some(error) = value.get("error") {
        return Ok((id, Err(RpcError::from_json(error))));
    }
    match value.get("result") {
        Some(result) => Ok((id, Ok(result.clone()))),
        None => Err("The answer has no result and no error.".to_owned()),
    }
}

/// An element of the page: a reference from the last snapshot, or a CSS
/// selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Reference(String),
    Selector(String),
    /// The link, button or field a person would call by this text.
    Text(String),
    /// A place in the page area, in CSS pixels from its top left corner.
    Point(u32, u32),
}

impl Target {
    /// `e12` is a reference; anything else is a selector. `ref=` and
    /// `css=` say which one is meant.
    pub fn parse(text: &str) -> Result<Self, RpcError> {
        let text = text.trim();
        if let Some(reference) = text.strip_prefix("ref=") {
            return if is_reference(reference) {
                Ok(Self::Reference(reference.to_owned()))
            } else {
                Err(RpcError::invalid(format!(
                    "“{reference}” is not an element reference. References look like e12."
                )))
            };
        }
        if let Some(selector) = text.strip_prefix("css=") {
            return Self::selector(selector);
        }
        if let Some(name) = text.strip_prefix("text=") {
            let name = name.trim();
            return if name.is_empty() || name.chars().count() > 200 {
                Err(RpcError::invalid(
                    "`text=` needs the name of a link, a button or a field, of at most 200 \
                     characters.",
                ))
            } else {
                Ok(Self::Text(name.to_owned()))
            };
        }
        if is_reference(text) {
            return Ok(Self::Reference(text.to_owned()));
        }
        // `120,340` is a place; no selector looks like that.
        if let Some((x, y)) = text.split_once(',')
            && let (Ok(x), Ok(y)) = (x.trim().parse::<u32>(), y.trim().parse::<u32>())
        {
            return Ok(Self::Point(x, y));
        }
        Self::selector(text)
    }

    fn selector(text: &str) -> Result<Self, RpcError> {
        if text.trim().is_empty() {
            return Err(RpcError::invalid(
                "The target is empty. Give an element reference or a CSS selector.",
            ));
        }
        Ok(Self::Selector(text.trim().to_owned()))
    }

    /// The target as the page scripts take it.
    pub fn to_json(&self) -> Value {
        match self {
            Self::Reference(reference) => json!({ "ref": reference }),
            Self::Selector(selector) => json!({ "selector": selector }),
            Self::Text(text) => json!({ "text": text }),
            Self::Point(x, y) => json!({ "x": x, "y": y }),
        }
    }
}

/// Whether `text` is an element reference: `e12`, or with the frames of
/// other sites it is in, `f1.e12` and `f1.f2.e12`.
fn is_reference(text: &str) -> bool {
    let number = |text: &str, letter: char| {
        text.strip_prefix(letter)
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut parts: Vec<&str> = text.split('.').collect();
    let element = parts.pop().unwrap_or("");
    number(element, 'e') && parts.len() <= 8 && parts.iter().all(|frame| number(frame, 'f'))
}

/// What `page.wait` waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    /// The page has finished loading.
    Load,
    /// An element matches the CSS selector.
    Selector(String),
    /// The page shows the text.
    Text(String),
    /// The script, an expression or a function, returns a true value.
    Script(String),
    /// The page has loaded and no request has been under way for a moment.
    NetworkIdle,
}

/// One of the five workspaces of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workspace {
    Main,
    Second,
    Third,
    Fourth,
    Fifth,
}

impl Workspace {
    pub fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Second => "second",
            Self::Third => "third",
            Self::Fourth => "fourth",
            Self::Fifth => "fifth",
        }
    }
}

/// How the browser answers the dialogs a page opens (`alert`, `confirm`,
/// `prompt`), since nobody may be there to answer them.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DialogPolicy {
    /// Answer OK instead of Cancel.
    pub accept: bool,
    /// What to type in a `prompt` that is accepted. Without it, the
    /// prompt's own default text.
    pub text: Option<String>,
}

/// The color scheme pages are told the person prefers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorScheme {
    Light,
    Dark,
    System,
}

/// A made-up answer for requests that match a pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MockRule {
    /// The address, with `*` for any run of characters.
    pub pattern: String,
    pub status: u16,
    pub content_type: String,
    pub body: String,
}

/// How the page's own requests to some addresses are changed before they
/// are sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RewriteRule {
    /// The address, with `*` for any run of characters.
    pub pattern: String,
    /// The method to send instead, in capitals, such as `PUT`.
    pub method: Option<String>,
    /// The body to send instead.
    pub body: Option<String>,
    /// Fields to set in the body; `null` removes a field.
    pub set: Vec<(String, Value)>,
}

/// The most fields one rewrite rule sets.
pub const MAX_REWRITE_FIELDS: usize = 100;

/// Reads `name=value`: the value as JSON when it is JSON, else as text.
fn rewrite_field(word: &str) -> Result<(String, Value), RpcError> {
    let (name, value) = word
        .split_once('=')
        .filter(|(name, _)| !name.trim().is_empty() && name.len() <= 256)
        .ok_or_else(|| {
            RpcError::invalid(format!(
                "“{}” is not a field. Write it as name=value; name=null removes the field.",
                word.escape_debug()
            ))
        })?;
    let value = serde_json::from_str(value).unwrap_or_else(|_| Value::String(value.to_owned()));
    Ok((name.trim().to_owned(), value))
}

/// A cookie to store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    /// The address the cookie belongs to: it gives the domain, and the
    /// path when none is given.
    pub url: String,
    pub name: String,
    pub value: String,
    pub path: Option<String>,
    pub secure: bool,
    pub http_only: bool,
    /// Seconds to live; without it the cookie lasts for the session.
    pub max_age: Option<u64>,
}

/// A cookie as a storage state holds it.
#[derive(Clone, PartialEq, Eq)]
pub struct StateCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    /// Seconds since 1970; without it the cookie lasts for the session.
    pub expires: Option<i64>,
}

// Never the value: a call is printed for the log and for errors.
impl std::fmt::Debug for StateCookie {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "StateCookie({} for {})", self.name, self.domain)
    }
}

/// What a site kept in its local storage and its IndexedDB databases.
#[derive(Clone, PartialEq, Eq)]
pub struct StateOrigin {
    /// Such as `https://example.org`.
    pub origin: String,
    pub local_storage: Vec<(String, String)>,
    /// What a tab of the site kept for its own session.
    pub session_storage: Vec<(String, String)>,
    /// The site's IndexedDB databases as the page script writes them:
    /// `name`, `version` and `stores`, each store with `name`,
    /// `key_path`, `auto_increment`, `indexes` and `records`.
    pub indexed_db: Vec<Value>,
    /// The site's caches: `name` and `entries`, each with `url`,
    /// `method`, `status`, `status_text`, `headers` and a base64 `body`.
    pub cache_storage: Vec<Value>,
    /// The site's service workers: `script_url` and `scope`.
    pub service_workers: Vec<Value>,
    /// For a frame of another site: the origin of the page it is in,
    /// whose site keeps the frame's storage apart.
    pub top_origin: Option<String>,
}

impl std::fmt::Debug for StateOrigin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "StateOrigin({}{}, {} items, {} databases, {} caches)",
            self.origin,
            self.top_origin
                .as_deref()
                .map(|top| format!(" in {top}"))
                .unwrap_or_default(),
            self.local_storage.len() + self.session_storage.len(),
            self.indexed_db.len(),
            self.cache_storage.len()
        )
    }
}

/// The version of the storage state format.
pub const STATE_VERSION: u64 = 1;
/// The most cookies and the most sites in a storage state.
pub const MAX_STATE_ENTRIES: usize = 5_000;
/// The most IndexedDB databases of one site in a storage state.
pub const MAX_STATE_DATABASES: usize = 100;

/// Reads a storage state: what `browser.state` saved.
fn parse_state(state: &Value) -> Result<(Vec<StateCookie>, Vec<StateOrigin>), RpcError> {
    let wrong = |what: &str| RpcError::invalid(format!("The storage state is not valid: {what}."));
    let state = state
        .as_object()
        .ok_or_else(|| wrong("`state` must be an object"))?;
    if state.get("version").and_then(Value::as_u64) != Some(STATE_VERSION) {
        return Err(wrong("its `version` is not 1"));
    }
    let list = |name: &str| match state.get(name) {
        None | Some(Value::Null) => Ok(&[][..]),
        Some(Value::Array(list)) if list.len() <= MAX_STATE_ENTRIES => Ok(list.as_slice()),
        Some(_) => Err(wrong(&format!(
            "`{name}` must be a list of at most {MAX_STATE_ENTRIES} entries"
        ))),
    };
    let text =
        |entry: &Value, name: &str| entry.get(name).and_then(Value::as_str).map(str::to_owned);
    let bad = |text: &str| text.chars().any(|c| c.is_control() || c == ';') || text.len() > 4096;
    let mut cookies = Vec::new();
    for entry in list("cookies")? {
        let (Some(name), Some(domain)) = (text(entry, "name"), text(entry, "domain")) else {
            return Err(wrong("a cookie needs a `name` and a `domain`"));
        };
        let value = text(entry, "value").unwrap_or_default();
        let path = text(entry, "path").unwrap_or_else(|| "/".to_owned());
        let host = domain.trim_start_matches('.');
        if name.is_empty()
            || name.contains('=')
            || bad(&name)
            || bad(&value)
            || bad(&path)
            || !path.starts_with('/')
            || host.is_empty()
            || url::Host::parse(host).is_err()
        {
            return Err(wrong(&format!(
                "the cookie “{}” cannot be stored",
                name.escape_debug()
            )));
        }
        cookies.push(StateCookie {
            name,
            value,
            domain,
            path,
            secure: entry.get("secure") == Some(&Value::Bool(true)),
            http_only: entry.get("http_only") == Some(&Value::Bool(true)),
            expires: entry.get("expires").and_then(Value::as_i64),
        });
    }
    let mut origins = Vec::new();
    for entry in list("origins")? {
        let origin = text(entry, "origin").ok_or_else(|| wrong("a site needs an `origin`"))?;
        let parsed = url::Url::parse(&origin)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
            .ok_or_else(|| {
                wrong(&format!(
                    "“{}” is not the origin of a site",
                    origin.escape_debug()
                ))
            })?;
        let items = |name: &str| match entry.get(name) {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Object(items)) => items
                .iter()
                .map(|(key, value)| {
                    value
                        .as_str()
                        .map(|value| (key.clone(), value.to_owned()))
                        .ok_or_else(|| wrong("storage holds text only"))
                })
                .collect::<Result<Vec<_>, _>>(),
            Some(_) => Err(wrong(&format!("`{name}` must be an object"))),
        };
        let databases = match entry.get("indexed_db") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(list)) if list.len() <= MAX_STATE_DATABASES => list.clone(),
            Some(_) => {
                return Err(wrong(&format!(
                    "`indexed_db` must be a list of at most {MAX_STATE_DATABASES} databases"
                )));
            }
        };
        for database in &databases {
            let named = database
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| name.len() <= 4096);
            let versioned = database
                .get("version")
                .and_then(Value::as_u64)
                .is_some_and(|version| version >= 1);
            let stores = database.get("stores").and_then(Value::as_array);
            let stores_named = stores.is_some_and(|stores| {
                stores.iter().all(|store| {
                    store.get("name").and_then(Value::as_str).is_some()
                        && store
                            .get("records")
                            .is_none_or(|records| records.is_array())
                        && store
                            .get("indexes")
                            .is_none_or(|indexes| indexes.is_array())
                })
            });
            if !(named && versioned && stores_named) {
                return Err(wrong(
                    "an IndexedDB database needs a `name`, a `version` of 1 or more and \
                     `stores` with a `name` each",
                ));
            }
        }
        let objects = |name: &str| -> Result<Vec<Value>, RpcError> {
            match entry.get(name) {
                None | Some(Value::Null) => Ok(Vec::new()),
                Some(Value::Array(list))
                    if list.len() <= MAX_STATE_DATABASES && list.iter().all(Value::is_object) =>
                {
                    Ok(list.clone())
                }
                Some(_) => Err(wrong(&format!(
                    "`{name}` must be a list of at most {MAX_STATE_DATABASES} objects"
                ))),
            }
        };
        let cache_storage = objects("cache_storage")?;
        if !cache_storage.iter().all(|cache| {
            cache.get("name").is_some_and(Value::is_string)
                && cache.get("entries").is_none_or(Value::is_array)
        }) {
            return Err(wrong("a cache needs a `name` and a list of `entries`"));
        }
        let service_workers = objects("service_workers")?;
        if !service_workers
            .iter()
            .all(|worker| worker.get("script_url").is_some_and(Value::is_string))
        {
            return Err(wrong("a service worker needs a `script_url`"));
        }
        let top_origin = match text(entry, "top_origin") {
            None => None,
            Some(top) => Some(
                url::Url::parse(&top)
                    .ok()
                    .filter(|url| {
                        matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
                    })
                    .map(|url| url.origin().ascii_serialization())
                    .ok_or_else(|| {
                        wrong(&format!(
                            "“{}” is not the origin of a site",
                            top.escape_debug()
                        ))
                    })?,
            ),
        };
        origins.push(StateOrigin {
            origin: parsed.origin().ascii_serialization(),
            local_storage: items("local_storage")?,
            session_storage: items("session_storage")?,
            indexed_db: databases,
            cache_storage,
            service_workers,
            top_origin,
        });
    }
    Ok((cookies, origins))
}

/// The longest text `page.type` types in one call, in characters.
pub const MAX_TYPED: usize = 10_000;
/// The most bytes `page.upload` gives a page in one call.
pub const MAX_UPLOAD_BYTES: u64 = 16 * 1024 * 1024;
/// The most patterns, mock rules or extra headers of one kind.
pub const MAX_RULES: usize = 100;
/// The longest body of a mock rule, in bytes.
pub const MAX_MOCK_BODY: usize = 256 * 1024;
/// The slowest and fastest throttling: latency in milliseconds and
/// kilobits per second.
pub const MAX_LATENCY_MS: u64 = 60_000;
pub const MAX_KBPS: u64 = 1_000_000;

/// Checks a header name and value: a name of token characters and a
/// value of one line.
pub fn valid_header(name: &str, value: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        && !value.chars().any(|c| c.is_control())
        && value.len() <= 4096
}

/// Turns a pattern with `*` wildcards into a regular expression of the
/// kind content filters and JavaScript both understand.
pub fn pattern_to_regex(pattern: &str) -> String {
    let mut regex = String::new();
    for c in pattern.chars() {
        match c {
            '*' => regex.push_str(".*"),
            '.' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '^' | '$' | '|' | '\\' | '/' => {
                regex.push('\\');
                regex.push(c);
            }
            _ => regex.push(c),
        }
    }
    regex
}

/// The largest viewport side `browser.emulate` accepts, in pixels.
pub const MAX_VIEWPORT: u64 = 8192;
/// The farthest `page.scroll` moves in one call, in pixels.
pub const MAX_SCROLL: i64 = 1_000_000;

/// What `page.read` returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Text,
    Html,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Text => "text",
            Self::Html => "html",
        }
    }
}

/// A request the browser understood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    Hello {
        token: String,
        client: String,
        protocol: u32,
        /// Be the only client: others are refused while this one is
        /// connected.
        exclusive: bool,
        /// The client context this connection works in: it sees and uses
        /// only the tabs of that context ([`crate::scope`]). None for the
        /// whole browser.
        context: Option<String>,
    },
    Info,
    Quit,
    TabsList,
    TabOpen {
        url: String,
        background: bool,
        workspace: Option<Workspace>,
        timeout_ms: u64,
    },
    /// Shows a workspace, or with no name says which one is shown.
    WorkspaceShow {
        workspace: Option<Workspace>,
    },
    Stop {
        tab: Option<String>,
    },
    /// Lists the downloads; with `cancel`, stops those under way first.
    Downloads {
        cancel: bool,
        /// Save the next downloads to this directory instead; an empty
        /// text means the download directory again.
        to: Option<String>,
    },
    /// Lists the permission requests of sites and how they were answered;
    /// `allow` and `deny` set how the next ones are.
    Permissions {
        allow: Option<Vec<String>>,
        deny: Option<Vec<String>>,
        clear: bool,
        /// Whether the next requests wait for `answer` instead of being
        /// answered by the rule.
        hold: Option<bool>,
        /// Allow (true) or deny the request that waits longest.
        answer: Option<bool>,
    },
    TabSelect {
        tab: String,
    },
    TabClose {
        tab: String,
    },
    Navigate {
        tab: Option<String>,
        url: String,
        timeout_ms: u64,
    },
    Back {
        tab: Option<String>,
        timeout_ms: u64,
    },
    Forward {
        tab: Option<String>,
        timeout_ms: u64,
    },
    Reload {
        tab: Option<String>,
        timeout_ms: u64,
    },
    Wait {
        tab: Option<String>,
        condition: Condition,
        timeout_ms: u64,
    },
    Snapshot {
        tab: Option<String>,
        max_chars: usize,
        /// Where to go on from: the `next_offset` of the answer before.
        offset: usize,
    },
    Read {
        tab: Option<String>,
        format: Format,
        max_chars: usize,
        offset: usize,
        /// Only the main content: without navigation, sidebars and footers.
        main: bool,
    },
    /// Values of the page, named and typed by a JSON schema.
    Extract {
        tab: Option<String>,
        schema: Value,
    },
    Evaluate {
        tab: Option<String>,
        script: String,
        /// Run apart from the page's own scripts: the document is shared,
        /// the JavaScript objects are not.
        isolated: bool,
        timeout_ms: u64,
    },
    Click {
        tab: Option<String>,
        target: Target,
        double: bool,
    },
    Hover {
        tab: Option<String>,
        target: Target,
    },
    /// Types text key by key into an element, or where the focus is.
    Type {
        tab: Option<String>,
        target: Option<Target>,
        text: String,
    },
    Drag {
        tab: Option<String>,
        from: Target,
        to: Target,
    },
    /// Fills several fields in one call: text, lists and check boxes.
    FillForm {
        tab: Option<String>,
        fields: Vec<(Target, String)>,
    },
    /// Gives files of the upload folder to a file field.
    Upload {
        tab: Option<String>,
        target: Target,
        files: Vec<String>,
    },
    Scroll {
        tab: Option<String>,
        target: Option<Target>,
        dx: i64,
        dy: i64,
    },
    Fill {
        tab: Option<String>,
        target: Target,
        value: String,
    },
    SelectOption {
        tab: Option<String>,
        target: Target,
        value: String,
    },
    Press {
        tab: Option<String>,
        key: String,
        target: Option<Target>,
    },
    Screenshot {
        tab: Option<String>,
        full_page: bool,
        /// Only this element.
        target: Option<Target>,
        format: ImageFormat,
        /// From 1 to 100, for JPEG and WebP.
        quality: u8,
    },
    /// Measures how the page loaded; with `reload`, loads it again first.
    Performance {
        tab: Option<String>,
        reload: bool,
        /// Start a recording of what the page does (true), or end it and
        /// report (false). Without it, how the page loaded.
        record: Option<bool>,
        timeout_ms: u64,
    },
    /// The memory of the browser and its helper processes.
    Memory,
    /// Checks the page for common accessibility problems.
    Audit {
        tab: Option<String>,
    },
    /// Starts or stops recording the session: each call with a picture
    /// of the page after it.
    Trace {
        start: bool,
    },
    Pdf {
        tab: Option<String>,
    },
    Console {
        tab: Option<String>,
        clear: bool,
    },
    Network {
        tab: Option<String>,
        clear: bool,
        /// Include the request and response headers.
        headers: bool,
        /// Include the values of the headers that sign the person in.
        values: bool,
        /// Include what the page sent with its own requests.
        bodies: bool,
        /// Include the time each request spent in each phase.
        timing: bool,
    },
    /// The body of one response of the network list.
    Body {
        tab: Option<String>,
        id: u64,
    },
    /// Requests whose address matches a pattern are not made. An empty
    /// list ends the blocking.
    Block {
        patterns: Vec<String>,
    },
    Offline {
        offline: bool,
    },
    /// Answers the page's own requests (fetch and XMLHttpRequest) that
    /// match a pattern without asking the network. Without a rule, the
    /// rules are listed; `clear` removes them.
    Mock {
        rule: Option<MockRule>,
        clear: bool,
    },
    /// Sends requests that match a pattern to another address instead.
    /// Without a rule, lists the rules.
    Redirect {
        /// The pattern and the address to ask instead.
        rule: Option<(String, String)>,
        clear: bool,
    },
    /// Starts a video of a tab, or stops it and returns it.
    Video {
        start: bool,
        /// Pictures a second, from 1 to `MAX_VIDEO_FPS`.
        fps: Option<u32>,
        tab: Option<String>,
    },
    /// Changes the method or the body of the page's own requests to some
    /// addresses. Without a rule, lists the rules.
    Rewrite {
        rule: Option<RewriteRule>,
        clear: bool,
    },
    /// Headers added to the client's own navigations and to the page's
    /// fetch and XMLHttpRequest calls. `None` lists them.
    ExtraHeaders {
        headers: Option<Vec<(String, String)>>,
    },
    /// Slows the network down. Zero for both ends it.
    Throttle {
        latency_ms: u64,
        kbps: u64,
    },
    CookiesList {
        url: Option<String>,
        /// Include the cookies' values. Without it, only their length:
        /// a value often signs the person in.
        values: bool,
    },
    CookieSet {
        cookie: Cookie,
    },
    CookieDelete {
        name: String,
        url: Option<String>,
    },
    CookiesClear,
    /// The cookies and the storage of the sites, to load
    /// again later.
    StateSave,
    /// Stores the cookies of a saved state, and gives its sites their
    /// local storage when they are next opened.
    StateLoad {
        cookies: Vec<StateCookie>,
        origins: Vec<StateOrigin>,
    },
    /// Lists the dialogs pages opened, and sets how the next ones are
    /// answered when `policy` is given.
    Dialogs {
        policy: Option<DialogPolicy>,
        clear: bool,
        /// Whether the next dialogs wait for `answer` instead of being
        /// answered by the policy.
        hold: Option<bool>,
        /// The answer to the dialog that waits longest: OK or Cancel, and
        /// the text of a prompt.
        answer: Option<(bool, Option<String>)>,
    },
    Emulate {
        width: Option<u32>,
        height: Option<u32>,
        user_agent: Option<String>,
        color_scheme: Option<ColorScheme>,
        /// The device pixel ratio pages are told, times 100.
        scale_percent: Option<u32>,
        touch: Option<bool>,
        reduced_motion: Option<bool>,
        /// The place pages are told the device is at; `Some(None)` ends it.
        geolocation: Option<Option<(String, String)>>,
        /// The languages pages are told the person prefers; an empty
        /// list restores the system's.
        languages: Option<Vec<String>>,
    },
}

/// The file format of a screenshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
}

impl ImageFormat {
    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Webp => "webp",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
}

/// Reads the parameters of a call.
struct Params<'a>(&'a Map<String, Value>);

impl Params<'_> {
    fn text(&self, name: &str) -> Result<Option<String>, RpcError> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(RpcError::invalid(format!("`{name}` must be a string."))),
        }
    }

    fn required(&self, name: &str) -> Result<String, RpcError> {
        self.text(name)?
            .ok_or_else(|| RpcError::invalid(format!("`{name}` is required.")))
    }

    fn flag(&self, name: &str) -> Result<bool, RpcError> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(false),
            Some(Value::Bool(flag)) => Ok(*flag),
            Some(_) => Err(RpcError::invalid(format!(
                "`{name}` must be true or false."
            ))),
        }
    }

    fn number(&self, name: &str, default: u64, max: u64) -> Result<u64, RpcError> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => match value.as_u64() {
                Some(number) if (1..=max).contains(&number) => Ok(number),
                _ => Err(RpcError::invalid(format!(
                    "`{name}` must be a whole number from 1 to {max}."
                ))),
            },
        }
    }

    /// A whole number that may be negative, 0 when absent.
    fn signed(&self, name: &str, limit: i64) -> Result<i64, RpcError> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(0),
            Some(value) => match value.as_i64() {
                Some(number) if (-limit..=limit).contains(&number) => Ok(number),
                _ => Err(RpcError::invalid(format!(
                    "`{name}` must be a whole number from -{limit} to {limit}."
                ))),
            },
        }
    }

    fn optional_flag(&self, name: &str) -> Result<Option<bool>, RpcError> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(_) => self.flag(name).map(Some),
        }
    }

    fn side(&self, name: &str) -> Result<Option<u32>, RpcError> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(_) => self
                .number(name, 1, MAX_VIEWPORT)
                .map(|number| Some(number as u32)),
        }
    }

    fn workspace(&self) -> Result<Option<Workspace>, RpcError> {
        match self.text("workspace")?.as_deref() {
            None => Ok(None),
            Some("main") => Ok(Some(Workspace::Main)),
            Some("second") => Ok(Some(Workspace::Second)),
            Some("third") => Ok(Some(Workspace::Third)),
            Some("fourth") => Ok(Some(Workspace::Fourth)),
            Some("fifth") => Ok(Some(Workspace::Fifth)),
            Some(other) => Err(RpcError::invalid(format!(
                "`workspace` must be main, second, third, fourth or fifth, not “{other}”."
            ))),
        }
    }

    /// A number that may be zero, 0 when absent.
    fn amount(&self, name: &str, max: u64) -> Result<u64, RpcError> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(0),
            Some(value) => match value.as_u64() {
                Some(number) if number <= max => Ok(number),
                _ => Err(RpcError::invalid(format!(
                    "`{name}` must be a whole number from 0 to {max}."
                ))),
            },
        }
    }

    /// A list of texts, or one text.
    fn texts(&self, name: &str) -> Result<Option<Vec<String>>, RpcError> {
        let wrong = || RpcError::invalid(format!("`{name}` must be a list of texts."));
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(one)) => Ok(Some(vec![one.clone()])),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| item.as_str().map(str::to_owned).ok_or_else(wrong))
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Some(_) => Err(wrong()),
        }
    }

    /// The fields of `page.fill_form`, in either of two shapes: a flat
    /// list of target, value, target, value, or a list of objects with a
    /// target and a value, the shape other MCP servers use
    /// (`[{"target": "#name", "value": "Ada"}]`). An object may name its
    /// target `target`, `ref` or `selector`, and its value may be a text,
    /// a number or true or false.
    fn form_fields(&self) -> Result<Vec<(Target, String)>, RpcError> {
        let wrong = || {
            RpcError::invalid(
                "`fields` is a list of pairs: a target, then its value, for each field, \
                 or a list of objects such as {\"target\": \"#name\", \"value\": \"Ada\"}.",
            )
        };
        let Some(Value::Array(items)) = self.0.get("fields") else {
            return Err(wrong());
        };
        let pairs: Vec<(String, String)> = if items.iter().all(Value::is_object) {
            items
                .iter()
                .map(|item| {
                    let target = ["target", "ref", "selector"]
                        .iter()
                        .find_map(|key| item.get(*key).and_then(Value::as_str))
                        .ok_or_else(wrong)?;
                    let value = match item.get("value") {
                        Some(Value::String(text)) => text.clone(),
                        Some(Value::Bool(on)) => on.to_string(),
                        Some(Value::Number(number)) => number.to_string(),
                        _ => return Err(wrong()),
                    };
                    Ok((target.to_owned(), value))
                })
                .collect::<Result<_, RpcError>>()?
        } else {
            let words = self.texts("fields")?.unwrap_or_default();
            if words.len() % 2 != 0 {
                return Err(wrong());
            }
            words
                .chunks(2)
                .map(|pair| (pair[0].clone(), pair[1].clone()))
                .collect()
        };
        if pairs.is_empty() || pairs.len() > MAX_RULES {
            return Err(wrong());
        }
        pairs
            .into_iter()
            .map(|(target, value)| Ok((Target::parse(&target)?, value)))
            .collect()
    }

    fn pattern(&self, name: &str) -> Result<String, RpcError> {
        let pattern = self.required(name)?;
        if pattern.trim().is_empty() || pattern.len() > 2048 {
            return Err(RpcError::invalid(format!(
                "`{name}` must be an address pattern such as https://example.org/api/*."
            )));
        }
        Ok(pattern)
    }

    /// An `http:` or `https:` address, when one is given.
    fn optional_address(&self, name: &str) -> Result<Option<String>, RpcError> {
        self.text(name)?
            .map(|url| allowed_address(&url))
            .transpose()
    }

    fn timeout(&self) -> Result<u64, RpcError> {
        self.number("timeout_ms", DEFAULT_TIMEOUT_MS, MAX_TIMEOUT_MS)
    }

    fn max_chars(&self) -> Result<usize, RpcError> {
        self.number("max_chars", DEFAULT_MAX_CHARS as u64, MAX_CHARS as u64)
            .map(|number| number as usize)
    }

    fn offset(&self) -> Result<usize, RpcError> {
        self.amount("offset", MAX_OFFSET as u64)
            .map(|number| number as usize)
    }

    /// A JSON schema, as an object or as the text of one.
    fn schema(&self) -> Result<Value, RpcError> {
        let schema = match self.0.get("schema") {
            Some(Value::String(text)) => serde_json::from_str(text)
                .map_err(|error| RpcError::invalid(format!("`schema` is not JSON: {error}.")))?,
            Some(other) => other.clone(),
            None => Value::Null,
        };
        if !schema.is_object() {
            return Err(RpcError::invalid(
                "`schema` is required: a JSON schema object, or its text.",
            ));
        }
        if schema.to_string().len() > MAX_SCHEMA_BYTES {
            return Err(RpcError::invalid(format!(
                "`schema` is longer than {MAX_SCHEMA_BYTES} bytes."
            )));
        }
        Ok(schema)
    }

    fn tab(&self) -> Result<Option<String>, RpcError> {
        self.text("tab")
    }

    fn target(&self) -> Result<Target, RpcError> {
        Target::parse(&self.required("target")?)
    }

    fn address(&self) -> Result<String, RpcError> {
        allowed_address(&self.required("url")?)
    }
}

impl Call {
    /// Reads a request. Unknown parameters are ignored, so an older
    /// browser accepts a newer client's optional ones.
    pub fn parse(method: &str, params: &Value) -> Result<Self, RpcError> {
        let empty = Map::new();
        let p = Params(params.as_object().unwrap_or(&empty));
        Ok(match method {
            "session.hello" => Self::Hello {
                token: p.required("token")?,
                client: p.text("client")?.unwrap_or_else(|| "unnamed".to_owned()),
                protocol: p.number("protocol", u64::from(PROTOCOL_VERSION), u64::from(u32::MAX))?
                    as u32,
                exclusive: p.flag("exclusive")?,
                context: match p.text("context")? {
                    Some(name) if !crate::scope::valid_name(&name) => {
                        return Err(RpcError::invalid(
                            "`context` takes a name of 1 to 32 letters, digits, - and _.",
                        ));
                    }
                    context => context,
                },
            },
            "browser.info" => Self::Info,
            "browser.quit" => Self::Quit,
            "tabs.list" => Self::TabsList,
            "tabs.open" => Self::TabOpen {
                url: p.address()?,
                background: p.flag("background")?,
                workspace: p.workspace()?,
                timeout_ms: p.timeout()?,
            },
            "browser.workspace" => Self::WorkspaceShow {
                workspace: p.workspace()?,
            },
            "page.stop" => Self::Stop { tab: p.tab()? },
            "browser.downloads" => Self::Downloads {
                cancel: p.flag("cancel")?,
                to: match p.text("to")? {
                    Some(to) if !to.is_empty() && !to.starts_with('/') => {
                        return Err(RpcError::invalid(
                            "`to` must be the whole path of a directory, starting with /.",
                        ));
                    }
                    to => to,
                },
            },
            "browser.permissions" => Self::Permissions {
                allow: p.texts("allow")?.map(permission_kinds).transpose()?,
                deny: p.texts("deny")?.map(permission_kinds).transpose()?,
                clear: p.flag("clear")?,
                hold: p.optional_flag("hold")?,
                answer: match p.text("answer")?.as_deref() {
                    None => None,
                    Some("allow") => Some(true),
                    Some("deny") => Some(false),
                    Some(other) => {
                        return Err(RpcError::invalid(format!(
                            "`answer` must be allow or deny, not “{other}”."
                        )));
                    }
                },
            },
            "tabs.select" => Self::TabSelect {
                tab: p.required("tab")?,
            },
            "tabs.close" => Self::TabClose {
                tab: p.required("tab")?,
            },
            "page.navigate" => Self::Navigate {
                tab: p.tab()?,
                url: p.address()?,
                timeout_ms: p.timeout()?,
            },
            "page.back" => Self::Back {
                tab: p.tab()?,
                timeout_ms: p.timeout()?,
            },
            "page.forward" => Self::Forward {
                tab: p.tab()?,
                timeout_ms: p.timeout()?,
            },
            "page.reload" => Self::Reload {
                tab: p.tab()?,
                timeout_ms: p.timeout()?,
            },
            "page.wait" => {
                let given = [
                    p.text("selector")?.map(Condition::Selector),
                    p.text("text")?.map(Condition::Text),
                    p.text("script")?.map(Condition::Script),
                    p.flag("network_idle")?.then_some(Condition::NetworkIdle),
                ];
                let mut given = given.into_iter().flatten();
                let condition = match (given.next(), given.next()) {
                    (_, Some(_)) => {
                        return Err(RpcError::invalid(
                            "Give one of `selector`, `text`, `script` and `network_idle`, not more.",
                        ));
                    }
                    (None, _) => Condition::Load,
                    (
                        Some(
                            Condition::Selector(value)
                            | Condition::Text(value)
                            | Condition::Script(value),
                        ),
                        _,
                    ) if value.trim().is_empty() => {
                        return Err(RpcError::invalid(
                            "`selector`, `text` and `script` must not be empty.",
                        ));
                    }
                    (Some(condition), _) => condition,
                };
                Self::Wait {
                    tab: p.tab()?,
                    condition,
                    timeout_ms: p.timeout()?,
                }
            }
            "page.snapshot" => Self::Snapshot {
                tab: p.tab()?,
                max_chars: p.max_chars()?,
                offset: p.offset()?,
            },
            "page.extract" => Self::Extract {
                tab: p.tab()?,
                schema: p.schema()?,
            },
            "page.read" => Self::Read {
                tab: p.tab()?,
                format: match p.text("format")?.as_deref() {
                    None | Some("markdown") => Format::Markdown,
                    Some("text") => Format::Text,
                    Some("html") => Format::Html,
                    Some(other) => {
                        return Err(RpcError::invalid(format!(
                            "`format` must be markdown, text or html, not “{other}”."
                        )));
                    }
                },
                max_chars: p.max_chars()?,
                offset: p.offset()?,
                main: p.flag("main")?,
            },
            "page.evaluate" => {
                let script = p.required("script")?;
                if script.trim().is_empty() {
                    return Err(RpcError::invalid("`script` must not be empty."));
                }
                Self::Evaluate {
                    tab: p.tab()?,
                    script,
                    isolated: p.flag("isolated")?,
                    timeout_ms: p.timeout()?,
                }
            }
            "page.click" => Self::Click {
                tab: p.tab()?,
                target: p.target()?,
                double: p.flag("double")?,
            },
            "page.hover" => Self::Hover {
                tab: p.tab()?,
                target: p.target()?,
            },
            "page.type" => {
                let text = p.required("text")?;
                if text.is_empty() || text.chars().count() > MAX_TYPED {
                    return Err(RpcError::invalid(format!(
                        "`text` must have from 1 to {MAX_TYPED} characters."
                    )));
                }
                Self::Type {
                    tab: p.tab()?,
                    target: p
                        .text("target")?
                        .map(|target| Target::parse(&target))
                        .transpose()?,
                    text,
                }
            }
            "page.drag" => Self::Drag {
                tab: p.tab()?,
                from: Target::parse(&p.required("from")?)?,
                to: Target::parse(&p.required("to")?)?,
            },
            "page.fill_form" => Self::FillForm {
                fields: p.form_fields()?,
                tab: p.tab()?,
            },
            "page.upload" => {
                let files = p.texts("files")?.unwrap_or_default();
                if files.is_empty() || files.len() > 20 || files.iter().any(String::is_empty) {
                    return Err(RpcError::invalid("`files` takes from 1 to 20 file paths."));
                }
                Self::Upload {
                    tab: p.tab()?,
                    target: p.target()?,
                    files,
                }
            }
            "page.scroll" => {
                let target = p
                    .text("target")?
                    .map(|target| Target::parse(&target))
                    .transpose()?;
                let (dx, dy) = (p.signed("dx", MAX_SCROLL)?, p.signed("dy", MAX_SCROLL)?);
                if target.is_none() && dx == 0 && dy == 0 {
                    return Err(RpcError::invalid(
                        "Give `target` to bring an element into view, or `dx` and `dy` in pixels.",
                    ));
                }
                Self::Scroll {
                    tab: p.tab()?,
                    target,
                    dx,
                    dy,
                }
            }
            "page.fill" => Self::Fill {
                tab: p.tab()?,
                target: p.target()?,
                value: p.required("value")?,
            },
            "page.select_option" => Self::SelectOption {
                tab: p.tab()?,
                target: p.target()?,
                value: p.required("value")?,
            },
            "page.press" => {
                let key = p.required("key")?;
                if key.is_empty() {
                    return Err(RpcError::invalid("`key` must not be empty."));
                }
                Self::Press {
                    tab: p.tab()?,
                    key,
                    target: p
                        .text("target")?
                        .map(|target| Target::parse(&target))
                        .transpose()?,
                }
            }
            "page.screenshot" => {
                let target = p
                    .text("target")?
                    .map(|target| Target::parse(&target))
                    .transpose()?;
                let full_page = p.flag("full_page")?;
                if target.is_some() && full_page {
                    return Err(RpcError::invalid("Give `target` or `full_page`, not both."));
                }
                Self::Screenshot {
                    tab: p.tab()?,
                    full_page,
                    target,
                    format: match p.text("format")?.as_deref() {
                        None | Some("png") => ImageFormat::Png,
                        Some("jpeg" | "jpg") => ImageFormat::Jpeg,
                        Some("webp") => ImageFormat::Webp,
                        Some(other) => {
                            return Err(RpcError::invalid(format!(
                                "`format` must be png, jpeg or webp, not “{other}”."
                            )));
                        }
                    },
                    quality: p.number("quality", 85, 100)? as u8,
                }
            }
            "page.performance" => Self::Performance {
                tab: p.tab()?,
                reload: p.flag("reload")?,
                record: match p.text("record")?.as_deref() {
                    None => None,
                    Some("start") => Some(true),
                    Some("stop") => Some(false),
                    Some(_) => return Err(RpcError::invalid("`record` must be start or stop.")),
                },
                timeout_ms: p.timeout()?,
            },
            "browser.memory" => Self::Memory,
            "page.audit" => Self::Audit { tab: p.tab()? },
            "browser.trace" => Self::Trace {
                start: match p.text("action")?.as_deref() {
                    Some("start") => true,
                    Some("stop") => false,
                    _ => return Err(RpcError::invalid("`action` must be start or stop.")),
                },
            },
            "page.pdf" => Self::Pdf { tab: p.tab()? },
            "page.video" => {
                let start = match p.text("action")?.as_deref() {
                    Some("start") => true,
                    Some("stop") => false,
                    _ => return Err(RpcError::invalid("`action` must be start or stop.")),
                };
                let fps = match p.0.get("fps") {
                    None | Some(Value::Null) => None,
                    Some(value) => Some(
                        value
                            .as_u64()
                            .filter(|fps| (1..=u64::from(MAX_VIDEO_FPS)).contains(fps))
                            .ok_or_else(|| {
                                RpcError::invalid(format!(
                                    "`fps` must be a whole number from 1 to {MAX_VIDEO_FPS}."
                                ))
                            })? as u32,
                    ),
                };
                if !start && fps.is_some() {
                    return Err(RpcError::invalid("`fps` is given when the video starts."));
                }
                Self::Video {
                    start,
                    fps,
                    tab: p.tab()?,
                }
            }
            "page.console" => Self::Console {
                tab: p.tab()?,
                clear: p.flag("clear")?,
            },
            "page.network" => Self::Network {
                tab: p.tab()?,
                clear: p.flag("clear")?,
                headers: p.flag("headers")?,
                values: p.flag("values")?,
                bodies: p.flag("bodies")?,
                timing: p.flag("timing")?,
            },
            "page.body" => Self::Body {
                tab: p.tab()?,
                id: p.0.get("id").and_then(Value::as_u64).ok_or_else(|| {
                    RpcError::invalid(
                        "`id` is required: the number of a request in the network list.",
                    )
                })?,
            },
            "network.block" => {
                let patterns = p.texts("patterns")?.unwrap_or_default();
                if patterns.len() > MAX_RULES
                    || patterns
                        .iter()
                        .any(|pattern| pattern.trim().is_empty() || pattern.len() > 2048)
                {
                    return Err(RpcError::invalid(format!(
                        "`patterns` takes at most {MAX_RULES} address patterns, none of them empty."
                    )));
                }
                Self::Block { patterns }
            }
            "network.offline" => Self::Offline {
                offline: p
                    .optional_flag("offline")?
                    .ok_or_else(|| RpcError::invalid("`offline` is required: true or false."))?,
            },
            "network.mock" => {
                let clear = p.flag("clear")?;
                let rule = match p.text("pattern")? {
                    None => None,
                    Some(_) => {
                        let body = p.text("body")?.unwrap_or_default();
                        if body.len() > MAX_MOCK_BODY {
                            return Err(RpcError::invalid(format!(
                                "`body` may have at most {MAX_MOCK_BODY} bytes."
                            )));
                        }
                        let status = p.number("status", 200, 599)?;
                        if status < 200 {
                            return Err(RpcError::invalid("`status` must be from 200 to 599."));
                        }
                        let content_type = p
                            .text("content_type")?
                            .unwrap_or_else(|| "application/json".to_owned());
                        if !valid_header("content-type", &content_type) {
                            return Err(RpcError::invalid("`content_type` must be one line."));
                        }
                        Some(MockRule {
                            pattern: p.pattern("pattern")?,
                            status: status as u16,
                            content_type,
                            body,
                        })
                    }
                };
                if clear && rule.is_some() {
                    return Err(RpcError::invalid("Give a rule or `clear`, not both."));
                }
                Self::Mock { rule, clear }
            }
            "network.redirect" => {
                let clear = p.flag("clear")?;
                let rule = match p.text("pattern")? {
                    None => None,
                    Some(_) => {
                        let to = allowed_address(&p.required("to")?)?;
                        if !to.starts_with("http") {
                            return Err(RpcError::new(
                                ErrorKind::ForbiddenAddress,
                                "Requests are sent on to web addresses only.",
                            ));
                        }
                        Some((p.pattern("pattern")?, to))
                    }
                };
                if clear && rule.is_some() {
                    return Err(RpcError::invalid("Give a rule or `clear`, not both."));
                }
                Self::Redirect { rule, clear }
            }
            "network.rewrite" => {
                let clear = p.flag("clear")?;
                let rule = match p.text("pattern")? {
                    None => None,
                    Some(_) => {
                        let method = match p.text("method")? {
                            None => None,
                            Some(method) => {
                                let method = method.trim().to_ascii_uppercase();
                                let token = !method.is_empty()
                                    && method.len() <= 20
                                    && method.bytes().all(|byte| byte.is_ascii_alphabetic());
                                // Methods that scripts may not send.
                                if !token
                                    || ["CONNECT", "TRACE", "TRACK"].contains(&method.as_str())
                                {
                                    return Err(RpcError::invalid(format!(
                                        "“{}” is not a method a page may send.",
                                        method.escape_debug()
                                    )));
                                }
                                Some(method)
                            }
                        };
                        let body = p.text("body")?;
                        if body.as_ref().is_some_and(|body| body.len() > MAX_MOCK_BODY) {
                            return Err(RpcError::invalid(format!(
                                "The body may have at most {MAX_MOCK_BODY} bytes."
                            )));
                        }
                        let set = p
                            .texts("set")?
                            .unwrap_or_default()
                            .iter()
                            .map(|word| rewrite_field(word))
                            .collect::<Result<Vec<_>, _>>()?;
                        if set.len() > MAX_REWRITE_FIELDS {
                            return Err(RpcError::invalid(format!(
                                "A rule sets at most {MAX_REWRITE_FIELDS} fields."
                            )));
                        }
                        if body.is_some() && !set.is_empty() {
                            return Err(RpcError::invalid(
                                "Give a `body` or fields to `set`, not both.",
                            ));
                        }
                        if method.is_none() && body.is_none() && set.is_empty() {
                            return Err(RpcError::invalid(
                                "A rule changes something: give a `method`, a `body` or \
                                 fields to `set`.",
                            ));
                        }
                        Some(RewriteRule {
                            pattern: p.pattern("pattern")?,
                            method,
                            body,
                            set,
                        })
                    }
                };
                if clear && rule.is_some() {
                    return Err(RpcError::invalid("Give a rule or `clear`, not both."));
                }
                Self::Rewrite { rule, clear }
            }
            "network.headers" => {
                let headers = match (p.texts("headers")?, p.flag("clear")?) {
                    (Some(_), true) => {
                        return Err(RpcError::invalid("Give `headers` or `clear`, not both."));
                    }
                    (None, true) => Some(Vec::new()),
                    (None, false) => None,
                    (Some(lines), false) => {
                        let mut headers = Vec::new();
                        for line in lines {
                            let parsed = line
                                .split_once(':')
                                .map(|(name, value)| {
                                    (name.trim().to_owned(), value.trim().to_owned())
                                })
                                .filter(|(name, value)| valid_header(name, value));
                            let Some(header) = parsed else {
                                return Err(RpcError::invalid(format!(
                                    "“{line}” is not a header. Write it as Name: value."
                                )));
                            };
                            headers.push(header);
                        }
                        if headers.len() > MAX_RULES {
                            return Err(RpcError::invalid(format!(
                                "At most {MAX_RULES} headers can be set."
                            )));
                        }
                        Some(headers)
                    }
                };
                Self::ExtraHeaders { headers }
            }
            "network.throttle" => Self::Throttle {
                latency_ms: p.amount("latency_ms", MAX_LATENCY_MS)?,
                kbps: p.amount("kbps", MAX_KBPS)?,
            },
            "cookies.list" => Self::CookiesList {
                url: p.optional_address("url")?,
                values: p.flag("values")?,
            },
            "cookies.set" => {
                let name = p.required("name")?;
                let value = p.text("value")?.unwrap_or_default();
                let bad = |text: &str| {
                    text.chars().any(|c| c.is_control() || c == ';') || text.len() > 4096
                };
                if name.is_empty() || name.contains('=') || bad(&name) || bad(&value) {
                    return Err(RpcError::invalid(
                        "A cookie needs a `name` without = or ;, and a `value` of one line without ;.",
                    ));
                }
                let path = p.text("path")?;
                if path
                    .as_deref()
                    .is_some_and(|path| !path.starts_with('/') || bad(path))
                {
                    return Err(RpcError::invalid("`path` must start with /."));
                }
                let max_age = match p.amount("max_age", 400 * 24 * 3600)? {
                    0 => None,
                    seconds => Some(seconds),
                };
                Self::CookieSet {
                    cookie: Cookie {
                        url: p.address()?,
                        name,
                        value,
                        path,
                        secure: p.flag("secure")?,
                        http_only: p.flag("http_only")?,
                        max_age,
                    },
                }
            }
            "cookies.delete" => Self::CookieDelete {
                name: p.required("name")?,
                url: p.optional_address("url")?,
            },
            "cookies.clear" => Self::CookiesClear,
            "browser.state" => match p.text("action")?.as_deref() {
                Some("save") => Self::StateSave,
                Some("load") => {
                    let (cookies, origins) = parse_state(p.0.get("state").unwrap_or(&Value::Null))?;
                    Self::StateLoad { cookies, origins }
                }
                _ => return Err(RpcError::invalid("`action` must be save or load.")),
            },
            "browser.dialogs" => {
                let (accept, text) = (p.optional_flag("accept")?, p.text("text")?);
                let answer = match p.text("answer")?.as_deref() {
                    None => None,
                    Some(word @ ("accept" | "dismiss")) => {
                        if accept.is_some() {
                            return Err(RpcError::invalid(
                                "Give `answer` for the dialog that waits, or `accept` for the \
                                 next ones, not both.",
                            ));
                        }
                        if word == "dismiss" && text.is_some() {
                            return Err(RpcError::invalid(
                                "`text` answers a prompt that is accepted.",
                            ));
                        }
                        Some((word == "accept", text.clone()))
                    }
                    Some(other) => {
                        return Err(RpcError::invalid(format!(
                            "`answer` must be accept or dismiss, not “{other}”."
                        )));
                    }
                };
                let text = if answer.is_some() { None } else { text };
                let policy = match (accept, text) {
                    (None, None) => None,
                    (None | Some(false), Some(_)) => {
                        return Err(RpcError::invalid(
                            "`text` answers a prompt that is accepted: give `accept` true with it.",
                        ));
                    }
                    (Some(accept), text) => Some(DialogPolicy { accept, text }),
                };
                Self::Dialogs {
                    policy,
                    clear: p.flag("clear")?,
                    hold: p.optional_flag("hold")?,
                    answer,
                }
            }
            "browser.emulate" => {
                let color_scheme = match p.text("color_scheme")?.as_deref() {
                    None => None,
                    Some("light") => Some(ColorScheme::Light),
                    Some("dark") => Some(ColorScheme::Dark),
                    Some("system") => Some(ColorScheme::System),
                    Some(other) => {
                        return Err(RpcError::invalid(format!(
                            "`color_scheme` must be light, dark or system, not “{other}”."
                        )));
                    }
                };
                let (width, height) = (p.side("width")?, p.side("height")?);
                if width.is_some() != height.is_some() {
                    return Err(RpcError::invalid("Give `width` and `height` together."));
                }
                let user_agent = p.text("user_agent")?;
                if user_agent
                    .as_deref()
                    .is_some_and(|agent| agent.chars().any(char::is_control) || agent.len() > 512)
                {
                    return Err(RpcError::invalid(
                        "`user_agent` must be one line of at most 512 characters.",
                    ));
                }
                // A number, or a text such as "2" or "1.5".
                let scale_percent = match p.0.get("scale") {
                    None | Some(Value::Null) => None,
                    Some(value) => {
                        let scale = value
                            .as_f64()
                            .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
                            .filter(|scale| (0.5..=4.0).contains(scale))
                            .ok_or_else(|| {
                                RpcError::invalid("`scale` must be a number from 0.5 to 4.")
                            })?;
                        Some((scale * 100.0).round() as u32)
                    }
                };
                let geolocation = match p.text("geolocation")?.as_deref().map(str::trim) {
                    None => None,
                    Some("off" | "") => Some(None),
                    Some(place) => {
                        let valid = place.split_once(',').and_then(|(latitude, longitude)| {
                            let (latitude, longitude) = (latitude.trim(), longitude.trim());
                            let inside = |text: &str, limit: f64| {
                                text.parse::<f64>()
                                    .is_ok_and(|number| (-limit..=limit).contains(&number))
                            };
                            (inside(latitude, 90.0) && inside(longitude, 180.0))
                                .then(|| (latitude.to_owned(), longitude.to_owned()))
                        });
                        Some(Some(valid.ok_or_else(|| {
                            RpcError::invalid(
                                "`geolocation` must be latitude,longitude such as -19.92,-43.94, or off.",
                            )
                        })?))
                    }
                };
                let languages = p
                    .texts("languages")?
                    .map(|words| {
                        words
                            .iter()
                            .flat_map(|word| word.split(','))
                            .map(str::trim)
                            .filter(|tag| !tag.is_empty())
                            .map(|tag| {
                                let valid = tag.len() <= 35
                                    && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
                                valid.then(|| tag.to_owned()).ok_or_else(|| {
                                    RpcError::invalid(format!(
                                        "“{tag}” is not a language tag such as pt-BR."
                                    ))
                                })
                            })
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .transpose()?;
                Self::Emulate {
                    width,
                    height,
                    user_agent,
                    color_scheme,
                    scale_percent,
                    touch: p.optional_flag("touch")?,
                    reduced_motion: p.optional_flag("reduced_motion")?,
                    geolocation,
                    languages,
                }
            }
            other => {
                return Err(RpcError::new(
                    ErrorKind::UnknownMethod,
                    format!("There is no method “{other}”."),
                ));
            }
        })
    }
}

/// Something the person who starts the browser may let an automation
/// client do beyond the defaults. Nothing is granted unless they say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    /// Answer the permission requests of sites (location, camera,
    /// microphone, notifications, clipboard, screen sharing).
    Permissions,
    /// Open `file:` addresses.
    Files,
    /// Open, read and use the browser's own pages (`bitter://`).
    BrowserPages,
    /// Give pages any file the person can read, not only those of the
    /// upload folder.
    Uploads,
    /// Drive a profile of the person instead of the separate one.
    Profile,
}

impl Grant {
    pub const ALL: [Self; 5] = [
        Self::Permissions,
        Self::Files,
        Self::BrowserPages,
        Self::Uploads,
        Self::Profile,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Permissions => "permissions",
            Self::Files => "files",
            Self::BrowserPages => "browser-pages",
            Self::Uploads => "uploads",
            Self::Profile => "profile",
        }
    }

    /// Reads a list such as `permissions,files`, or `all`.
    pub fn parse_list(list: &str) -> Result<Vec<Self>, String> {
        let mut grants = Vec::new();
        for name in list
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            if name == "all" {
                return Ok(Self::ALL.to_vec());
            }
            let grant = Self::ALL
                .into_iter()
                .find(|grant| grant.name() == name)
                .ok_or_else(|| {
                    format!(
                        "“{name}” cannot be granted. The grants are: permissions, files, \
                         browser-pages, uploads, profile, or all."
                    )
                })?;
            if !grants.contains(&grant) {
                grants.push(grant);
            }
        }
        if grants.is_empty() {
            return Err("The list of grants is empty.".to_owned());
        }
        Ok(grants)
    }
}

/// Whether `zone` looks like a time zone name such as `America/Sao_Paulo`
/// or `UTC`: the browser passes it to the system as it is.
pub fn valid_time_zone(zone: &str) -> bool {
    !zone.is_empty()
        && zone.len() <= 64
        && !zone.starts_with(['/', ':'])
        && !zone.contains("..")
        && zone
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
}

/// What a site can ask permission for.
pub const PERMISSION_KINDS: [&str; 6] = [
    "location",
    "camera",
    "microphone",
    "notifications",
    "clipboard",
    "screen",
];

/// Reads permission kinds such as `location,camera`, or `all`.
fn permission_kinds(words: Vec<String>) -> Result<Vec<String>, RpcError> {
    let mut kinds = Vec::new();
    for word in words.iter().flat_map(|word| word.split(',')).map(str::trim) {
        if word == "all" {
            return Ok(PERMISSION_KINDS
                .iter()
                .map(|kind| (*kind).to_owned())
                .collect());
        }
        if !PERMISSION_KINDS.contains(&word) {
            return Err(RpcError::invalid(format!(
                "“{word}” is not a permission. The permissions are: {}, or all.",
                PERMISSION_KINDS.join(", ")
            )));
        }
        if !kinds.iter().any(|kind| kind == word) {
            kinds.push(word.to_owned());
        }
    }
    Ok(kinds)
}

/// Checks an address an automation client wants to open and returns it in
/// its normal form. Web pages and the blank page are always addresses a
/// client may ask for. Local files and the browser's own pages reach data
/// and actions that belong to the person: the browser opens them only
/// when the person granted that. Script addresses are never opened.
pub fn allowed_address(text: &str) -> Result<String, RpcError> {
    let text = text.trim();
    if text == "about:blank" {
        return Ok(text.to_owned());
    }
    let forbidden = |reason: String| RpcError::new(ErrorKind::ForbiddenAddress, reason);
    let url = url::Url::parse(text).map_err(|_| {
        forbidden(format!(
            "“{text}” is not a complete address. Start it with https:// or http://."
        ))
    })?;
    match url.scheme() {
        "http" | "https" if url.host_str().is_some_and(|host| !host.is_empty()) => {
            Ok(url.to_string())
        }
        "http" | "https" => Err(forbidden(format!("“{text}” names no site."))),
        "file" | "bitter" => Ok(url.to_string()),
        scheme => Err(forbidden(format!(
            "Automation may open web addresses, and local files and the browser's own pages \
             when that was granted, not “{scheme}:”."
        ))),
    }
}

/// Whether a header's value signs the person in, so it is not listed
/// unless asked for.
pub fn secret_header(name: &str) -> bool {
    [
        "cookie",
        "set-cookie",
        "authorization",
        "proxy-authorization",
        "x-api-key",
        "x-auth-token",
        "x-csrf-token",
    ]
    .iter()
    .any(|secret| name.eq_ignore_ascii_case(secret))
}

/// Whether `host` is one of `hosts` or a subdomain of one.
pub fn host_allowed(hosts: &[String], host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    hosts.iter().any(|allowed| {
        host == *allowed
            || host
                .strip_suffix(allowed.as_str())
                .is_some_and(|rest| rest.ends_with('.'))
    })
}

/// One entry of a list of hosts: a host, and when given the scheme and
/// the port it is limited to, which makes it an origin.
fn split_entry(entry: &str) -> Option<(Option<&str>, &str, Option<u16>)> {
    let (scheme, rest) = match entry.split_once("://") {
        Some((scheme, rest)) if matches!(scheme, "http" | "https") => (Some(scheme), rest),
        Some(_) => return None,
        None => (None, entry),
    };
    // An IPv6 address is in brackets, with its port after them.
    let (host, port) = match rest.rfind(':') {
        Some(colon) if !rest[colon..].contains(']') => (&rest[..colon], Some(&rest[colon + 1..])),
        _ => (rest, None),
    };
    let port = match port {
        Some(port) => Some(port.parse::<u16>().ok().filter(|port| *port > 0)?),
        None => None,
    };
    Some((scheme, host, port))
}

/// Whether one of `entries` covers the address: its host or a subdomain
/// of it, and the scheme and the port when the entry names them.
pub fn address_allowed(entries: &[String], url: &url::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    entries.iter().any(|entry| {
        split_entry(entry).is_some_and(|(scheme, allowed, port)| {
            // An origin without a port has its scheme's own.
            let port = port.or(match scheme {
                Some("https") => Some(443),
                Some("http") => Some(80),
                _ => None,
            });
            scheme.is_none_or(|scheme| scheme == url.scheme())
                && port.is_none_or(|port| Some(port) == url.port_or_known_default())
                && host_allowed(&[allowed.to_owned()], host)
        })
    })
}

/// Reads a list of hosts such as `example.org, localhost`. An entry may
/// be an origin: `https://example.org`, `example.org:8443` or both.
/// Returns the entry that is not one when there is one.
pub fn parse_hosts(list: &str) -> Result<Vec<String>, String> {
    let mut hosts = Vec::new();
    for entry in list
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
    {
        let lower = entry.to_ascii_lowercase();
        let valid = split_entry(&lower).and_then(|(scheme, host, port)| {
            let host = host.trim_end_matches('.');
            let named = !host.is_empty()
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
                && !host.starts_with('.')
                && (!host.contains(':') || (host.starts_with('[') && host.ends_with(']')));
            named.then(|| {
                format!(
                    "{}{host}{}",
                    scheme
                        .map(|scheme| format!("{scheme}://"))
                        .unwrap_or_default(),
                    port.map(|port| format!(":{port}")).unwrap_or_default()
                )
            })
        });
        let Some(host) = valid else {
            return Err(format!(
                "“{entry}” is not a host. Give names such as example.org, or origins such as \
                 https://example.org:8443, without a path."
            ));
        };
        hosts.push(host);
    }
    if hosts.is_empty() {
        return Err("The list of hosts is empty.".to_owned());
    }
    Ok(hosts)
}

/// The sites whose sign-ins a person shares with the `Agent` profile: a
/// list of host names, such as `github.com,npmjs.com`. A scheme or a port
/// is dropped (cookies are not kept per port), and a name of one label,
/// such as `com`, is refused: its cookies would be every site's.
pub fn parse_sign_in_hosts(list: &str) -> Result<Vec<String>, String> {
    let mut hosts = Vec::new();
    for entry in parse_hosts(list)? {
        let host = entry
            .split_once("://")
            .map_or(entry.as_str(), |(_, host)| host);
        let host = match host.strip_prefix('[') {
            Some(_) => host.split_inclusive(']').next().unwrap_or(host),
            None => host.split(':').next().unwrap_or(host),
        };
        if !host.contains('.') && !host.starts_with('[') && host != "localhost" {
            return Err(format!(
                "“{host}” is not one site: give names such as github.com."
            ));
        }
        if !hosts.iter().any(|known| known == host) {
            hosts.push(host.to_owned());
        }
    }
    Ok(hosts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sites_of_shared_sign_ins_are_host_names() {
        assert_eq!(
            parse_sign_in_hosts(
                "GitHub.com, https://www.npmjs.com:443, github.com,[::1]:8080,localhost"
            )
            .unwrap(),
            ["github.com", "www.npmjs.com", "[::1]", "localhost"]
        );
        for wrong in ["", "com", "github.com/login", "a b"] {
            assert!(parse_sign_in_hosts(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_list_of_hosts_limits_automation_to_them_and_their_subdomains() {
        let hosts = parse_hosts(" Example.org, localhost ,[::1],").unwrap();
        assert_eq!(hosts, ["example.org", "localhost", "[::1]"]);
        for allowed in [
            "example.org",
            "EXAMPLE.org.",
            "docs.example.org",
            "a.b.example.org",
            "localhost",
        ] {
            assert!(host_allowed(&hosts, allowed), "{allowed}");
        }
        for refused in [
            "notexample.org",
            "example.org.evil.test",
            "org",
            "127.0.0.1",
            "",
        ] {
            assert!(!host_allowed(&hosts, refused), "{refused}");
        }
        for broken in [
            "",
            " , ",
            "ftp://example.org",
            "example.org/path",
            "https://example.org/path",
            ".example.org",
            "a b",
            "example.org:0",
            "example.org:99999",
            "example.org:http",
            "::1",
            "https://",
        ] {
            assert!(parse_hosts(broken).is_err(), "{broken}");
        }

        // An entry with a scheme or a port is an origin.
        let origins = parse_hosts(
            "HTTPS://Shop.example, api.example:8443, http://localhost:3000, [::1]:8080, plain.example",
        )
        .unwrap();
        assert_eq!(
            origins,
            [
                "https://shop.example",
                "api.example:8443",
                "http://localhost:3000",
                "[::1]:8080",
                "plain.example"
            ]
        );
        let allowed = |address: &str| address_allowed(&origins, &url::Url::parse(address).unwrap());
        for address in [
            "https://shop.example/cart",
            "https://www.shop.example:443/",
            "https://api.example:8443/v1",
            "http://api.example:8443/",
            "http://localhost:3000/",
            "http://[::1]:8080/",
            "http://plain.example/",
            "https://plain.example:9000/",
        ] {
            assert!(allowed(address), "{address}");
        }
        for address in [
            "http://shop.example/",
            "https://shop.example:8443/",
            "https://api.example/",
            "https://localhost:3000/",
            "http://localhost/",
            "http://[::1]/",
            "https://other.example/",
            "about:blank",
        ] {
            assert!(!allowed(address), "{address}");
        }
    }

    fn call(method: &str, params: Value) -> Result<Call, RpcError> {
        Call::parse(method, &params)
    }

    fn kind(result: Result<Call, RpcError>) -> ErrorKind {
        result.expect_err("the call is refused").kind
    }

    #[test]
    fn requests_and_responses_survive_the_wire() {
        let request = Request {
            id: 7,
            method: "tabs.select".to_owned(),
            params: json!({ "tab": "t1" }),
        };
        let line = request.to_line();
        assert!(!line.contains('\n'));
        assert_eq!(Request::parse(&line), Ok(request));
        // `params` may be left out.
        assert_eq!(
            Request::parse(r#"{"id":1,"method":"tabs.list"}"#)
                .unwrap()
                .params,
            json!({})
        );

        let ok = response_line(Some(7), &Ok(json!({ "tabs": [] })));
        assert_eq!(
            parse_response(&ok),
            Ok((Some(7), Ok(json!({ "tabs": [] }))))
        );
        let error = RpcError::new(ErrorKind::NoSuchTab, "No tab t9.");
        let failed = response_line(None, &Err(error.clone()));
        assert_eq!(parse_response(&failed), Ok((None, Err(error.clone()))));
        assert_eq!(error.to_string(), "No tab t9. (no_such_tab)");
    }

    #[test]
    fn broken_requests_say_what_is_wrong_and_keep_their_id() {
        let failure = |line: &str| Request::parse(line).unwrap_err();
        let (id, error) = failure("not json");
        assert_eq!((id, error.kind), (None, ErrorKind::ParseError));
        let (id, error) = failure(r#"{"method":"tabs.list"}"#);
        assert_eq!((id, error.kind), (None, ErrorKind::InvalidRequest));
        let (id, error) = failure(r#"{"id":3}"#);
        assert_eq!((id, error.kind), (Some(3), ErrorKind::InvalidRequest));
        let (id, error) = failure(r#"{"id":4,"method":"x","params":[1]}"#);
        assert_eq!((id, error.kind), (Some(4), ErrorKind::InvalidRequest));

        assert!(parse_response("{").is_err());
        assert!(parse_response(r#"{"id":1}"#).is_err());
        // An error of an unknown kind is still an error.
        let (_, outcome) = parse_response(r#"{"id":1,"error":{"code":99}}"#).unwrap();
        assert_eq!(outcome.unwrap_err().kind, ErrorKind::Internal);
    }

    #[test]
    fn references_name_elements_also_inside_frames_of_other_sites() {
        for reference in ["e1", "e120", "f1.e3", "f12.f2.e7", "ref=f1.e3"] {
            assert!(
                matches!(Target::parse(reference), Ok(Target::Reference(_))),
                "{reference}"
            );
        }
        assert_eq!(
            Target::parse("ref=f1.e3"),
            Ok(Target::Reference("f1.e3".to_owned()))
        );
        // What only looks like one is a selector.
        for selector in ["e", "f1", "f1.e", "e1.e2", "f.e1", "x1.e1", "f1..e1", "e1."] {
            assert!(
                matches!(Target::parse(selector), Ok(Target::Selector(_))),
                "{selector}"
            );
        }
        assert!(Target::parse("ref=f1.x").is_err());
        // By the text a person sees.
        assert_eq!(
            Target::parse("text= Sign in "),
            Ok(Target::Text("Sign in".to_owned()))
        );
        assert_eq!(
            Target::parse("text=Sign in").unwrap().to_json(),
            json!({ "text": "Sign in" })
        );
        assert!(Target::parse("text=").is_err());
        assert!(Target::parse(&format!("text={}", "x".repeat(201))).is_err());
        let deep = format!("{}e1", "f1.".repeat(9));
        assert!(matches!(Target::parse(&deep), Ok(Target::Selector(_))));
    }

    #[test]
    fn every_error_kind_has_one_code_and_one_name() {
        let kinds = [
            ErrorKind::ParseError,
            ErrorKind::InvalidRequest,
            ErrorKind::UnknownMethod,
            ErrorKind::InvalidParams,
            ErrorKind::Internal,
            ErrorKind::Unauthorized,
            ErrorKind::ForbiddenAddress,
            ErrorKind::NoSuchTab,
            ErrorKind::NoSuchElement,
            ErrorKind::NotActionable,
            ErrorKind::Timeout,
            ErrorKind::NavigationFailed,
            ErrorKind::ScriptError,
            ErrorKind::TooLarge,
            ErrorKind::VersionMismatch,
            ErrorKind::Busy,
        ];
        let mut codes: Vec<i64> = kinds.iter().map(|kind| kind.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), kinds.len());
        for kind in kinds {
            // The name on the wire is the serialized form.
            assert_eq!(json!(kind), json!(kind.name()));
            let error = RpcError::new(kind, "x");
            assert_eq!(RpcError::from_json(&error.to_json()), error);
        }
    }

    #[test]
    fn calls_read_their_parameters_and_defaults() {
        assert_eq!(
            call("session.hello", json!({ "token": "abc" })),
            Ok(Call::Hello {
                token: "abc".to_owned(),
                client: "unnamed".to_owned(),
                protocol: PROTOCOL_VERSION,
                exclusive: false,
                context: None,
            })
        );
        assert_eq!(
            call(
                "session.hello",
                json!({ "token": "abc", "context": "mcp-42" })
            ),
            Ok(Call::Hello {
                token: "abc".to_owned(),
                client: "unnamed".to_owned(),
                protocol: PROTOCOL_VERSION,
                exclusive: false,
                context: Some("mcp-42".to_owned()),
            })
        );
        assert_eq!(
            kind(call(
                "session.hello",
                json!({ "token": "abc", "context": "two words" })
            )),
            ErrorKind::InvalidParams
        );
        assert!(matches!(
            call(
                "session.hello",
                json!({ "token": "abc", "exclusive": true })
            ),
            Ok(Call::Hello {
                exclusive: true,
                ..
            })
        ));
        assert_eq!(call("browser.info", json!({})), Ok(Call::Info));
        assert_eq!(call("browser.quit", Value::Null), Ok(Call::Quit));
        assert_eq!(call("tabs.list", json!({})), Ok(Call::TabsList));
        assert_eq!(
            call(
                "tabs.open",
                json!({ "url": "https://example.com", "background": true, "timeout_ms": 500 })
            ),
            Ok(Call::TabOpen {
                url: "https://example.com/".to_owned(),
                background: true,
                workspace: None,
                timeout_ms: 500,
            })
        );
        assert_eq!(
            call("tabs.select", json!({ "tab": "t1" })),
            Ok(Call::TabSelect {
                tab: "t1".to_owned()
            })
        );
        assert_eq!(
            call("tabs.close", json!({ "tab": "t1" })),
            Ok(Call::TabClose {
                tab: "t1".to_owned()
            })
        );
        assert_eq!(
            call("page.navigate", json!({ "url": "http://127.0.0.1:8080/a" })),
            Ok(Call::Navigate {
                tab: None,
                url: "http://127.0.0.1:8080/a".to_owned(),
                timeout_ms: DEFAULT_TIMEOUT_MS,
            })
        );
        for (method, expected) in [
            (
                "page.back",
                Call::Back {
                    tab: Some("t2".to_owned()),
                    timeout_ms: DEFAULT_TIMEOUT_MS,
                },
            ),
            (
                "page.forward",
                Call::Forward {
                    tab: Some("t2".to_owned()),
                    timeout_ms: DEFAULT_TIMEOUT_MS,
                },
            ),
            (
                "page.reload",
                Call::Reload {
                    tab: Some("t2".to_owned()),
                    timeout_ms: DEFAULT_TIMEOUT_MS,
                },
            ),
        ] {
            assert_eq!(call(method, json!({ "tab": "t2" })), Ok(expected));
        }
        assert_eq!(
            call("page.snapshot", json!({})),
            Ok(Call::Snapshot {
                tab: None,
                max_chars: DEFAULT_MAX_CHARS,
                offset: 0,
            })
        );
        assert_eq!(
            call("page.snapshot", json!({ "offset": 500 })),
            Ok(Call::Snapshot {
                tab: None,
                max_chars: DEFAULT_MAX_CHARS,
                offset: 500,
            })
        );
        let schema = json!({ "type": "object", "properties": { "title": { "type": "string" } } });
        for given in [schema.clone(), json!(schema.to_string())] {
            assert_eq!(
                call("page.extract", json!({ "schema": given })),
                Ok(Call::Extract {
                    tab: None,
                    schema: schema.clone(),
                })
            );
        }
        for wrong in [
            json!({}),
            json!({ "schema": "{" }),
            json!({ "schema": [1] }),
            json!({ "schema": { "description": "x".repeat(MAX_SCHEMA_BYTES) } }),
            json!({ "schema": {}, "tab": 1 }),
        ] {
            assert!(call("page.extract", wrong).is_err());
        }
        assert!(call("page.read", json!({ "offset": MAX_OFFSET + 1 })).is_err());
        assert_eq!(
            call(
                "page.read",
                json!({ "format": "text", "max_chars": 10, "offset": 3, "main": true })
            ),
            Ok(Call::Read {
                tab: None,
                format: Format::Text,
                max_chars: 10,
                offset: 3,
                main: true,
            })
        );
        assert_eq!(
            call("page.read", json!({ "format": "html" })).map(|call| match call {
                Call::Read { format, .. } => format.name(),
                _ => "",
            }),
            Ok("html")
        );
        assert_eq!(Format::Markdown.name(), "markdown");
        assert_eq!(Format::Text.name(), "text");
        assert_eq!(
            call("page.evaluate", json!({ "script": "1 + 1" })),
            Ok(Call::Evaluate {
                tab: None,
                script: "1 + 1".to_owned(),
                isolated: false,
                timeout_ms: DEFAULT_TIMEOUT_MS,
            })
        );
        assert_eq!(
            call("page.click", json!({ "target": "e4" })),
            Ok(Call::Click {
                tab: None,
                target: Target::Reference("e4".to_owned()),
                double: false,
            })
        );
        assert_eq!(
            call("page.fill", json!({ "target": "#name", "value": "" })),
            Ok(Call::Fill {
                tab: None,
                target: Target::Selector("#name".to_owned()),
                value: String::new(),
            })
        );
        assert_eq!(
            call(
                "page.select_option",
                json!({ "target": "select", "value": "b" })
            ),
            Ok(Call::SelectOption {
                tab: None,
                target: Target::Selector("select".to_owned()),
                value: "b".to_owned(),
            })
        );
        assert_eq!(
            call("page.press", json!({ "key": "Enter", "target": "e1" })),
            Ok(Call::Press {
                tab: None,
                key: "Enter".to_owned(),
                target: Some(Target::Reference("e1".to_owned())),
            })
        );
        assert_eq!(
            call("page.video", json!({ "action": "start", "fps": 12 })),
            Ok(Call::Video {
                start: true,
                fps: Some(12),
                tab: None,
            })
        );
        assert_eq!(
            call("page.video", json!({ "action": "stop" })),
            Ok(Call::Video {
                start: false,
                fps: None,
                tab: None,
            })
        );
        for wrong in [
            json!({}),
            json!({ "action": "pause" }),
            json!({ "action": "start", "fps": 0 }),
            json!({ "action": "start", "fps": 31 }),
            json!({ "action": "stop", "fps": 5 }),
        ] {
            assert!(call("page.video", wrong.clone()).is_err(), "{wrong}");
        }
        assert_eq!(
            call("page.screenshot", json!({ "full_page": true })),
            Ok(Call::Screenshot {
                tab: None,
                full_page: true,
                target: None,
                format: ImageFormat::Png,
                quality: 85,
            })
        );
    }

    #[test]
    fn the_second_set_of_calls_reads_its_parameters() {
        assert_eq!(
            call("page.click", json!({ "target": "a", "double": true })),
            Ok(Call::Click {
                tab: None,
                target: Target::Selector("a".to_owned()),
                double: true,
            })
        );
        assert_eq!(
            call("page.hover", json!({ "target": "e1" })),
            Ok(Call::Hover {
                tab: None,
                target: Target::Reference("e1".to_owned()),
            })
        );
        assert_eq!(
            call("page.scroll", json!({ "dy": -300, "dx": 5 })),
            Ok(Call::Scroll {
                tab: None,
                target: None,
                dx: 5,
                dy: -300,
            })
        );
        assert_eq!(
            call("page.scroll", json!({ "target": "#end" })),
            Ok(Call::Scroll {
                tab: None,
                target: Some(Target::Selector("#end".to_owned())),
                dx: 0,
                dy: 0,
            })
        );
        assert_eq!(
            call("page.pdf", json!({ "tab": "abcd" })),
            Ok(Call::Pdf {
                tab: Some("abcd".to_owned())
            })
        );
        assert_eq!(
            call("page.console", json!({ "clear": true })),
            Ok(Call::Console {
                tab: None,
                clear: true
            })
        );
        assert_eq!(
            call("page.network", json!({})),
            Ok(Call::Network {
                tab: None,
                clear: false,
                headers: false,
                values: false,
                bodies: false,
                timing: false,
            })
        );
        assert_eq!(
            call("browser.dialogs", json!({})),
            Ok(Call::Dialogs {
                policy: None,
                clear: false,
                hold: None,
                answer: None
            })
        );
        assert_eq!(
            call(
                "browser.dialogs",
                json!({ "accept": true, "text": "yes", "clear": true })
            ),
            Ok(Call::Dialogs {
                policy: Some(DialogPolicy {
                    accept: true,
                    text: Some("yes".to_owned())
                }),
                clear: true,
                hold: None,
                answer: None
            })
        );
        assert_eq!(
            call("browser.dialogs", json!({ "accept": false })),
            Ok(Call::Dialogs {
                policy: Some(DialogPolicy::default()),
                clear: false,
                hold: None,
                answer: None
            })
        );
        assert_eq!(
            call(
                "browser.emulate",
                json!({ "width": 390, "height": 844, "user_agent": "Phone", "color_scheme": "dark" })
            ),
            Ok(Call::Emulate {
                width: Some(390),
                height: Some(844),
                user_agent: Some("Phone".to_owned()),
                color_scheme: Some(ColorScheme::Dark),
                scale_percent: None,
                touch: None,
                reduced_motion: None,
                geolocation: None,
                languages: None,
            })
        );
        for (scheme, expected) in [
            ("light", ColorScheme::Light),
            ("system", ColorScheme::System),
        ] {
            assert_eq!(
                call("browser.emulate", json!({ "color_scheme": scheme })),
                Ok(Call::Emulate {
                    width: None,
                    height: None,
                    user_agent: None,
                    color_scheme: Some(expected),
                    scale_percent: None,
                    touch: None,
                    reduced_motion: None,
                    geolocation: None,
                    languages: None,
                })
            );
        }
        for (method, params) in [
            ("page.scroll", json!({})),
            ("page.scroll", json!({ "dy": 1.5 })),
            ("page.scroll", json!({ "dy": 1_000_001 })),
            ("browser.dialogs", json!({ "text": "x" })),
            ("browser.dialogs", json!({ "accept": false, "text": "x" })),
            ("browser.dialogs", json!({ "accept": "yes" })),
            ("browser.emulate", json!({ "width": 800 })),
            ("browser.emulate", json!({ "width": 0, "height": 10 })),
            ("browser.emulate", json!({ "width": 9000, "height": 10 })),
            ("browser.emulate", json!({ "color_scheme": "sepia" })),
            ("browser.emulate", json!({ "user_agent": "a\nb" })),
        ] {
            assert_eq!(
                kind(call(method, params.clone())),
                ErrorKind::InvalidParams,
                "{method} {params}"
            );
        }
    }

    #[test]
    fn workspaces_stopping_and_downloads_are_calls() {
        assert_eq!(
            call(
                "tabs.open",
                json!({ "url": "https://a.example", "workspace": "second" })
            ),
            Ok(Call::TabOpen {
                url: "https://a.example/".to_owned(),
                background: false,
                workspace: Some(Workspace::Second),
                timeout_ms: DEFAULT_TIMEOUT_MS,
            })
        );
        assert_eq!(
            call("browser.workspace", json!({})),
            Ok(Call::WorkspaceShow { workspace: None })
        );
        assert_eq!(
            call("browser.workspace", json!({ "workspace": "main" })),
            Ok(Call::WorkspaceShow {
                workspace: Some(Workspace::Main)
            })
        );
        assert_eq!(
            kind(call("browser.workspace", json!({ "workspace": "sixth" }))),
            ErrorKind::InvalidParams
        );
        for (name, workspace) in [
            ("main", Workspace::Main),
            ("second", Workspace::Second),
            ("third", Workspace::Third),
            ("fourth", Workspace::Fourth),
            ("fifth", Workspace::Fifth),
        ] {
            assert_eq!(workspace.name(), name);
            assert_eq!(
                call("browser.workspace", json!({ "workspace": name })),
                Ok(Call::WorkspaceShow {
                    workspace: Some(workspace)
                })
            );
        }
        assert_eq!(
            call("page.stop", json!({ "tab": "abcd" })),
            Ok(Call::Stop {
                tab: Some("abcd".to_owned())
            })
        );
        assert_eq!(
            call("browser.downloads", json!({})),
            Ok(Call::Downloads {
                cancel: false,
                to: None
            })
        );
        assert_eq!(
            call("browser.downloads", json!({ "to": "/srv/files" })),
            Ok(Call::Downloads {
                cancel: false,
                to: Some("/srv/files".to_owned())
            })
        );
        assert_eq!(
            kind(call("browser.downloads", json!({ "to": "files" }))),
            ErrorKind::InvalidParams
        );
        assert_eq!(
            call("browser.downloads", json!({ "cancel": true })),
            Ok(Call::Downloads {
                cancel: true,
                to: None,
            })
        );
        assert!(matches!(
            call("page.wait", json!({ "network_idle": true })),
            Ok(Call::Wait {
                condition: Condition::NetworkIdle,
                ..
            })
        ));
        assert_eq!(
            kind(call(
                "page.wait",
                json!({ "network_idle": true, "text": "x" })
            )),
            ErrorKind::InvalidParams
        );
    }

    #[test]
    fn network_rules_and_cookies_read_their_parameters() {
        assert_eq!(
            call("page.evaluate", json!({ "script": "1", "isolated": true })),
            Ok(Call::Evaluate {
                tab: None,
                script: "1".to_owned(),
                isolated: true,
                timeout_ms: DEFAULT_TIMEOUT_MS,
            })
        );
        assert_eq!(
            call("page.network", json!({ "headers": true })),
            Ok(Call::Network {
                tab: None,
                clear: false,
                headers: true,
                values: false,
                bodies: false,
                timing: false,
            })
        );
        assert!(matches!(
            call("page.network", json!({ "bodies": true, "timing": true })),
            Ok(Call::Network {
                bodies: true,
                timing: true,
                ..
            })
        ));
        assert_eq!(
            call("page.network", json!({ "bodies": 1 })).map(|_| ()),
            Err(RpcError::invalid("`bodies` must be true or false."))
        );
        assert_eq!(
            call("page.body", json!({ "id": 7 })),
            Ok(Call::Body { tab: None, id: 7 })
        );
        assert_eq!(
            call(
                "network.block",
                json!({ "patterns": ["*.png", "https://ads.example/*"] })
            ),
            Ok(Call::Block {
                patterns: vec!["*.png".to_owned(), "https://ads.example/*".to_owned()]
            })
        );
        assert_eq!(
            call("network.block", json!({ "patterns": "*.png" })),
            Ok(Call::Block {
                patterns: vec!["*.png".to_owned()]
            })
        );
        assert_eq!(
            call("network.block", json!({})),
            Ok(Call::Block { patterns: vec![] })
        );
        assert_eq!(
            call("network.offline", json!({ "offline": true })),
            Ok(Call::Offline { offline: true })
        );
        assert_eq!(
            call(
                "network.mock",
                json!({ "pattern": "*/api/user", "body": "{}" })
            ),
            Ok(Call::Mock {
                rule: Some(MockRule {
                    pattern: "*/api/user".to_owned(),
                    status: 200,
                    content_type: "application/json".to_owned(),
                    body: "{}".to_owned(),
                }),
                clear: false,
            })
        );
        assert_eq!(
            call(
                "network.redirect",
                json!({ "pattern": "*/api/*", "to": "http://127.0.0.1:9000/stub" })
            ),
            Ok(Call::Redirect {
                rule: Some((
                    "*/api/*".to_owned(),
                    "http://127.0.0.1:9000/stub".to_owned()
                )),
                clear: false,
            })
        );
        assert_eq!(
            call("network.redirect", json!({})),
            Ok(Call::Redirect {
                rule: None,
                clear: false
            })
        );
        assert_eq!(
            call(
                "network.rewrite",
                json!({ "pattern": "*/api/order", "method": "put",
                        "set": ["qty=3", "note=null", "name=Ada Lovelace", "tags=[\"a\"]"] })
            ),
            Ok(Call::Rewrite {
                rule: Some(RewriteRule {
                    pattern: "*/api/order".to_owned(),
                    method: Some("PUT".to_owned()),
                    body: None,
                    set: vec![
                        ("qty".to_owned(), json!(3)),
                        ("note".to_owned(), Value::Null),
                        ("name".to_owned(), json!("Ada Lovelace")),
                        ("tags".to_owned(), json!(["a"])),
                    ],
                }),
                clear: false,
            })
        );
        assert_eq!(
            call("network.rewrite", json!({ "pattern": "*", "body": "{}" })),
            Ok(Call::Rewrite {
                rule: Some(RewriteRule {
                    pattern: "*".to_owned(),
                    method: None,
                    body: Some("{}".to_owned()),
                    set: Vec::new(),
                }),
                clear: false,
            })
        );
        assert_eq!(
            call("network.rewrite", json!({ "clear": true })),
            Ok(Call::Rewrite {
                rule: None,
                clear: true
            })
        );
        for wrong in [
            json!({ "pattern": "*" }),
            json!({ "pattern": "*", "method": "CONNECT" }),
            json!({ "pattern": "*", "method": "PO ST" }),
            json!({ "pattern": "*", "body": "x", "set": ["a=1"] }),
            json!({ "pattern": "*", "set": ["=1"] }),
            json!({ "pattern": "*", "set": ["novalue"] }),
            json!({ "pattern": " ", "method": "PUT" }),
            json!({ "pattern": "*", "method": "PUT", "clear": true }),
        ] {
            assert!(call("network.rewrite", wrong.clone()).is_err(), "{wrong}");
        }
        for wrong in [
            json!({ "pattern": "*/api/*" }),
            json!({ "pattern": "*/api/*", "to": "file:///etc/passwd" }),
            json!({ "pattern": "*/api/*", "to": "javascript:alert(1)" }),
            json!({ "pattern": "*/api/*", "to": "about:blank" }),
            json!({ "pattern": " ", "to": "https://a.example/" }),
            json!({ "pattern": "*", "to": "https://a.example/", "clear": true }),
        ] {
            assert!(call("network.redirect", wrong.clone()).is_err(), "{wrong}");
        }
        assert_eq!(
            call("network.mock", json!({ "clear": true })),
            Ok(Call::Mock {
                rule: None,
                clear: true
            })
        );
        assert_eq!(
            call(
                "network.headers",
                json!({ "headers": ["X-Test: 1", "Accept-Language:  pt-BR "] })
            ),
            Ok(Call::ExtraHeaders {
                headers: Some(vec![
                    ("X-Test".to_owned(), "1".to_owned()),
                    ("Accept-Language".to_owned(), "pt-BR".to_owned()),
                ])
            })
        );
        assert_eq!(
            call("network.headers", json!({})),
            Ok(Call::ExtraHeaders { headers: None })
        );
        assert_eq!(
            call("network.headers", json!({ "clear": true })),
            Ok(Call::ExtraHeaders {
                headers: Some(vec![])
            })
        );
        assert_eq!(
            call(
                "network.throttle",
                json!({ "latency_ms": 200, "kbps": 400 })
            ),
            Ok(Call::Throttle {
                latency_ms: 200,
                kbps: 400
            })
        );
        assert_eq!(
            call("network.throttle", json!({})),
            Ok(Call::Throttle {
                latency_ms: 0,
                kbps: 0
            })
        );
        assert_eq!(
            call("cookies.list", json!({ "url": "https://a.example/x" })),
            Ok(Call::CookiesList {
                url: Some("https://a.example/x".to_owned()),
                values: false,
            })
        );
        assert_eq!(
            call("cookies.list", json!({ "values": true })),
            Ok(Call::CookiesList {
                url: None,
                values: true,
            })
        );
        assert_eq!(
            call(
                "cookies.set",
                json!({ "url": "https://a.example/", "name": "sid", "value": "1", "path": "/app",
                        "secure": true, "http_only": true, "max_age": 60 })
            ),
            Ok(Call::CookieSet {
                cookie: Cookie {
                    url: "https://a.example/".to_owned(),
                    name: "sid".to_owned(),
                    value: "1".to_owned(),
                    path: Some("/app".to_owned()),
                    secure: true,
                    http_only: true,
                    max_age: Some(60),
                }
            })
        );
        assert_eq!(
            call("cookies.delete", json!({ "name": "sid" })),
            Ok(Call::CookieDelete {
                name: "sid".to_owned(),
                url: None
            })
        );
        assert_eq!(call("cookies.clear", json!({})), Ok(Call::CookiesClear));
        assert_eq!(
            call("browser.state", json!({ "action": "save" })),
            Ok(Call::StateSave)
        );
        let state = json!({
            "version": 1,
            "cookies": [
                { "name": "sid", "value": "s3cret", "domain": ".example.org", "path": "/app",
                  "secure": true, "http_only": true, "expires": 1_900_000_000 },
                { "name": "theme", "domain": "localhost" },
            ],
            "origins": [
                { "origin": "https://example.org/some/page", "local_storage": { "token": "t0p" },
                  "session_storage": { "step": "2" } },
                { "origin": "http://localhost:8080", "top_origin": "https://shop.example/cart",
                  "cache_storage": [{ "name": "v1", "entries": [] }],
                  "service_workers": [{ "script_url": "http://localhost:8080/sw.js", "scope": "http://localhost:8080/" }],
                  "indexed_db": [
                    { "name": "app", "version": 3, "stores": [
                        { "name": "notes", "key_path": "id", "records": [
                            { "key": 1, "value": { "id": 1, "text": "hello" } },
                        ] },
                    ] },
                ] },
            ],
        });
        let loaded = call("browser.state", json!({ "action": "load", "state": state })).unwrap();
        assert_eq!(
            loaded,
            Call::StateLoad {
                cookies: vec![
                    StateCookie {
                        name: "sid".to_owned(),
                        value: "s3cret".to_owned(),
                        domain: ".example.org".to_owned(),
                        path: "/app".to_owned(),
                        secure: true,
                        http_only: true,
                        expires: Some(1_900_000_000),
                    },
                    StateCookie {
                        name: "theme".to_owned(),
                        value: String::new(),
                        domain: "localhost".to_owned(),
                        path: "/".to_owned(),
                        secure: false,
                        http_only: false,
                        expires: None,
                    },
                ],
                origins: vec![
                    StateOrigin {
                        origin: "https://example.org".to_owned(),
                        local_storage: vec![("token".to_owned(), "t0p".to_owned())],
                        session_storage: vec![("step".to_owned(), "2".to_owned())],
                        indexed_db: Vec::new(),
                        cache_storage: Vec::new(),
                        service_workers: Vec::new(),
                        top_origin: None,
                    },
                    StateOrigin {
                        origin: "http://localhost:8080".to_owned(),
                        local_storage: Vec::new(),
                        session_storage: Vec::new(),
                        indexed_db: vec![json!({ "name": "app", "version": 3, "stores": [
                            { "name": "notes", "key_path": "id", "records": [
                                { "key": 1, "value": { "id": 1, "text": "hello" } },
                            ] },
                        ] })],
                        cache_storage: vec![json!({ "name": "v1", "entries": [] })],
                        service_workers: vec![
                            json!({ "script_url": "http://localhost:8080/sw.js", "scope": "http://localhost:8080/" })
                        ],
                        top_origin: Some("https://shop.example".to_owned()),
                    },
                ],
            }
        );
        // What a call prints of itself has no secret in it.
        let printed = format!("{loaded:?}");
        assert!(
            !printed.contains("s3cret") && !printed.contains("t0p"),
            "{printed}"
        );
        assert!(printed.contains("sid for .example.org") && printed.contains("2 items"));
        assert!(printed.contains("1 databases") && !printed.contains("hello"));
        for wrong in [
            json!({}),
            json!({ "action": "keep" }),
            json!({ "action": "load" }),
            json!({ "action": "load", "state": { "version": 2 } }),
            json!({ "action": "load", "state": { "version": 1, "cookies": {} } }),
            json!({ "action": "load", "state": { "version": 1, "cookies": [{ "name": "a" }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "cookies": [{ "name": "a;b", "domain": "a.example" }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "cookies": [{ "name": "a", "domain": "a b" }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "cookies": [{ "name": "a", "domain": "a.example", "path": "x" }] } }),
            json!({ "action": "load", "state": { "version": 1, "origins": [{}] } }),
            json!({ "action": "load", "state": { "version": 1,
                "origins": [{ "origin": "file:///etc" }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "origins": [{ "origin": "https://a.example", "local_storage": [] }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "origins": [{ "origin": "https://a.example", "local_storage": { "a": 1 } }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "origins": [{ "origin": "https://a.example", "indexed_db": {} }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "origins": [{ "origin": "https://a.example", "cache_storage": [{}] }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "origins": [{ "origin": "https://a.example", "service_workers": [{ "scope": "/" }] }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "origins": [{ "origin": "https://a.example", "top_origin": "file:///x" }] } }),
            json!({ "action": "load", "state": { "version": 1,
                "origins": [{ "origin": "https://a.example", "indexed_db": [{ "name": "a" }] }] } }),
            json!({ "action": "load", "state": { "version": 1, "origins": [{
                "origin": "https://a.example",
                "indexed_db": [{ "name": "a", "version": 0, "stores": [] }] }] } }),
            json!({ "action": "load", "state": { "version": 1, "origins": [{
                "origin": "https://a.example",
                "indexed_db": [{ "name": "a", "version": 1, "stores": [{ "records": [] }] }] }] } }),
        ] {
            assert!(call("browser.state", wrong.clone()).is_err(), "{wrong}");
        }
        assert_eq!(
            call(
                "browser.dialogs",
                json!({ "answer": "accept", "text": "Ada" })
            ),
            Ok(Call::Dialogs {
                policy: None,
                clear: false,
                hold: None,
                answer: Some((true, Some("Ada".to_owned()))),
            })
        );
        assert_eq!(
            call("browser.dialogs", json!({ "hold": true })),
            Ok(Call::Dialogs {
                policy: None,
                clear: false,
                hold: Some(true),
                answer: None,
            })
        );
        assert_eq!(
            call(
                "browser.permissions",
                json!({ "hold": true, "answer": "deny" })
            ),
            Ok(Call::Permissions {
                allow: None,
                deny: None,
                clear: false,
                hold: Some(true),
                answer: Some(false),
            })
        );
        for (method, params) in [
            ("browser.dialogs", json!({ "answer": "maybe" })),
            (
                "browser.dialogs",
                json!({ "answer": "accept", "accept": true }),
            ),
            (
                "browser.dialogs",
                json!({ "answer": "dismiss", "text": "x" }),
            ),
            ("browser.permissions", json!({ "answer": "sometimes" })),
        ] {
            assert!(call(method, params.clone()).is_err(), "{method} {params}");
        }
        for (method, params) in [
            ("page.body", json!({})),
            ("network.block", json!({ "patterns": [1] })),
            ("network.block", json!({ "patterns": [""] })),
            ("network.block", json!({ "patterns": 3 })),
            ("network.offline", json!({})),
            ("network.mock", json!({ "pattern": " " })),
            ("network.mock", json!({ "pattern": "*", "status": 99 })),
            ("network.mock", json!({ "pattern": "*", "clear": true })),
            (
                "network.mock",
                json!({ "pattern": "*", "content_type": "a\nb" }),
            ),
            ("network.headers", json!({ "headers": ["no colon"] })),
            ("network.headers", json!({ "headers": ["Bad Name: x"] })),
            (
                "network.headers",
                json!({ "headers": ["X: 1"], "clear": true }),
            ),
            ("network.throttle", json!({ "kbps": -1 })),
            ("network.throttle", json!({ "latency_ms": 60_001 })),
            (
                "cookies.set",
                json!({ "url": "https://a.example/", "name": "a=b" }),
            ),
            (
                "cookies.set",
                json!({ "url": "https://a.example/", "name": "a", "value": "x;y" }),
            ),
            (
                "cookies.set",
                json!({ "url": "https://a.example/", "name": "a", "path": "app" }),
            ),
            ("cookies.set", json!({ "name": "a" })),
        ] {
            assert_eq!(
                kind(call(method, params.clone())),
                ErrorKind::InvalidParams,
                "{method} {params}"
            );
        }
        assert_eq!(
            kind(call("cookies.list", json!({ "url": "data:text/plain,x" }))),
            ErrorKind::ForbiddenAddress
        );
    }

    #[test]
    fn headers_that_sign_in_are_known_in_any_case() {
        for name in [
            "Cookie",
            "set-cookie",
            "AUTHORIZATION",
            "Proxy-Authorization",
            "X-Api-Key",
        ] {
            assert!(secret_header(name), "{name}");
        }
        for name in ["Accept", "Content-Type", "Cookie2x", ""] {
            assert!(!secret_header(name), "{name}");
        }
    }

    #[test]
    fn patterns_become_regular_expressions() {
        assert_eq!(pattern_to_regex("*.png"), ".*\\.png");
        assert_eq!(
            pattern_to_regex("https://a.example/api/*?x=1"),
            "https:\\/\\/a\\.example\\/api\\/.*\\?x=1"
        );
        assert_eq!(
            pattern_to_regex("a+b(c)[d]{e}^$|\\"),
            "a\\+b\\(c\\)\\[d\\]\\{e\\}\\^\\$\\|\\\\"
        );
        assert!(valid_header("X-Test", "a b"));
        assert!(!valid_header("", "x") && !valid_header("X Y", "x") && !valid_header("X", "a\rb"));
    }

    #[test]
    fn typing_dragging_forms_and_uploads_read_their_parameters() {
        assert_eq!(
            call("page.type", json!({ "text": "hello", "target": "#q" })),
            Ok(Call::Type {
                tab: None,
                target: Some(Target::Selector("#q".to_owned())),
                text: "hello".to_owned(),
            })
        );
        assert_eq!(
            call("page.drag", json!({ "from": "e1", "to": "300,200" })),
            Ok(Call::Drag {
                tab: None,
                from: Target::Reference("e1".to_owned()),
                to: Target::Point(300, 200),
            })
        );
        assert_eq!(
            call(
                "page.fill_form",
                json!({ "fields": ["#name", "Ada", "e4", "true"] })
            ),
            Ok(Call::FillForm {
                tab: None,
                fields: vec![
                    (Target::Selector("#name".to_owned()), "Ada".to_owned()),
                    (Target::Reference("e4".to_owned()), "true".to_owned()),
                ],
            })
        );
        // The shape other MCP servers use: objects with a target and a
        // value, which may be named `ref` or `selector` and be a number
        // or true or false.
        assert_eq!(
            call(
                "page.fill_form",
                json!({ "fields": [
                    { "target": "#name", "value": "Ada" },
                    { "ref": "e4", "value": true },
                    { "selector": "#age", "value": 36 },
                ] })
            ),
            Ok(Call::FillForm {
                tab: None,
                fields: vec![
                    (Target::Selector("#name".to_owned()), "Ada".to_owned()),
                    (Target::Reference("e4".to_owned()), "true".to_owned()),
                    (Target::Selector("#age".to_owned()), "36".to_owned()),
                ],
            })
        );
        assert_eq!(
            call(
                "page.upload",
                json!({ "target": "#file", "files": ["a.txt", "b.png"] })
            ),
            Ok(Call::Upload {
                tab: None,
                target: Target::Selector("#file".to_owned()),
                files: vec!["a.txt".to_owned(), "b.png".to_owned()],
            })
        );
        for (method, params) in [
            ("page.type", json!({})),
            ("page.type", json!({ "text": "" })),
            ("page.drag", json!({ "from": "e1" })),
            ("page.fill_form", json!({})),
            ("page.fill_form", json!({ "fields": ["#a"] })),
            ("page.fill_form", json!({ "fields": ["", "x"] })),
            ("page.fill_form", json!({ "fields": [] })),
            ("page.fill_form", json!({ "fields": "#a" })),
            ("page.fill_form", json!({ "fields": [{ "value": "x" }] })),
            ("page.fill_form", json!({ "fields": [{ "target": "#a" }] })),
            (
                "page.fill_form",
                json!({ "fields": [{ "target": "#a", "value": ["x"] }] }),
            ),
            (
                "page.fill_form",
                json!({ "fields": [{ "target": "#a", "value": "x" }, "#b"] }),
            ),
            ("page.upload", json!({ "target": "#f" })),
            ("page.upload", json!({ "target": "#f", "files": [""] })),
        ] {
            assert_eq!(
                kind(call(method, params.clone())),
                ErrorKind::InvalidParams,
                "{method} {params}"
            );
        }
    }

    #[test]
    fn grants_and_permissions_have_names() {
        assert_eq!(
            Grant::parse_list("permissions, files,permissions"),
            Ok(vec![Grant::Permissions, Grant::Files])
        );
        assert_eq!(Grant::parse_list("uploads,all"), Ok(Grant::ALL.to_vec()));
        for grant in Grant::ALL {
            assert_eq!(Grant::parse_list(grant.name()), Ok(vec![grant]));
        }
        assert!(
            Grant::parse_list("everything")
                .unwrap_err()
                .contains("cannot be granted")
        );
        assert!(Grant::parse_list(" , ").is_err());
        for zone in ["UTC", "America/Sao_Paulo", "Etc/GMT+3"] {
            assert!(valid_time_zone(zone), "{zone}");
        }
        for zone in ["", "/etc/passwd", ":UTC", "../x", "A B", "x;y"] {
            assert!(!valid_time_zone(zone), "{zone}");
        }

        assert_eq!(
            call("browser.permissions", json!({})),
            Ok(Call::Permissions {
                allow: None,
                deny: None,
                clear: false,
                hold: None,
                answer: None
            })
        );
        assert_eq!(
            call(
                "browser.permissions",
                json!({ "allow": "location,camera", "deny": ["screen"], "clear": true })
            ),
            Ok(Call::Permissions {
                allow: Some(vec!["location".to_owned(), "camera".to_owned()]),
                deny: Some(vec!["screen".to_owned()]),
                clear: true,
                hold: None,
                answer: None
            })
        );
        assert!(matches!(
            call("browser.permissions", json!({ "allow": "all" })),
            Ok(Call::Permissions { allow: Some(kinds), .. }) if kinds.len() == PERMISSION_KINDS.len()
        ));
        assert_eq!(
            kind(call("browser.permissions", json!({ "allow": "telepathy" }))),
            ErrorKind::InvalidParams
        );
    }

    #[test]
    fn pictures_traces_and_devices_read_their_parameters() {
        assert_eq!(
            call(
                "page.screenshot",
                json!({ "target": "#logo", "format": "jpeg", "quality": 60 })
            ),
            Ok(Call::Screenshot {
                tab: None,
                full_page: false,
                target: Some(Target::Selector("#logo".to_owned())),
                format: ImageFormat::Jpeg,
                quality: 60,
            })
        );
        assert!(matches!(
            call("page.screenshot", json!({ "format": "webp" })),
            Ok(Call::Screenshot {
                format: ImageFormat::Webp,
                ..
            })
        ));
        assert_eq!(
            [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Webp]
                .map(|format| (format.name(), format.mime())),
            [
                ("png", "image/png"),
                ("jpeg", "image/jpeg"),
                ("webp", "image/webp")
            ]
        );
        assert_eq!(
            call("page.performance", json!({ "reload": true })),
            Ok(Call::Performance {
                tab: None,
                reload: true,
                record: None,
                timeout_ms: DEFAULT_TIMEOUT_MS,
            })
        );
        for (word, start) in [("start", true), ("stop", false)] {
            assert_eq!(
                call("page.performance", json!({ "record": word })),
                Ok(Call::Performance {
                    tab: None,
                    reload: false,
                    record: Some(start),
                    timeout_ms: DEFAULT_TIMEOUT_MS,
                })
            );
        }
        assert_eq!(call("browser.memory", json!({})), Ok(Call::Memory));
        assert_eq!(
            call("page.audit", json!({ "tab": "abcd" })),
            Ok(Call::Audit {
                tab: Some("abcd".to_owned())
            })
        );
        assert_eq!(
            call("browser.trace", json!({ "action": "start" })),
            Ok(Call::Trace { start: true })
        );
        assert_eq!(
            call("browser.trace", json!({ "action": "stop" })),
            Ok(Call::Trace { start: false })
        );
        assert_eq!(
            call(
                "browser.emulate",
                json!({ "scale": "2", "touch": true, "reduced_motion": false,
                        "geolocation": "-19.92, -43.94", "languages": "pt-BR,en" })
            ),
            Ok(Call::Emulate {
                width: None,
                height: None,
                user_agent: None,
                color_scheme: None,
                scale_percent: Some(200),
                touch: Some(true),
                reduced_motion: Some(false),
                geolocation: Some(Some(("-19.92".to_owned(), "-43.94".to_owned()))),
                languages: Some(vec!["pt-BR".to_owned(), "en".to_owned()]),
            })
        );
        assert!(matches!(
            call("browser.emulate", json!({ "scale": 1.5, "geolocation": "off", "languages": [] })),
            Ok(Call::Emulate {
                scale_percent: Some(150),
                geolocation: Some(None),
                languages: Some(languages),
                ..
            }) if languages.is_empty()
        ));
        for (method, params) in [
            (
                "page.screenshot",
                json!({ "target": "#a", "full_page": true }),
            ),
            ("page.screenshot", json!({ "format": "gif" })),
            ("page.screenshot", json!({ "quality": 101 })),
            ("browser.trace", json!({})),
            ("browser.trace", json!({ "action": "pause" })),
            ("browser.emulate", json!({ "scale": 9 })),
            ("browser.emulate", json!({ "scale": "big" })),
            ("browser.emulate", json!({ "geolocation": "91,0" })),
            ("browser.emulate", json!({ "geolocation": "here" })),
            ("browser.emulate", json!({ "languages": "pt_BR!" })),
            ("browser.emulate", json!({ "touch": "yes" })),
        ] {
            assert_eq!(
                kind(call(method, params.clone())),
                ErrorKind::InvalidParams,
                "{method} {params}"
            );
        }
    }

    #[test]
    fn waiting_takes_a_selector_a_text_or_the_load() {
        let condition = |params: Value| match call("page.wait", params) {
            Ok(Call::Wait { condition, .. }) => condition,
            other => panic!("{other:?}"),
        };
        assert_eq!(condition(json!({})), Condition::Load);
        assert_eq!(
            condition(json!({ "selector": "#done" })),
            Condition::Selector("#done".to_owned())
        );
        assert_eq!(
            condition(json!({ "text": "Saved" })),
            Condition::Text("Saved".to_owned())
        );
        assert_eq!(
            condition(json!({ "script": "window.ready" })),
            Condition::Script("window.ready".to_owned())
        );
        for params in [
            json!({ "selector": "a", "text": "b" }),
            json!({ "text": "a", "script": "b" }),
            json!({ "selector": " " }),
            json!({ "text": "" }),
            json!({ "script": "" }),
        ] {
            assert_eq!(kind(call("page.wait", params)), ErrorKind::InvalidParams);
        }
    }

    #[test]
    fn wrong_parameters_are_refused_with_the_reason() {
        for (method, params) in [
            ("session.hello", json!({})),
            ("tabs.select", json!({ "tab": 3 })),
            (
                "tabs.open",
                json!({ "url": "https://a.example", "background": "yes" }),
            ),
            (
                "page.navigate",
                json!({ "url": "https://a.example", "timeout_ms": 0 }),
            ),
            (
                "page.navigate",
                json!({ "url": "https://a.example", "timeout_ms": 300_001 }),
            ),
            (
                "page.navigate",
                json!({ "url": "https://a.example", "timeout_ms": "soon" }),
            ),
            ("page.read", json!({ "format": "pdf" })),
            ("page.read", json!({ "max_chars": 2_000_001 })),
            ("page.evaluate", json!({ "script": "  " })),
            ("page.click", json!({})),
            ("page.click", json!({ "target": "" })),
            ("page.click", json!({ "target": "ref=button" })),
            ("page.fill", json!({ "target": "e1" })),
            ("page.press", json!({ "key": "" })),
            ("page.press", json!({ "key": "a", "target": "css=" })),
        ] {
            let error = call(method, params.clone()).expect_err(method);
            assert_eq!(error.kind, ErrorKind::InvalidParams, "{method} {params}");
            assert!(error.message.ends_with('.'), "{}", error.message);
        }
        assert_eq!(kind(call("page.fly", json!({}))), ErrorKind::UnknownMethod);
    }

    #[test]
    fn targets_are_references_or_selectors() {
        let reference = |text: &str| Target::Reference(text.to_owned());
        let selector = |text: &str| Target::Selector(text.to_owned());
        assert_eq!(Target::parse("e12"), Ok(reference("e12")));
        assert_eq!(Target::parse(" ref=e3 "), Ok(reference("e3")));
        assert_eq!(Target::parse("em"), Ok(selector("em")));
        assert_eq!(Target::parse("e"), Ok(selector("e")));
        assert_eq!(Target::parse("css=e12"), Ok(selector("e12")));
        assert_eq!(
            Target::parse("form > button"),
            Ok(selector("form > button"))
        );
        assert_eq!(Target::parse("120, 340"), Ok(Target::Point(120, 340)));
        assert_eq!(Target::Point(1, 2).to_json(), json!({ "x": 1, "y": 2 }));
        assert_eq!(Target::parse("a,b"), Ok(selector("a,b")));
        assert_eq!(reference("e1").to_json(), json!({ "ref": "e1" }));
        assert_eq!(selector("a").to_json(), json!({ "selector": "a" }));
    }

    #[test]
    fn only_web_addresses_and_the_blank_page_may_be_opened() {
        assert_eq!(
            allowed_address(" https://Example.com/a b "),
            Ok("https://example.com/a%20b".to_owned())
        );
        assert_eq!(
            allowed_address("http://127.0.0.1:9/x?y=1#z"),
            Ok("http://127.0.0.1:9/x?y=1#z".to_owned())
        );
        assert_eq!(allowed_address("about:blank"), Ok("about:blank".to_owned()));
        // What the browser opens only when the person granted it.
        assert_eq!(
            allowed_address("bitter://history"),
            Ok("bitter://history".to_owned())
        );
        assert_eq!(
            allowed_address("file:///etc/hostname"),
            Ok("file:///etc/hostname".to_owned())
        );
        for forbidden in [
            "javascript:alert(1)",
            "data:text/html,<p>x",
            "about:config",
            "view-source:https://example.com",
            "example.com",
            "search words",
            "",
            "http://",
        ] {
            let error = allowed_address(forbidden).expect_err(forbidden);
            assert_eq!(error.kind, ErrorKind::ForbiddenAddress, "{forbidden}");
        }
        assert_eq!(
            kind(call("tabs.open", json!({ "url": "javascript:1" }))),
            ErrorKind::ForbiddenAddress
        );
        assert_eq!(
            kind(call("page.navigate", json!({}))),
            ErrorKind::InvalidParams
        );
    }
}
