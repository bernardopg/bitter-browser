//! A blocking client of the browser's control socket.

use crate::paths::{self, SOCKET_NAME};
use crate::protocol::{
    DEFAULT_TIMEOUT_MS, ErrorKind, MAX_RESPONSE_BYTES, PROTOCOL_VERSION, Request, RpcError,
    parse_response,
};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// How much longer than a call's own timeout the client waits for the
/// answer, so the browser's timeout error arrives first.
const ANSWER_MARGIN: Duration = Duration::from_secs(15);

/// How often a caller that watches a call is asked whether to go on
/// waiting.
pub const WATCH_INTERVAL: Duration = Duration::from_millis(200);

/// Why a call did not return a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientError {
    /// No browser listens for automation in the control directory.
    NotRunning(String),
    /// The connection broke or the browser answered nonsense.
    Connection(String),
    /// The browser refused or failed the call.
    Rpc(RpcError),
    /// The caller stopped waiting for the answer. The connection cannot
    /// be used again: the answer may still arrive on it.
    Cancelled,
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotRunning(reason) | Self::Connection(reason) => f.write_str(reason),
            Self::Rpc(error) => error.fmt(f),
            Self::Cancelled => f.write_str("The call was cancelled."),
        }
    }
}

impl std::error::Error for ClientError {}

/// An open, authenticated connection.
#[derive(Debug)]
pub struct Client {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    next_id: u64,
    /// What the browser said about itself in answer to `session.hello`.
    pub browser: Value,
}

impl Client {
    /// Connects to the browser whose socket and token are in `directory`
    /// and introduces this client as `name`.
    pub fn connect(directory: &Path, name: &str) -> Result<Self, ClientError> {
        Self::connect_as(directory, name, false)
    }

    /// Connects, and with `exclusive` as the only client: the browser
    /// refuses that while others are connected, and refuses others
    /// while this connection lasts.
    pub fn connect_as(directory: &Path, name: &str, exclusive: bool) -> Result<Self, ClientError> {
        Self::connect_in(directory, name, exclusive, None)
    }

    /// Connects in a client context: the connection sees and uses only
    /// the tabs of that context ([`crate::scope`]), which ends with the
    /// last connection that names it.
    pub fn connect_in(
        directory: &Path,
        name: &str,
        exclusive: bool,
        context: Option<&str>,
    ) -> Result<Self, ClientError> {
        let not_running = |detail: String| {
            ClientError::NotRunning(format!(
                "No browser is running with automation on ({detail}). \
                 Start one with `bitter-cli agent start`."
            ))
        };
        let token = paths::read_token(directory)
            .map_err(|error| not_running(format!("no session token: {error}")))?;
        let socket = directory.join(SOCKET_NAME);
        let stream = paths::connect_socket(&socket)
            .map_err(|error| not_running(format!("{}: {error}", socket.display())))?;
        let reader = stream
            .try_clone()
            .map_err(|error| ClientError::Connection(error.to_string()))?;
        let mut client = Self {
            reader: BufReader::new(reader),
            writer: stream,
            next_id: 1,
            browser: Value::Null,
        };
        client.browser = client.call(
            "session.hello",
            json!({
                "token": token,
                "client": name,
                "protocol": PROTOCOL_VERSION,
                "exclusive": exclusive,
                "context": context,
            }),
        )?;
        Ok(client)
    }

    /// Breaks the connection, as a browser that stops does.
    #[cfg(test)]
    pub fn close_for_test(&mut self) {
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
    }

    /// Sends one request and waits for its answer.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        self.call_watched(method, params, &mut || true)
    }

    /// Sends one request and waits for its answer, asking `go_on` every
    /// [`WATCH_INTERVAL`] whether to keep waiting. When it says no, the
    /// call ends with [`ClientError::Cancelled`] and this connection must
    /// be dropped.
    pub fn call_watched(
        &mut self,
        method: &str,
        params: Value,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Value, ClientError> {
        let broken = |error: std::io::Error| {
            ClientError::Connection(format!("The connection to the browser broke: {error}"))
        };
        let wait = params
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_TIMEOUT_MS);
        let deadline = std::time::Instant::now() + Duration::from_millis(wait) + ANSWER_MARGIN;
        self.writer
            .set_read_timeout(Some(WATCH_INTERVAL))
            .map_err(broken)?;
        let id = self.next_id;
        self.next_id += 1;
        let mut line = Request {
            id,
            method: method.to_owned(),
            params,
        }
        .to_line();
        line.push('\n');
        self.writer.write_all(line.as_bytes()).map_err(broken)?;

        // Bytes, not text: a wait can end in the middle of a character.
        let mut answer = Vec::new();
        loop {
            let room = (MAX_RESPONSE_BYTES + 1).saturating_sub(answer.len()) as u64;
            match (&mut self.reader).take(room).read_until(b'\n', &mut answer) {
                Ok(0) if answer.is_empty() => {
                    return Err(ClientError::Connection(
                        "The browser closed the connection.".to_owned(),
                    ));
                }
                Ok(_) => break,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    if !go_on() {
                        return Err(ClientError::Cancelled);
                    }
                    if std::time::Instant::now() >= deadline {
                        return Err(broken(error));
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => return Err(broken(error)),
            }
        }
        if answer.len() > MAX_RESPONSE_BYTES {
            return Err(ClientError::Rpc(RpcError::new(
                ErrorKind::TooLarge,
                "The browser's answer is larger than the protocol allows.",
            )));
        }
        let text = String::from_utf8_lossy(&answer);
        let (answered, outcome) =
            parse_response(text.trim_end()).map_err(ClientError::Connection)?;
        match outcome {
            // An error without an id answers a request the browser could
            // not read: it is the answer to this one.
            Err(error) if answered.is_none() || answered == Some(id) => {
                Err(ClientError::Rpc(error))
            }
            Ok(result) if answered == Some(id) => Ok(result),
            _ => Err(ClientError::Connection(format!(
                "The browser answered request {answered:?} instead of {id}."
            ))),
        }
    }
}

/// A stand-in for the browser, for the tests of this crate.
#[cfg(test)]
pub mod testing {
    use super::*;
    use crate::protocol::response_line;
    use std::os::unix::net::UnixListener;
    use std::sync::{Arc, Mutex};

    type Handler = dyn Fn(&str, &Value) -> Result<Value, RpcError> + Send + Sync;

    /// Listens on a socket in a temporary control directory and answers
    /// with `handler`. It checks the token like the browser does.
    pub struct FakeBrowser {
        path: std::path::PathBuf,
        /// Removes the temporary directory at the end.
        _directory: Option<tempfile::TempDir>,
        calls: Arc<Mutex<Vec<(String, Value)>>>,
    }

    impl FakeBrowser {
        pub fn start(
            handler: impl Fn(&str, &Value) -> Result<Value, RpcError> + Send + Sync + 'static,
        ) -> Self {
            let directory = tempfile::tempdir().unwrap();
            let mut browser = Self::start_in(directory.path(), handler);
            browser._directory = Some(directory);
            browser
        }

        /// The same, in a control directory that exists.
        pub fn start_in(
            directory: &Path,
            handler: impl Fn(&str, &Value) -> Result<Value, RpcError> + Send + Sync + 'static,
        ) -> Self {
            paths::write_token(directory, "secret").unwrap();
            let listener = UnixListener::bind(directory.join(SOCKET_NAME)).unwrap();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let (log, handler): (_, Arc<Handler>) = (calls.clone(), Arc::new(handler));
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { break };
                    let (log, handler) = (log.clone(), handler.clone());
                    std::thread::spawn(move || serve(stream, &log, handler.as_ref()));
                }
            });
            Self {
                path: directory.to_owned(),
                _directory: None,
                calls,
            }
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        /// The calls answered so far, without `session.hello`.
        pub fn calls(&self) -> Vec<(String, Value)> {
            self.calls.lock().unwrap().clone()
        }
    }

    fn serve(stream: UnixStream, log: &Mutex<Vec<(String, Value)>>, handler: &Handler) {
        let mut writer = stream.try_clone().unwrap();
        let mut greeted = false;
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { return };
            let (id, outcome) = match Request::parse(&line) {
                Err((id, error)) => (id, Err(error)),
                Ok(request) if request.method == "session.hello" => {
                    greeted = request.params["token"] == "secret";
                    let outcome = if greeted {
                        Ok(json!({ "protocol": PROTOCOL_VERSION, "browser": "test" }))
                    } else {
                        Err(RpcError::new(ErrorKind::Unauthorized, "Wrong token."))
                    };
                    (Some(request.id), outcome)
                }
                Ok(request) if !greeted => (
                    Some(request.id),
                    Err(RpcError::new(ErrorKind::Unauthorized, "Say hello first.")),
                ),
                Ok(request) => {
                    log.lock()
                        .unwrap()
                        .push((request.method.clone(), request.params.clone()));
                    (Some(request.id), handler(&request.method, &request.params))
                }
            };
            let mut answer = response_line(id, &outcome);
            answer.push('\n');
            if writer.write_all(answer.as_bytes()).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::FakeBrowser;
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn a_watched_call_ends_when_its_caller_stops_waiting() {
        let browser = FakeBrowser::start(|method, _| {
            if method == "page.wait" {
                std::thread::sleep(Duration::from_millis(900));
            }
            Ok(json!({ "done": method }))
        });
        let mut client = Client::connect(browser.path(), "test").unwrap();
        // Asked every interval, and it goes on while the answer is yes.
        let mut asked = 0;
        let answer = client.call_watched("page.wait", json!({}), &mut || {
            asked += 1;
            true
        });
        assert_eq!(answer, Ok(json!({ "done": "page.wait" })));
        assert!(asked >= 2, "{asked}");
        let started = std::time::Instant::now();
        assert_eq!(
            client.call_watched("page.wait", json!({}), &mut || false),
            Err(ClientError::Cancelled)
        );
        assert!(started.elapsed() < Duration::from_millis(700));
        assert_eq!(
            ClientError::Cancelled.to_string(),
            "The call was cancelled."
        );
    }

    #[test]
    fn calls_reach_the_browser_and_bring_back_results_and_errors() {
        let browser = FakeBrowser::start(|method, params| match method {
            "tabs.list" => Ok(json!({ "tabs": [] })),
            "tabs.select" => Err(RpcError::new(
                ErrorKind::NoSuchTab,
                format!("No tab {}.", params["tab"]),
            )),
            _ => Ok(Value::Null),
        });
        let mut client = Client::connect(browser.path(), "test").unwrap();
        assert_eq!(client.browser["browser"], "test");
        assert_eq!(
            client.call("tabs.list", json!({})),
            Ok(json!({ "tabs": [] }))
        );
        let error = client
            .call("tabs.select", json!({ "tab": "t9" }))
            .unwrap_err();
        assert_eq!(
            error,
            ClientError::Rpc(RpcError::new(ErrorKind::NoSuchTab, "No tab \"t9\"."))
        );
        assert_eq!(error.to_string(), "No tab \"t9\". (no_such_tab)");
        assert_eq!(
            browser.calls(),
            [
                ("tabs.list".to_owned(), json!({})),
                ("tabs.select".to_owned(), json!({ "tab": "t9" })),
            ]
        );
    }

    #[test]
    fn a_missing_browser_or_a_wrong_token_is_reported() {
        let empty = tempfile::tempdir().unwrap();
        let error = Client::connect(empty.path(), "test").unwrap_err();
        assert!(matches!(error, ClientError::NotRunning(_)), "{error:?}");
        assert!(error.to_string().contains("bitter-cli agent start"));

        // A token without a socket: the browser is gone.
        paths::write_token(empty.path(), "secret").unwrap();
        let error = Client::connect(empty.path(), "test").unwrap_err();
        assert!(matches!(error, ClientError::NotRunning(_)), "{error:?}");

        let browser = FakeBrowser::start(|_, _| Ok(Value::Null));
        paths::write_token(browser.path(), "guess").unwrap();
        assert_eq!(
            Client::connect(browser.path(), "test").unwrap_err(),
            ClientError::Rpc(RpcError::new(ErrorKind::Unauthorized, "Wrong token."))
        );
    }

    /// A server that sends `answer` to every line it reads.
    fn scripted(answer: &'static [u8]) -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        paths::write_token(directory.path(), "secret").unwrap();
        let listener = UnixListener::bind(directory.path().join(SOCKET_NAME)).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let stream = stream.unwrap();
                let mut writer = stream.try_clone().unwrap();
                for _ in BufReader::new(stream).lines() {
                    if writer.write_all(answer).is_err() {
                        break;
                    }
                    if answer.is_empty() {
                        break;
                    }
                }
            }
        });
        directory
    }

    #[test]
    fn a_broken_connection_or_answer_is_a_connection_error() {
        for (answer, expected) in [
            (&b""[..], "closed the connection"),
            (&b"nonsense\n"[..], "not JSON"),
            (&b"{\"id\":99,\"result\":1}\n"[..], "instead of 1"),
        ] {
            let directory = scripted(answer);
            let error = Client::connect(directory.path(), "test").unwrap_err();
            assert!(
                matches!(&error, ClientError::Connection(text) if text.contains(expected)),
                "{error:?}"
            );
        }
        // An error without an id answers the request that was sent.
        let directory = scripted(b"{\"id\":null,\"error\":{\"code\":-32700,\"message\":\"bad\",\"data\":{\"kind\":\"parse_error\"}}}\n");
        assert_eq!(
            Client::connect(directory.path(), "test").unwrap_err(),
            ClientError::Rpc(RpcError::new(ErrorKind::ParseError, "bad"))
        );
    }
}
