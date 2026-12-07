//! The control socket: how an automation client reaches the browser.
//!
//! The browser listens only when it was started with `--automation`. The
//! socket is in a directory of the user alone; a client must run as the
//! same user and present the session's token before any other call. The
//! calls themselves are answered by the window
//! (`window/automation.rs`); the page scripts are in `automation/page.js`.

use bitter_agent::paths::{self, SOCKET_NAME, TOKEN_NAME};
use bitter_agent::protocol::{
    Call, ErrorKind, MAX_REQUEST_BYTES, PROTOCOL_VERSION, Request, RpcError, response_line,
};
use gtk4::gio::prelude::*;
use gtk4::{gio, glib};
use serde_json::{Value, json};
use std::future::Future;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;

pub mod throttle;
pub mod webext;
pub mod xinput;

/// The answer to one call.
pub type Answer = Pin<Box<dyn Future<Output = Result<Value, RpcError>>>>;
/// Runs the calls: the window.
pub type Handler = Rc<dyn Fn(Call) -> Answer>;

/// What the browser tells a client about this session.
#[derive(Clone, Debug)]
pub struct Details {
    /// The name of the profile in use.
    pub profile: String,
    /// Whether the browser runs without a window on the person's screen.
    pub headless: bool,
}

struct Shared {
    token: String,
    details: Details,
    handler: Handler,
}

/// The listening socket. Dropping it stops listening and removes the
/// socket and the token.
pub struct Server {
    service: gio::SocketService,
    directory: PathBuf,
}

impl Server {
    /// Starts listening in `directory`.
    pub fn start(directory: &Path, details: Details, handler: Handler) -> Result<Self, String> {
        paths::prepare_dir(directory).map_err(|error| {
            format!(
                "The control directory {} cannot be used: {error}",
                directory.display()
            )
        })?;
        let socket = directory.join(SOCKET_NAME);
        if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
            return Err(format!(
                "Another browser with automation on is running: {} is in use.",
                socket.display()
            ));
        }
        // What an earlier browser left behind when it was killed.
        let _ = std::fs::remove_file(&socket);
        let token = paths::new_token()
            .map_err(|error| format!("No session token could be made: {error}"))?;
        paths::write_token(directory, &token)
            .map_err(|error| format!("The session token could not be written: {error}"))?;

        let service = gio::SocketService::new();
        service
            .add_address(
                &gio::UnixSocketAddress::new(&socket),
                gio::SocketType::Stream,
                gio::SocketProtocol::Default,
                None::<&glib::Object>,
            )
            .map_err(|error| format!("{} cannot be listened on: {error}", socket.display()))?;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))
            .map_err(|error| format!("{} cannot be protected: {error}", socket.display()))?;

        let shared = Rc::new(Shared {
            token,
            details,
            handler,
        });
        service.connect_incoming(move |_, connection, _| {
            let (connection, shared) = (connection.clone(), shared.clone());
            glib::spawn_future_local(async move {
                if let Err(reason) = serve(&connection, &shared).await {
                    tracing::debug!("An automation connection ended: {reason}");
                }
                let _ = connection.close(gio::Cancellable::NONE);
            });
            true
        });
        service.start();
        tracing::info!("Automation is on: listening on {}", socket.display());
        Ok(Self {
            service,
            directory: directory.to_owned(),
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.service.stop();
        self.service.close();
        let _ = std::fs::remove_file(self.directory.join(SOCKET_NAME));
        let _ = std::fs::remove_file(self.directory.join(TOKEN_NAME));
    }
}

/// Whether the process at the other end runs as this user.
fn same_user(connection: &gio::SocketConnection) -> bool {
    let peer = connection
        .socket()
        .credentials()
        .ok()
        .and_then(|credentials| credentials.unix_user().ok());
    let own = gio::Credentials::new().unix_user().ok();
    peer.is_some() && peer == own
}

async fn send(
    connection: &gio::SocketConnection,
    id: Option<u64>,
    outcome: &Result<Value, RpcError>,
) -> Result<(), String> {
    let mut line = response_line(id, outcome);
    line.push('\n');
    connection
        .output_stream()
        .write_all_future(line.into_bytes(), glib::Priority::DEFAULT)
        .await
        .map(|_| ())
        .map_err(|(_, error)| error.to_string())
}

/// Answers the requests of one connection, one after the other.
async fn serve(connection: &gio::SocketConnection, shared: &Shared) -> Result<(), String> {
    if !same_user(connection) {
        return Err("the client runs as another user".to_owned());
    }
    let input = connection.input_stream();
    let mut pending: Vec<u8> = Vec::new();
    let mut client: Option<String> = None;
    loop {
        let line = loop {
            if let Some(end) = pending.iter().position(|&byte| byte == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                break String::from_utf8_lossy(&line[..end]).into_owned();
            }
            if pending.len() > MAX_REQUEST_BYTES {
                let error = RpcError::new(
                    ErrorKind::TooLarge,
                    "The request is larger than the protocol allows.",
                );
                send(connection, None, &Err(error)).await?;
                return Err("a request was too large".to_owned());
            }
            let bytes = input
                .read_bytes_future(16 * 1024, glib::Priority::DEFAULT)
                .await
                .map_err(|error| error.to_string())?;
            if bytes.is_empty() {
                return Ok(());
            }
            pending.extend_from_slice(&bytes);
        };
        if line.trim().is_empty() {
            continue;
        }
        let request = match Request::parse(&line) {
            Ok(request) => request,
            Err((id, error)) => {
                send(connection, id, &Err(error)).await?;
                continue;
            }
        };
        let outcome = match Call::parse(&request.method, &request.params) {
            Err(error) => Err(error),
            Ok(Call::Hello {
                token,
                client: name,
                protocol,
            }) => {
                if !paths::same_token(&shared.token, &token) {
                    let error = RpcError::new(
                        ErrorKind::Unauthorized,
                        "The session token is wrong. It is in the control directory of the \
                         browser that is running.",
                    );
                    send(connection, Some(request.id), &Err(error)).await?;
                    return Err("a client gave a wrong token".to_owned());
                }
                if protocol != PROTOCOL_VERSION {
                    Err(RpcError::new(
                        ErrorKind::VersionMismatch,
                        format!(
                            "The browser speaks version {PROTOCOL_VERSION} of the control \
                             protocol, the client version {protocol}. Use the bitter-cli that \
                             came with this browser."
                        ),
                    ))
                } else {
                    tracing::info!("Automation client connected: {name}");
                    client = Some(name);
                    Ok(json!({
                        "protocol": PROTOCOL_VERSION,
                        "browser": env!("CARGO_PKG_VERSION"),
                        "profile": shared.details.profile,
                        "headless": shared.details.headless,
                    }))
                }
            }
            Ok(_) if client.is_none() => Err(RpcError::new(
                ErrorKind::Unauthorized,
                "Say session.hello with the session token first.",
            )),
            Ok(call) => {
                // The record of what a client did holds the method only:
                // never addresses, text or page content.
                tracing::info!(
                    "Automation call {} from {}",
                    request.method,
                    client.as_deref().unwrap_or("")
                );
                let info = matches!(call, Call::Info);
                let mut outcome = (shared.handler)(call).await;
                if let (true, Ok(result)) = (info, &mut outcome) {
                    result["profile"] = json!(shared.details.profile);
                    result["headless"] = json!(shared.details.headless);
                }
                outcome
            }
        };
        send(connection, Some(request.id), &outcome).await?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{gtk_lock, wait_until};
    use bitter_agent::client::{Client, ClientError};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc;
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(10);

    /// A server whose handler answers every call with its own name.
    fn echo(directory: &Path) -> Server {
        let handler: Handler = Rc::new(|call| {
            Box::pin(async move {
                match call {
                    Call::Info => Ok(json!({ "version": "test" })),
                    Call::TabClose { tab } => Err(RpcError::new(
                        ErrorKind::NoSuchTab,
                        format!("No tab {tab}."),
                    )),
                    other => Ok(json!({ "call": format!("{other:?}") })),
                }
            })
        });
        let details = Details {
            profile: "Agent".to_owned(),
            headless: true,
        };
        Server::start(directory, details, handler).unwrap()
    }

    /// Runs `client` on another thread while this one serves, and returns
    /// what it returned.
    fn with_client<T: Send + 'static>(client: impl FnOnce() -> T + Send + 'static) -> T {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || sender.send(client()));
        let mut result = None;
        assert!(wait_until(WAIT, || {
            result = receiver.try_recv().ok();
            result.is_some()
        }));
        result.unwrap()
    }

    #[gtk4::test]
    fn a_client_with_the_token_calls_the_window() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        let server = echo(&directory);
        let mode = |name: &str| {
            std::fs::metadata(directory.join(name))
                .unwrap()
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode(SOCKET_NAME), 0o600);
        assert_eq!(mode(TOKEN_NAME), 0o600);
        assert_eq!(mode("."), 0o700);

        let path = directory.clone();
        let (hello, info, listed, failed) = with_client(move || {
            let mut client = Client::connect(&path, "test").unwrap();
            let info = client.call("browser.info", json!({}));
            let listed = client.call("tabs.list", json!({}));
            let failed = client.call("tabs.close", json!({ "tab": "t9" }));
            (client.browser.clone(), info, listed, failed)
        });
        assert_eq!(
            hello,
            json!({
                "protocol": PROTOCOL_VERSION,
                "browser": env!("CARGO_PKG_VERSION"),
                "profile": "Agent",
                "headless": true,
            })
        );
        assert_eq!(
            info,
            Ok(json!({ "version": "test", "profile": "Agent", "headless": true }))
        );
        assert_eq!(listed, Ok(json!({ "call": "TabsList" })));
        assert_eq!(
            failed,
            Err(ClientError::Rpc(RpcError::new(
                ErrorKind::NoSuchTab,
                "No tab t9."
            )))
        );

        // A second browser may not take the place of a running one.
        let details = Details {
            profile: "Agent".to_owned(),
            headless: false,
        };
        let handler: Handler = Rc::new(|_| Box::pin(async { Ok(Value::Null) }));
        let reason = Server::start(&directory, details, handler)
            .err()
            .expect("refused");
        assert!(reason.contains("is in use"), "{reason}");

        // Stopping removes the socket and the token.
        drop(server);
        assert!(!directory.join(SOCKET_NAME).exists());
        assert!(!directory.join(TOKEN_NAME).exists());
        let path = directory.clone();
        let gone = with_client(move || Client::connect(&path, "test").map(|_| ()));
        assert!(matches!(gone, Err(ClientError::NotRunning(_))), "{gone:?}");
        // A killed browser's socket does not stop the next one.
        std::fs::write(directory.join(SOCKET_NAME), "").unwrap();
        drop(echo(&directory));
    }

    /// Sends raw lines and returns the answers, until the server closes
    /// the connection or `count` answers arrived.
    fn raw(directory: &Path, lines: Vec<Vec<u8>>, count: usize) -> Vec<Value> {
        let socket = directory.join(SOCKET_NAME);
        with_client(move || {
            let mut stream = UnixStream::connect(socket).unwrap();
            stream.set_read_timeout(Some(WAIT)).unwrap();
            for line in lines {
                if stream.write_all(&line).is_err() {
                    break;
                }
            }
            BufReader::new(stream)
                .lines()
                .map_while(Result::ok)
                .take(count)
                .map(|line| serde_json::from_str(&line).unwrap())
                .collect()
        })
    }

    #[gtk4::test]
    fn clients_without_the_token_and_broken_requests_are_refused() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let server = echo(root.path());
        let token = paths::read_token(root.path()).unwrap();
        let hello = |token: &str, protocol: u32| {
            format!(
                "{{\"id\":1,\"method\":\"session.hello\",\"params\":{{\"token\":\"{token}\",\"protocol\":{protocol}}}}}\n"
            )
            .into_bytes()
        };
        let kind = |answer: &Value| answer["error"]["data"]["kind"].clone();

        // No hello: nothing is run.
        let answers = raw(
            root.path(),
            vec![b"{\"id\":1,\"method\":\"tabs.list\"}\n".to_vec()],
            1,
        );
        assert_eq!(kind(&answers[0]), "unauthorized");
        // A wrong token ends the connection.
        let answers = raw(
            root.path(),
            vec![
                hello("guess", PROTOCOL_VERSION),
                b"{\"id\":2,\"method\":\"tabs.list\"}\n".to_vec(),
            ],
            2,
        );
        assert_eq!(answers.len(), 1);
        assert_eq!(kind(&answers[0]), "unauthorized");
        // Another protocol version is told so, and may try again.
        let answers = raw(
            root.path(),
            vec![hello(&token, 99), hello(&token, PROTOCOL_VERSION)],
            2,
        );
        assert_eq!(kind(&answers[0]), "version_mismatch");
        assert_eq!(answers[1]["result"]["profile"], "Agent");

        // Broken lines get an error each; the connection stays.
        let answers = raw(
            root.path(),
            vec![
                hello(&token, PROTOCOL_VERSION),
                b"\n".to_vec(),
                b"not json\n".to_vec(),
                b"{\"id\":3}\n".to_vec(),
                b"{\"id\":4,\"method\":\"page.fly\"}\n".to_vec(),
                b"{\"id\":5,\"method\":\"tabs.select\"}\n".to_vec(),
                b"{\"id\":6,\"method\":\"session.hello\",\"params\":{\"token\":\"x\"}}\n".to_vec(),
            ],
            6,
        );
        let kinds: Vec<Value> = answers[1..].iter().map(kind).collect();
        assert_eq!(
            kinds,
            [
                "parse_error",
                "invalid_request",
                "unknown_method",
                "invalid_params",
                "unauthorized"
            ]
        );
        assert_eq!(answers[2]["id"], 3);

        // A request without an end is cut off.
        let mut flood = hello(&token, PROTOCOL_VERSION);
        flood.extend(std::iter::repeat_n(b'x', MAX_REQUEST_BYTES + 64 * 1024));
        let answers = raw(root.path(), vec![flood], 3);
        assert_eq!(answers.len(), 2);
        assert_eq!(kind(&answers[1]), "too_large");
        drop(server);
    }

    #[gtk4::test]
    fn a_directory_that_cannot_be_used_is_reported() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("file");
        std::fs::write(&file, "").unwrap();
        let handler: Handler = Rc::new(|_| Box::pin(async { Ok(Value::Null) }));
        let details = Details {
            profile: "Agent".to_owned(),
            headless: false,
        };
        let error = Server::start(&file.join("control"), details, handler)
            .err()
            .expect("refused");
        assert!(error.contains("cannot be used"), "{error}");
    }
}
