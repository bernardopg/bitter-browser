//! The MCP server over HTTP on loopback: the Streamable HTTP transport.
//!
//! A client sends each message as a `POST` to `/mcp`. The answer is JSON
//! in the response; a client that accepts `text/event-stream` and sends a
//! progress token gets a stream instead, with progress messages while the
//! call runs and the answer as its last event. A client that closes the
//! connection cancels its call. A `GET` that accepts `text/event-stream`
//! opens the stream of messages the server sends by itself: there the
//! client hears when a resource it subscribed to changes. A thread of its
//! own, with its own connection to the browser, serves every such stream.
//!
//! Several requests are served at once, each worker with a connection to
//! the browser of its own.
//!
//! The server listens on 127.0.0.1 only and asks for a bearer token with
//! every request. It also checks the `Host` and `Origin` headers, so a
//! web page that makes the browser of the same machine send a request
//! here (DNS rebinding) is refused even before the token is.

use crate::mcp::{Server, SharedSubscriptions};
use crate::paths;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

/// The path of the endpoint.
pub const ENDPOINT: &str = "/mcp";
/// The file with the token, in the control directory.
pub const TOKEN_NAME: &str = "mcp-http.token";
/// The largest request body.
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
/// The largest request head.
const MAX_HEAD_BYTES: usize = 16 * 1024;
/// How long a client may take to send its request.
const READ_TIMEOUT: Duration = Duration::from_secs(15);

/// A request as far as this server reads it.
#[derive(Debug, Default)]
struct HttpRequest {
    method: String,
    path: String,
    host: Option<String>,
    origin: Option<String>,
    authorization: Option<String>,
    content_type: Option<String>,
    accept: Option<String>,
    body: Vec<u8>,
}

/// Why a request could not be read: the status to answer with.
type Refusal = (u16, &'static str);

fn read_request(stream: &mut BufReader<&TcpStream>) -> Result<HttpRequest, Refusal> {
    let mut request = HttpRequest::default();
    let mut head = 0;
    let mut length = 0usize;
    let mut first = true;
    loop {
        let mut line = String::new();
        let read = stream
            .take((MAX_HEAD_BYTES - head) as u64 + 1)
            .read_line(&mut line)
            .map_err(|_| (400, "The request could not be read."))?;
        head += read;
        if read == 0 || head > MAX_HEAD_BYTES {
            return Err((431, "The request head is too large or incomplete."));
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if first {
            let mut parts = line.split(' ');
            let (Some(method), Some(target), Some(version)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return Err((400, "The request line is not HTTP."));
            };
            if !version.starts_with("HTTP/1.") {
                return Err((400, "The request line is not HTTP/1."));
            }
            request.method = method.to_owned();
            request.path = target.split('?').next().unwrap_or("").to_owned();
            first = false;
            continue;
        }
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err((400, "A header line has no colon."));
        };
        let value = value.trim().to_owned();
        match name.trim().to_ascii_lowercase().as_str() {
            "host" => request.host = Some(value),
            "origin" => request.origin = Some(value),
            "authorization" => request.authorization = Some(value),
            "content-type" => request.content_type = Some(value),
            "accept" => request.accept = Some(value),
            "content-length" => {
                length = value
                    .parse()
                    .map_err(|_| (400, "Content-Length is not a number."))?;
            }
            "transfer-encoding" => {
                return Err((501, "Send the body with Content-Length, not in chunks."));
            }
            _ => {}
        }
    }
    if length > MAX_BODY_BYTES {
        return Err((413, "The request body is larger than 4 MiB."));
    }
    request.body = vec![0; length];
    stream
        .read_exact(&mut request.body)
        .map_err(|_| (400, "The request body is shorter than its Content-Length."))?;
    Ok(request)
}

/// Whether a `Host` or `Origin` value names this machine itself.
fn is_loopback(authority: &str) -> bool {
    let host = match authority.strip_prefix('[') {
        // An IPv6 address in brackets, with or without a port.
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => authority
            .rsplit_once(':')
            .map_or(authority, |(host, port)| {
                if port.chars().all(|c| c.is_ascii_digit()) {
                    host
                } else {
                    authority
                }
            }),
    };
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// What a request is answered with: the status, extra headers and the
/// JSON body, if any.
struct HttpResponse {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Option<Value>,
}

impl HttpResponse {
    fn refusal(status: u16, message: &str) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Some(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32600, "message": message },
            })),
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        _ => "Error",
    }
}

/// What an admitted request asks for.
enum Admitted<'r> {
    /// Messages to answer: the body as text.
    Messages(&'r str),
    /// The stream of the server's own messages.
    Stream,
}

/// How often an open event stream hears that the server is still there.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// Whether the client takes an event stream.
fn accepts_stream(request: &HttpRequest) -> bool {
    request.accept.as_deref().is_some_and(|accept| {
        accept.split(',').any(|kind| {
            kind.split(';')
                .next()
                .is_some_and(|kind| kind.trim() == "text/event-stream")
        })
    })
}

/// Whether the request may be answered at all, and what it asks for.
/// Otherwise, what to refuse it with.
fn admit<'r>(token: &str, request: &'r HttpRequest) -> Result<Admitted<'r>, HttpResponse> {
    let refused = |response: HttpResponse| Err(response);
    // Before the token: a page of another site must learn nothing here,
    // not even whether its token was right.
    if !request.host.as_deref().is_some_and(is_loopback) {
        return refused(HttpResponse::refusal(
            403,
            "This server answers requests to this machine only.",
        ));
    }
    if let Some(origin) = &request.origin {
        let local = origin.split_once("://").is_some_and(|(scheme, authority)| {
            matches!(scheme, "http" | "https") && is_loopback(authority)
        });
        if !local {
            return refused(HttpResponse::refusal(
                403,
                "Requests from web pages of other sites are refused.",
            ));
        }
    }
    let given = request
        .authorization
        .as_deref()
        .and_then(|value| {
            let (scheme, token) = value.split_once(' ')?;
            scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
        })
        .unwrap_or("");
    if !paths::same_token(token, given) {
        let mut response = HttpResponse::refusal(
            401,
            "Send the token of this server as `Authorization: Bearer TOKEN`.",
        );
        response.headers.push((
            "WWW-Authenticate",
            "Bearer realm=\"bitter-browser\"".to_owned(),
        ));
        return refused(response);
    }
    if request.path != ENDPOINT {
        return refused(HttpResponse::refusal(
            404,
            "The endpoint of this server is /mcp.",
        ));
    }
    if request.method == "GET" && accepts_stream(request) {
        return Ok(Admitted::Stream);
    }
    if request.method != "POST" {
        // No session to end.
        let mut response = HttpResponse::refusal(
            405,
            "Send messages with POST, or open the event stream with a GET that accepts \
             text/event-stream.",
        );
        response.headers.push(("Allow", "GET, POST".to_owned()));
        return refused(response);
    }
    let json_body = request.content_type.as_deref().is_some_and(|kind| {
        kind.split(';')
            .next()
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
    });
    if !json_body {
        return refused(HttpResponse::refusal(
            415,
            "The body must be application/json.",
        ));
    }
    std::str::from_utf8(&request.body)
        .map(Admitted::Messages)
        .or_else(|_| refused(HttpResponse::refusal(400, "The body is not UTF-8.")))
}

/// Whether the client on this connection is gone: it closed its side.
fn has_left(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return false;
    }
    let left = matches!(stream.peek(&mut [0u8; 1]), Ok(0));
    let _ = stream.set_nonblocking(false);
    left
}

/// One event of a stream: a JSON-RPC message.
fn event(message: &str) -> String {
    format!("event: message\ndata: {message}\n\n")
}

/// Answers a request as a stream: progress while the call runs, then
/// the answer, each as an event.
fn stream_answer(server: &mut Server, stream: &mut TcpStream, text: &str) -> std::io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
          Connection: close\r\n\r\n",
    )?;
    stream.flush()?;
    let mut reported = 0;
    let mut failed = None;
    let watched = stream.try_clone()?;
    let answer = server.handle_watched(text, &mut |_, token, elapsed| {
        if has_left(&watched) {
            return false;
        }
        let due = elapsed.as_secs() / crate::mcp::PROGRESS_INTERVAL.as_secs();
        if let Some(token) = token.filter(|_| due > reported) {
            reported = due;
            let note = json!({
                "jsonrpc": "2.0",
                "method": "notifications/progress",
                "params": {
                    "progressToken": token,
                    "progress": elapsed.as_secs(),
                    "message": format!("The browser is still working ({} s).", elapsed.as_secs()),
                },
            });
            let sent = (&watched)
                .write_all(event(&note.to_string()).as_bytes())
                .and_then(|()| (&watched).flush());
            if let Err(error) = sent {
                failed = Some(error);
                return false;
            }
        }
        true
    });
    if let Some(error) = failed {
        return Err(error);
    }
    if let Some(answer) = answer {
        stream.write_all(event(&answer).as_bytes())?;
    }
    stream.flush()
}

/// Whether the request asks for its answer as a stream: the client
/// takes one, and the one message it sends carries a progress token.
fn wants_stream(request: &HttpRequest, text: &str) -> bool {
    accepts_stream(request)
        && serde_json::from_str::<Value>(text)
            .is_ok_and(|message| !message["params"]["_meta"]["progressToken"].is_null())
}

/// Answers the messages of one request as JSON. A client that leaves
/// while a call runs ends that call.
fn respond(server: &mut Server, stream: &TcpStream, text: &str) -> HttpResponse {
    let mut handle = |line: &str| server.handle_watched(line, &mut |_, _, _| !has_left(stream));
    // One message, or the list of messages of the older revisions.
    let batch: Option<Vec<Value>> = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|message| message.as_array().cloned());
    let answers: Vec<Value> = match &batch {
        Some(messages) => messages
            .iter()
            .filter_map(|message| handle(&message.to_string()))
            .collect::<Vec<String>>(),
        None => handle(text).into_iter().collect(),
    }
    .iter()
    .filter_map(|answer| serde_json::from_str(answer).ok())
    .collect();
    let body = match (batch.is_some(), answers.len()) {
        // Only notifications and responses: nothing to answer.
        (_, 0) => None,
        (false, _) => answers.into_iter().next(),
        (true, _) => Some(Value::Array(answers)),
    };
    HttpResponse {
        status: if body.is_some() { 200 } else { 202 },
        headers: Vec::new(),
        body,
    }
}

fn write_response(stream: &mut TcpStream, response: &HttpResponse) -> std::io::Result<()> {
    let body = response
        .body
        .as_ref()
        .map(Value::to_string)
        .unwrap_or_default();
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
        response.status,
        reason(response.status),
        body.len()
    );
    if response.body.is_some() {
        head.push_str("Content-Type: application/json\r\n");
    }
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

/// Makes the token of this server and writes it, for its owner only, to
/// the control directory. Returns the token and the file.
pub fn new_token(directory: &std::path::Path) -> std::io::Result<(String, std::path::PathBuf)> {
    use std::os::unix::fs::OpenOptionsExt;
    paths::prepare_dir(directory)?;
    let token = paths::new_token()?;
    let path = directory.join(TOKEN_NAME);
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?
        .write_all(token.as_bytes())?;
    Ok((token, path))
}

/// Listens on the loopback address, on `port` or on any free one.
pub fn listen(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
}

/// How many requests are served at once, each with a connection to the
/// browser of its own.
pub const WORKERS: usize = 4;

/// Serves one connection. An event stream is handed to `streams`.
fn serve_one(
    server: &mut Server,
    mut stream: TcpStream,
    token: &str,
    streams: Option<&mpsc::Sender<TcpStream>>,
) {
    // One slow client must not hold a worker for ever.
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
    let request = read_request(&mut BufReader::new(&stream));
    let response = match &request {
        Ok(request) => match admit(token, request) {
            Ok(Admitted::Stream) if streams.is_none() => {
                let mut response = HttpResponse::refusal(
                    405,
                    "This server has the browser to itself (--exclusive): it opens no event \
                     stream. Send messages with POST.",
                );
                response.headers.push(("Allow", "POST".to_owned()));
                response
            }
            Ok(Admitted::Stream) => {
                let opened = stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                          Cache-Control: no-store\r\nConnection: close\r\n\r\n",
                    )
                    .and_then(|()| stream.flush());
                if let (Ok(()), Some(streams)) = (opened, streams) {
                    let _ = streams.send(stream);
                }
                return;
            }
            Ok(Admitted::Messages(text)) if wants_stream(request, text) => {
                // A client that left gets no answer.
                let _ = stream_answer(server, &mut stream, text);
                let _ = stream.shutdown(std::net::Shutdown::Both);
                return;
            }
            Ok(Admitted::Messages(text)) => respond(server, &stream, text),
            Err(refusal) => refusal,
        },
        Err((status, message)) => HttpResponse::refusal(*status, message),
    };
    // A client that left gets no answer; the next one is served.
    let _ = write_response(&mut stream, &response);
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// Serves the event streams that `streams` hands over: every
/// `SUBSCRIPTION_INTERVAL` it looks at the resources subscribed to and
/// tells every stream which changed. Returns when no stream is open and
/// no more can come.
fn serve_streams(
    mut server: Server,
    streams: &mpsc::Receiver<TcpStream>,
    shared: &SharedSubscriptions,
) {
    let mut open: Vec<TcpStream> = Vec::new();
    let mut quiet_since = std::time::Instant::now();
    loop {
        let wait = if open.is_empty() {
            Duration::from_secs(3600)
        } else {
            crate::mcp::SUBSCRIPTION_INTERVAL
        };
        match streams.recv_timeout(wait) {
            Ok(stream) => {
                let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
                open.push(stream);
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) if open.is_empty() => return,
            Err(_) => {}
        }
        open.retain(|stream| !has_left(stream));
        if open.is_empty() {
            continue;
        }
        let uris: Vec<&'static str> = shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .copied()
            .collect();
        let mut events = String::new();
        for uri in server.follow(&uris) {
            let note = json!({
                "jsonrpc": "2.0",
                "method": "notifications/resources/updated",
                "params": { "uri": uri },
            });
            events.push_str(&event(&note.to_string()));
        }
        if events.is_empty() && quiet_since.elapsed() >= KEEP_ALIVE {
            // A comment: proxies and clients see the stream is alive.
            events.push_str(": still here\n\n");
        }
        if events.is_empty() {
            continue;
        }
        quiet_since = std::time::Instant::now();
        open.retain_mut(|stream| {
            stream
                .write_all(events.as_bytes())
                .and_then(|()| stream.flush())
                .is_ok()
        });
    }
}

/// Answers requests with `workers` at once, each with a server of its
/// own from `make`, for as long as the process runs. One more server from
/// `make` serves the event streams. With a `limit`, one worker serves
/// that many connections and returns once its streams have ended: for
/// tests. Without `event_stream` (a client that must have the browser to
/// itself has one connection only), no stream is opened and resources
/// cannot be subscribed to.
pub fn serve<'a>(
    make: &(dyn Fn() -> Server<'a> + Sync),
    listener: &TcpListener,
    token: &str,
    workers: usize,
    limit: Option<usize>,
    event_stream: bool,
) -> std::io::Result<()> {
    let shared = SharedSubscriptions::default();
    let (streams, waiting) = mpsc::channel::<TcpStream>();
    let server = || {
        let mut server = make();
        if event_stream {
            server.share_subscriptions(shared.clone());
        }
        server
    };
    std::thread::scope(|scope| {
        let server = &server;
        let shared = &shared;
        let stream_server = scope.spawn(move || {
            if event_stream {
                serve_streams(server(), &waiting, shared);
            }
        });
        if let Some(limit) = limit {
            let mut worker = server();
            for _ in 0..limit {
                let (stream, _) = listener.accept()?;
                serve_one(&mut worker, stream, token, event_stream.then_some(&streams));
            }
            drop(streams);
            let _ = stream_server.join();
            return Ok(());
        }
        let running: Vec<_> = (0..workers.max(1))
            .map(|_| {
                let streams = streams.clone();
                scope.spawn(move || -> std::io::Result<()> {
                    let mut worker = server();
                    loop {
                        let (stream, _) = listener.accept()?;
                        serve_one(&mut worker, stream, token, event_stream.then_some(&streams));
                    }
                })
            })
            .collect();
        drop(streams);
        for worker in running {
            worker.join().unwrap_or(Ok(()))?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Client;
    use crate::client::testing::FakeBrowser;
    use crate::mcp::Options;
    use std::time::Duration;

    /// Sends raw requests to a server and returns the status, the head
    /// and the body of each answer.
    fn exchange(requests: Vec<String>) -> Vec<(u16, String, Value)> {
        let browser = FakeBrowser::start(|method, _| match method {
            "tabs.list" => Ok(json!({ "tabs": [
                { "id": "t1", "title": "One", "url": "https://one.example/", "active": true },
            ] })),
            _ => Ok(Value::Null),
        });
        let listener = listen(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = requests.len();
        let client = std::thread::spawn(move || {
            requests
                .into_iter()
                .map(|request| {
                    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                    stream
                        .write_all(request.replace("PORT", &port.to_string()).as_bytes())
                        .unwrap();
                    // The request is whole: a server that waits for more
                    // of it learns at once that none comes.
                    stream.shutdown(std::net::Shutdown::Write).unwrap();
                    let mut answer = String::new();
                    stream.read_to_string(&mut answer).unwrap();
                    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
                    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
                    (
                        status,
                        head.to_owned(),
                        serde_json::from_str(body).unwrap_or(Value::Null),
                    )
                })
                .collect()
        });
        let path = browser.path().to_owned();
        let make = || {
            let path = path.clone();
            Server::new(Options::default(), move || Client::connect(&path, "mcp"))
        };
        serve(&make, &listener, "s3cret", 1, Some(count), true).unwrap();
        client.join().unwrap()
    }

    fn post(headers: &str, body: &str) -> String {
        format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:PORT\r\n{headers}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    const AUTHORIZED: &str = "Authorization: Bearer s3cret\r\nContent-Type: application/json\r\n";

    #[test]
    fn messages_are_posted_and_answered_as_json() {
        let call = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                           "params": { "name": "browser_tabs" } });
        let answers = exchange(vec![
            post(
                AUTHORIZED,
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
            ),
            post(AUTHORIZED, &call.to_string()),
            // A notification is accepted without an answer.
            post(
                AUTHORIZED,
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            ),
            // The list of messages of the older revisions.
            post(
                "authorization: bearer s3cret\r\nContent-Type: application/json; charset=utf-8\r\n",
                r#"[{"jsonrpc":"2.0","id":3,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/x"},{"jsonrpc":"2.0","id":4,"method":"ping"}]"#,
            ),
            post(AUTHORIZED, "{"),
        ]);
        let (status, head, body) = &answers[0];
        assert_eq!(*status, 200);
        assert!(head.contains("Content-Type: application/json"), "{head}");
        assert!(head.contains("Connection: close"), "{head}");
        assert_eq!(body["result"]["serverInfo"]["name"], "bitter-browser");
        assert!(
            answers[1].2["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("t1  One")
        );
        assert_eq!((answers[2].0, &answers[2].2), (202, &Value::Null));
        assert!(answers[2].1.contains("Content-Length: 0"));
        assert_eq!(
            answers[3].2,
            json!([
                { "jsonrpc": "2.0", "id": 3, "result": {} },
                { "jsonrpc": "2.0", "id": 4, "result": {} },
            ])
        );
        // A broken message is a JSON-RPC error, as on the other transport.
        assert_eq!(answers[4].0, 200);
        assert_eq!(answers[4].2["error"]["code"], -32700);
    }

    /// A browser whose waits take a while, and that says when one was
    /// given up.
    fn slow_browser(
        wait: Duration,
    ) -> (FakeBrowser, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        let browser = FakeBrowser::start(move |method, _| {
            log.lock().unwrap().push(method.to_owned());
            if method == "page.wait" {
                std::thread::sleep(wait);
            }
            Ok(json!({ "message": format!("{method} done") }))
        });
        (browser, seen)
    }

    fn wait_call(token: Option<&str>) -> String {
        let mut params = json!({ "name": "browser_wait", "arguments": { "text": "x" } });
        if let Some(token) = token {
            params["_meta"] = json!({ "progressToken": token });
        }
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": params }).to_string()
    }

    #[test]
    fn a_call_with_a_progress_token_is_answered_as_a_stream() {
        let (browser, _) = slow_browser(Duration::from_millis(2600));
        let listener = listen(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = std::thread::spawn(move || {
            let send = |request: String| {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                stream
                    .write_all(request.replace("PORT", &port.to_string()).as_bytes())
                    .unwrap();
                let mut answer = String::new();
                stream.read_to_string(&mut answer).unwrap();
                answer
            };
            let stream = "Accept: application/json, text/event-stream\r\n";
            [
                send(post(
                    &format!("{AUTHORIZED}{stream}"),
                    &wait_call(Some("p-9")),
                )),
                // Without a token, or without taking a stream, plain JSON.
                send(post(
                    &format!("{AUTHORIZED}{stream}"),
                    r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
                )),
                send(post(
                    AUTHORIZED,
                    r#"{"jsonrpc":"2.0","id":2,"method":"ping","params":{"_meta":{"progressToken":1}}}"#,
                )),
            ]
        });
        let path = browser.path().to_owned();
        let make = || {
            let path = path.clone();
            Server::new(Options::default(), move || Client::connect(&path, "mcp"))
        };
        serve(&make, &listener, "s3cret", 1, Some(3), true).unwrap();
        let [streamed, plain, untaken] = client.join().unwrap();

        let (head, body) = streamed.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert!(head.contains("Content-Type: text/event-stream"), "{head}");
        let events: Vec<Value> = body
            .split("\n\n")
            .filter(|event| !event.is_empty())
            .map(|event| {
                let (kind, data) = event.split_once('\n').unwrap();
                assert_eq!(kind, "event: message");
                serde_json::from_str(data.strip_prefix("data: ").unwrap()).unwrap()
            })
            .collect();
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(events[0]["method"], "notifications/progress");
        assert_eq!(events[0]["params"]["progressToken"], "p-9");
        assert_eq!(events[1]["id"], 7);
        assert_eq!(events[1]["result"]["content"][0]["text"], "page.wait done");
        for answer in [plain, untaken] {
            assert!(
                answer.contains("Content-Type: application/json"),
                "{answer}"
            );
            assert!(answer.ends_with(r#""result":{}}"#), "{answer}");
        }
    }

    #[test]
    fn a_client_that_leaves_ends_its_call_and_requests_are_served_at_once() {
        let (browser, seen) = slow_browser(Duration::from_millis(1500));
        let listener = listen(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let path = browser.path().to_owned();
        let make = move || {
            let path = path.clone();
            Server::new(Options::default(), move || Client::connect(&path, "mcp"))
        };
        // The workers run for as long as the process: the test leaves
        // them when it is done.
        let (listening, token) = (listener.try_clone().unwrap(), "s3cret");
        std::thread::spawn(move || {
            let make = make;
            let _ = serve(&make, &listening, token, 3, None, true);
        });
        let request = |body: String| {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .write_all(
                    post(AUTHORIZED, &body)
                        .replace("PORT", &port.to_string())
                        .as_bytes(),
                )
                .unwrap();
            stream
        };
        let finish = |mut stream: TcpStream| {
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            answer
        };

        // Three waits of a second and a half, together, in about that
        // time and not three times it.
        let started = std::time::Instant::now();
        let waits: Vec<TcpStream> = (0..3).map(|_| request(wait_call(None))).collect();
        for stream in waits {
            assert!(finish(stream).contains("page.wait done"));
        }
        assert!(
            started.elapsed() < Duration::from_millis(3500),
            "{:?}",
            started.elapsed()
        );

        // A client that goes away is not waited for: the worker is free
        // for the next request before the browser's wait would end.
        let started = std::time::Instant::now();
        for _ in 0..3 {
            drop(request(wait_call(None)));
        }
        std::thread::sleep(Duration::from_millis(400));
        let ping = finish(request(
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_owned(),
        ));
        assert!(ping.ends_with(r#""result":{}}"#), "{ping}");
        assert!(
            started.elapsed() < Duration::from_millis(1400),
            "{:?}",
            started.elapsed()
        );
        assert!(seen.lock().unwrap().len() >= 6);
    }

    #[test]
    fn a_subscribed_resource_is_announced_on_the_event_stream() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static TABS: AtomicU64 = AtomicU64::new(1);
        let browser = FakeBrowser::start(|method, _| match method {
            "tabs.list" => {
                let count = TABS.load(Ordering::SeqCst);
                let tabs: Vec<Value> = (0..count)
                    .map(|index| json!({ "id": format!("t{index}"), "title": "T", "url": "https://a.example/", "active": index == 0 }))
                    .collect();
                Ok(json!({ "tabs": tabs }))
            }
            _ => Ok(Value::Null),
        });
        let listener = listen(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let path = browser.path().to_owned();
        let server = std::thread::spawn(move || {
            let make = || {
                let path = path.clone();
                Server::new(Options::default(), move || Client::connect(&path, "mcp"))
            };
            serve(&make, &listener, "s3cret", 1, Some(3), true).unwrap();
        });
        let send = |request: String| {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .write_all(request.replace("PORT", &port.to_string()).as_bytes())
                .unwrap();
            stream
        };
        // The capability is on offer over HTTP too.
        let mut hello = send(post(
            AUTHORIZED,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{}}}"#,
        ));
        hello.shutdown(std::net::Shutdown::Write).unwrap();
        let mut answer = String::new();
        hello.read_to_string(&mut answer).unwrap();
        assert!(answer.contains(r#""subscribe":true"#), "{answer}");
        // The stream opens; then the client subscribes.
        let mut events = send(format!(
            "GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{AUTHORIZED}\
             Accept: text/event-stream\r\n\r\n"
        ));
        let mut subscribed = send(post(
            AUTHORIZED,
            r#"{"jsonrpc":"2.0","id":2,"method":"resources/subscribe","params":{"uri":"bitter-agent://tabs"}}"#,
        ));
        subscribed.shutdown(std::net::Shutdown::Write).unwrap();
        let mut answer = String::new();
        subscribed.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        // The tabs change: the stream says so.
        std::thread::sleep(crate::mcp::SUBSCRIPTION_INTERVAL + Duration::from_millis(500));
        TABS.store(2, Ordering::SeqCst);
        events
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut seen = String::new();
        let mut buffer = [0u8; 4096];
        while !seen.contains("notifications/resources/updated") {
            let read = events.read(&mut buffer).unwrap();
            assert!(read > 0, "{seen}");
            seen.push_str(&String::from_utf8_lossy(&buffer[..read]));
        }
        assert!(
            seen.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream"),
            "{seen}"
        );
        assert!(seen.contains(r#""uri":"bitter-agent://tabs""#), "{seen}");
        drop(events);
        server.join().unwrap();
    }

    #[test]
    fn requests_without_the_token_or_from_elsewhere_are_refused() {
        let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let json = "Content-Type: application/json\r\n";
        let from = |host: &str, extra: &str| {
            format!(
                "POST /mcp HTTP/1.1\r\nHost: {host}\r\n{AUTHORIZED}{extra}Content-Length: {}\r\n\r\n{ping}",
                ping.len()
            )
        };
        let answers = exchange(vec![
            post(json, ping),
            post(&format!("Authorization: Bearer wrong\r\n{json}"), ping),
            post(&format!("Authorization: Basic s3cret\r\n{json}"), ping),
            // A page of another site, by its name or through a name that
            // points here.
            from("127.0.0.1:PORT", "Origin: https://evil.example\r\n"),
            from("evil.example:PORT", ""),
            from("127.0.0.1:PORT", "Origin: null\r\n"),
            // A page of this machine may ask.
            from("localhost:PORT", "Origin: http://localhost:3000\r\n"),
            from("[::1]:PORT", "Origin: http://[::1]:3000\r\n"),
            format!(
                "POST /other HTTP/1.1\r\nHost: localhost\r\n{AUTHORIZED}Content-Length: 0\r\n\r\n"
            ),
            format!("GET /mcp HTTP/1.1\r\nHost: localhost\r\n{AUTHORIZED}\r\n"),
            format!("DELETE /mcp HTTP/1.1\r\nHost: localhost\r\n{AUTHORIZED}\r\n"),
            post(
                "Authorization: Bearer s3cret\r\nContent-Type: text/plain\r\n",
                ping,
            ),
            post("Authorization: Bearer s3cret\r\n", ping),
            "POST /mcp HTTP/1.1\r\nAuthorization: Bearer s3cret\r\n\r\n".to_owned(),
        ]);
        let statuses: Vec<u16> = answers.iter().map(|answer| answer.0).collect();
        assert_eq!(
            statuses,
            [
                401, 401, 401, 403, 403, 403, 200, 200, 404, 405, 405, 415, 415, 403
            ]
        );
        assert!(
            answers[0].1.contains("WWW-Authenticate: Bearer"),
            "{}",
            answers[0].1
        );
        assert!(
            answers[9].1.contains("Allow: GET, POST"),
            "{}",
            answers[9].1
        );
        // A refusal says why, as a JSON-RPC error without an id.
        assert_eq!(answers[3].2["id"], Value::Null);
        assert!(
            answers[3].2["error"]["message"]
                .as_str()
                .unwrap()
                .contains("other sites")
        );
    }

    #[test]
    fn requests_that_are_not_http_or_too_large_are_refused() {
        let large = format!(
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n",
            MAX_BODY_BYTES + 1
        );
        let answers = exchange(vec![
            "hello\r\n\r\n".to_owned(),
            "GET /mcp SPDY/3\r\n\r\n".to_owned(),
            "POST /mcp HTTP/1.1\r\nno colon here\r\n\r\n".to_owned(),
            "POST /mcp HTTP/1.1\r\nContent-Length: many\r\n\r\n".to_owned(),
            "POST /mcp HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n".to_owned(),
            large,
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: 9\r\n\r\nshort".to_owned(),
            format!(
                "POST /mcp HTTP/1.1\r\nX-Long: {}\r\n\r\n",
                "x".repeat(MAX_HEAD_BYTES)
            ),
        ]);
        let statuses: Vec<u16> = answers.iter().map(|answer| answer.0).collect();
        assert_eq!(statuses, [400, 400, 400, 400, 501, 413, 400, 431]);
    }

    #[test]
    fn loopback_names_and_the_token_file() {
        for authority in [
            "localhost",
            "LOCALHOST:8080",
            "127.0.0.1",
            "127.0.0.1:1",
            "127.8.9.1:80",
            "[::1]",
            "[::1]:8080",
        ] {
            assert!(is_loopback(authority), "{authority}");
        }
        for authority in [
            "",
            "example.org",
            "localhost.example.org",
            "192.168.1.5:80",
            "0.0.0.0",
            "[::2]:80",
            "127.0.0.1.example.org",
            "localhost:evil",
        ] {
            assert!(!is_loopback(authority), "{authority}");
        }
        for (status, text) in [
            (200, "OK"),
            (202, "Accepted"),
            (400, "Bad Request"),
            (401, "Unauthorized"),
            (403, "Forbidden"),
            (404, "Not Found"),
            (405, "Method Not Allowed"),
            (413, "Content Too Large"),
            (415, "Unsupported Media Type"),
            (431, "Request Header Fields Too Large"),
            (501, "Not Implemented"),
            (599, "Error"),
        ] {
            assert_eq!(reason(status), text);
        }

        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        let (first, path) = new_token(&directory).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // A new server has a new token.
        let (second, again) = new_token(&directory).unwrap();
        assert_eq!(again, path);
        assert_ne!(second, first);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), second);
    }
}
