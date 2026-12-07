//! The MCP server over HTTP on loopback: the Streamable HTTP transport.
//!
//! A client sends each message as a `POST` to `/mcp` and gets the answer
//! as JSON in the response. The server opens no stream of its own, so a
//! `GET` is answered with 405, as the transport allows; progress
//! notifications need the standard input and output transport.
//!
//! The server listens on 127.0.0.1 only and asks for a bearer token with
//! every request. It also checks the `Host` and `Origin` headers, so a
//! web page that makes the browser of the same machine send a request
//! here (DNS rebinding) is refused even before the token is.

use crate::mcp::Server;
use crate::paths;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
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

/// Decides the answer to one request.
fn respond(server: &mut Server, token: &str, request: &HttpRequest) -> HttpResponse {
    // Before the token: a page of another site must learn nothing here,
    // not even whether its token was right.
    if !request.host.as_deref().is_some_and(is_loopback) {
        return HttpResponse::refusal(403, "This server answers requests to this machine only.");
    }
    if let Some(origin) = &request.origin {
        let local = origin.split_once("://").is_some_and(|(scheme, authority)| {
            matches!(scheme, "http" | "https") && is_loopback(authority)
        });
        if !local {
            return HttpResponse::refusal(
                403,
                "Requests from web pages of other sites are refused.",
            );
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
        return response;
    }
    if request.path != ENDPOINT {
        return HttpResponse::refusal(404, "The endpoint of this server is /mcp.");
    }
    if request.method != "POST" {
        // No stream from the server, and no session to end.
        let mut response = HttpResponse::refusal(405, "Send messages with POST.");
        response.headers.push(("Allow", "POST".to_owned()));
        return response;
    }
    let json_body = request.content_type.as_deref().is_some_and(|kind| {
        kind.split(';')
            .next()
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
    });
    if !json_body {
        return HttpResponse::refusal(415, "The body must be application/json.");
    }
    let Ok(text) = std::str::from_utf8(&request.body) else {
        return HttpResponse::refusal(400, "The body is not UTF-8.");
    };
    // One message, or the list of messages of the older revisions.
    let batch: Option<Vec<Value>> = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|message| message.as_array().cloned());
    let answers: Vec<Value> = match &batch {
        Some(messages) => messages
            .iter()
            .filter_map(|message| server.handle(&message.to_string()))
            .collect::<Vec<String>>(),
        None => server.handle(text).into_iter().collect(),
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

/// Answers requests, one connection after the other, until `limit`
/// connections were served; without a limit, for as long as the process
/// runs.
pub fn serve(
    server: &mut Server,
    listener: &TcpListener,
    token: &str,
    limit: Option<usize>,
) -> std::io::Result<()> {
    let mut served = 0;
    while limit.is_none_or(|limit| served < limit) {
        let (mut stream, _) = listener.accept()?;
        served += 1;
        // One slow client must not hold the server for ever.
        let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
        let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
        let response = match read_request(&mut BufReader::new(&stream)) {
            Ok(request) => respond(server, token, &request),
            Err((status, message)) => HttpResponse::refusal(status, message),
        };
        // A client that left gets no answer; the next one is served.
        let _ = write_response(&mut stream, &response);
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Client;
    use crate::client::testing::FakeBrowser;
    use crate::mcp::Options;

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
        let mut server = Server::new(Options::default(), || {
            Client::connect(browser.path(), "mcp")
        });
        serve(&mut server, &listener, "s3cret", Some(count)).unwrap();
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
        assert!(answers[9].1.contains("Allow: POST"), "{}", answers[9].1);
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
        assert_eq!(reason(202), "Accepted");
        assert_eq!(reason(599), "Error");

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
