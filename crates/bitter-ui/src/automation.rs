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
use bitter_agent::scope::Context;
use gtk4::gio::prelude::*;
use gtk4::{gio, glib};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;

pub mod throttle;
pub mod webext;
pub mod xinput;

/// The longest path of a Unix socket: the kernel's address has room for
/// 108 bytes, one of them for the end of the text.
#[cfg(test)]
const MAX_SOCKET_PATH: usize = paths::MAX_SOCKET_PATH;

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
    /// The record of what clients did.
    audit: Audit,
    /// The connections that are open.
    peers: RefCell<Vec<Peer>>,
    next_peer: Cell<u64>,
    /// The client contexts, by name: the tabs each one opened.
    contexts: RefCell<HashMap<String, Context>>,
    /// Where the socket and the token are.
    directory: PathBuf,
}

/// One open connection.
struct Peer {
    id: u64,
    connection: gio::SocketConnection,
    /// The name the client gave with `session.hello`; none before that.
    client: Option<String>,
    /// Whether this client asked to be the only one.
    exclusive: bool,
    /// The client context it works in, if any.
    context: Option<String>,
    /// What answers this connection's requests.
    task: Option<glib::JoinHandle<()>>,
}

impl Shared {
    /// Ends a client context: closes the tabs it opened.
    async fn end_context(&self, name: &str) {
        let Some(context) = self.contexts.borrow_mut().remove(name) else {
            return;
        };
        for tab in context.tabs() {
            let _ = (self.handler)(Call::TabClose { tab: tab.clone() }).await;
        }
        if !context.tabs().is_empty() {
            self.audit.note(name, "context", "ended: its tabs closed");
        }
    }

    /// Why a client that says hello cannot be accepted now, if so.
    fn refusal(&self, id: u64, exclusive: bool) -> Option<RpcError> {
        let peers = self.peers.borrow();
        let others = || {
            peers
                .iter()
                .filter(move |peer| peer.id != id && peer.client.is_some())
        };
        if let Some(holder) = others().find(|peer| peer.exclusive) {
            return Some(RpcError::new(
                ErrorKind::Busy,
                format!(
                    "The client “{}” has this browser for itself. Wait until it disconnects, or \
                     use another session.",
                    holder.client.as_deref().unwrap_or_default()
                ),
            ));
        }
        let names: Vec<&str> = others().filter_map(|peer| peer.client.as_deref()).collect();
        (exclusive && !names.is_empty()).then(|| {
            RpcError::new(
                ErrorKind::Busy,
                format!(
                    "This browser cannot be for one client alone now: {} connected ({}).",
                    if names.len() == 1 {
                        "another is"
                    } else {
                        "others are"
                    },
                    names.join(", ")
                ),
            )
        })
    }
}

/// The listening socket. Dropping it stops listening and removes the
/// socket and the token.
pub struct Server {
    service: gio::SocketService,
    directory: PathBuf,
    shared: Rc<Shared>,
}

impl Server {
    /// How many clients are connected and said hello.
    pub fn clients(&self) -> usize {
        self.shared
            .peers
            .borrow()
            .iter()
            .filter(|peer| peer.client.is_some())
            .count()
    }

    /// Starts listening in `directory`.
    pub fn start(directory: &Path, details: Details, handler: Handler) -> Result<Self, String> {
        paths::prepare_dir(directory).map_err(|error| {
            format!(
                "The control directory {} cannot be used: {error}",
                directory.display()
            )
        })?;
        let socket = directory.join(SOCKET_NAME);
        // The address of a Unix socket holds at most 107 bytes of path. A
        // longer path is reached through the directory, opened here, as
        // /proc/self/fd/N/agent.sock; clients do the same.
        let (address, _folder) = paths::socket_address(&socket).map_err(|error| {
            format!(
                "The path of the control socket is too long: {error}. Use a shorter control \
                 directory (BITTER_AGENT_DIR) or a shorter session name."
            )
        })?;
        if paths::connect_socket(&socket).is_ok() {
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
                &gio::UnixSocketAddress::new(&address),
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
            audit: Audit::open(directory),
            peers: RefCell::default(),
            next_peer: Cell::new(1),
            contexts: RefCell::default(),
            directory: directory.to_owned(),
        });
        let accepting = shared.clone();
        service.connect_incoming(move |_, connection, _| {
            let (connection, shared) = (connection.clone(), accepting.clone());
            let id = shared.next_peer.get();
            shared.next_peer.set(id + 1);
            shared.peers.borrow_mut().push(Peer {
                id,
                connection: connection.clone(),
                client: None,
                exclusive: false,
                context: None,
                task: None,
            });
            let serving = shared.clone();
            let task = glib::spawn_future_local(async move {
                if let Err(reason) = serve(&connection, &serving, id).await {
                    tracing::debug!("An automation connection ended: {reason}");
                }
                let _ = connection.close(gio::Cancellable::NONE);
                let context = {
                    let mut peers = serving.peers.borrow_mut();
                    let context = peers
                        .iter()
                        .find(|peer| peer.id == id)
                        .and_then(|peer| peer.context.clone());
                    peers.retain(|peer| peer.id != id);
                    context.filter(|name| {
                        !peers.iter().any(|peer| peer.context.as_ref() == Some(name))
                    })
                };
                // The last connection of a context ends it: its tabs close.
                if let Some(name) = context {
                    serving.end_context(&name).await;
                }
            });
            // A connection that ended already is not in the list any more.
            if let Some(peer) = shared
                .peers
                .borrow_mut()
                .iter_mut()
                .find(|peer| peer.id == id)
            {
                peer.task = Some(task);
            }
            true
        });
        service.start();
        tracing::info!("Automation is on: listening on {}", socket.display());
        Ok(Self {
            service,
            directory: directory.to_owned(),
            shared,
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.service.stop();
        self.service.close();
        // A client in the middle of a call learns at once that the
        // browser is gone, instead of waiting for an answer.
        let peers: Vec<Peer> = self.shared.peers.borrow_mut().drain(..).collect();
        for peer in peers {
            if let Some(task) = peer.task {
                task.abort();
            }
            let _ = peer.connection.close(gio::Cancellable::NONE);
        }
        let _ = std::fs::remove_file(self.directory.join(SOCKET_NAME));
        let _ = std::fs::remove_file(self.directory.join(TOKEN_NAME));
    }
}

/// Whether the process at the other end runs as this user.
fn same_user(connection: &gio::SocketConnection) -> bool {
    allowed_peer(
        peer_user(&connection.socket()),
        gio::Credentials::new().unix_user().ok(),
    )
}

/// The user of the process at the other end, as the kernel recorded it
/// when that process connected.
///
/// `gio::Socket::credentials` is not used: GLib refuses credentials whose
/// process number is 0, and that is what the kernel reports for a process
/// outside this one's PID namespace. Inside Flatpak every client that
/// another program or another instance of the application starts is one.
/// The user is known all the same, translated to this user namespace.
fn peer_user(socket: &gio::Socket) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut peer = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let size = libc::socklen_t::try_from(size_of::<libc::ucred>()).ok()?;
    let mut length = size;
    // SAFETY: the socket is open while it is borrowed, and the kernel
    // writes at most `length` bytes, the size of `peer`.
    let outcome = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut peer).cast(),
            &raw mut length,
        )
    };
    (outcome == 0 && length == size).then_some(peer.uid)
}

/// Whether a peer with this user id may connect to a browser of `own`.
/// A peer whose user cannot be told is refused, and so is every peer
/// when the browser cannot tell its own.
fn allowed_peer(peer: Option<u32>, own: Option<u32>) -> bool {
    peer.is_some() && peer == own
}

/// The file in the control directory that records what clients did.
pub const AUDIT_NAME: &str = "agent-audit.log";
/// The size at which the record starts again, keeping the last one as
/// `agent-audit.log.1`.
const AUDIT_MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The record of what clients did: one line for each connection and each
/// call, with the time, the client's name, the method and how it ended.
/// Never parameters or results: they hold addresses, typed text and page
/// content.
struct Audit {
    path: PathBuf,
    file: RefCell<Option<std::fs::File>>,
}

impl Audit {
    fn open(directory: &Path) -> Self {
        use std::os::unix::fs::OpenOptionsExt;
        let path = directory.join(AUDIT_NAME);
        let file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)
            .map_err(|error| tracing::warn!("The automation record cannot be written: {error}"))
            .ok();
        Self {
            path,
            file: RefCell::new(file),
        }
    }

    /// Adds a line. A name is the client's own word: it is kept to what
    /// cannot break a line or pass for another field.
    fn note(&self, client: &str, what: &str, outcome: &str) {
        use std::io::Write;
        let mut slot = self.file.borrow_mut();
        let Some(file) = slot.as_mut() else {
            return;
        };
        if file
            .metadata()
            .is_ok_and(|info| info.len() > AUDIT_MAX_BYTES)
        {
            let mut kept = self.path.clone().into_os_string();
            kept.push(".1");
            let _ = std::fs::rename(&self.path, kept);
            *slot = Self::open(self.path.parent().unwrap_or(Path::new(".")))
                .file
                .take();
        }
        let Some(file) = slot.as_mut() else {
            return;
        };
        let name: String = client
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
            .take(64)
            .collect();
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let _ = writeln!(file, "{seconds}\t{name}\t{what}\t{outcome}");
    }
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

/// What a connection's reader has taken from the socket and nobody has
/// used yet.
///
/// One reader per connection reads for as long as the connection lasts.
/// A read that is given up half way leaves the stream busy for a moment,
/// and the next read fails: so nothing here ever gives a read up.
#[derive(Default)]
struct Inbox {
    bytes: Vec<u8>,
    /// The client closed the connection, or reading failed.
    closed: bool,
    /// Whoever waits for more bytes or for the end.
    waiting: Vec<futures_channel::oneshot::Sender<()>>,
}

impl Inbox {
    /// Starts the reader of a connection.
    fn read(input: gio::InputStream) -> (Rc<RefCell<Self>>, glib::JoinHandle<()>) {
        let inbox: Rc<RefCell<Self>> = Rc::default();
        let filling = inbox.clone();
        let reader = glib::spawn_future_local(async move {
            loop {
                let read = input
                    .read_bytes_future(16 * 1024, glib::Priority::DEFAULT)
                    .await;
                let mut inbox = filling.borrow_mut();
                match read {
                    Ok(bytes) if !bytes.is_empty() => inbox.bytes.extend_from_slice(&bytes),
                    _ => inbox.closed = true,
                }
                for waiter in inbox.waiting.drain(..) {
                    let _ = waiter.send(());
                }
                if inbox.closed {
                    return;
                }
            }
        });
        (inbox, reader)
    }

    /// Resolves when the reader has read something or reached the end.
    fn changed(inbox: &Rc<RefCell<Self>>) -> futures_channel::oneshot::Receiver<()> {
        let (sender, receiver) = futures_channel::oneshot::channel();
        inbox.borrow_mut().waiting.push(sender);
        receiver
    }
}

/// Runs a call while watching the connection. Returns the call's answer,
/// or nothing when the client closed the connection first: the call is
/// then dropped, so a wait or a load that nobody waits for stops.
async fn answer_or_leave(
    inbox: &Rc<RefCell<Inbox>>,
    call: Answer,
) -> Option<Result<Value, RpcError>> {
    type Slot =
        Rc<RefCell<Option<futures_channel::oneshot::Sender<Option<Result<Value, RpcError>>>>>>;
    let (sender, receiver) = futures_channel::oneshot::channel();
    let slot: Slot = Rc::new(RefCell::new(Some(sender)));

    let done = slot.clone();
    let running = glib::spawn_future_local(async move {
        let outcome = call.await;
        if let Some(sender) = done.borrow_mut().take() {
            let _ = sender.send(Some(outcome));
        }
    });
    let (gone, watched) = (slot.clone(), inbox.clone());
    let watching = glib::spawn_future_local(async move {
        while !watched.borrow().closed {
            let _ = Inbox::changed(&watched).await;
        }
        if let Some(sender) = gone.borrow_mut().take() {
            let _ = sender.send(None);
        }
    });
    let outcome = receiver.await.ok().flatten();
    running.abort();
    watching.abort();
    outcome
}

/// Answers the requests of one connection, one after the other.
async fn serve(connection: &gio::SocketConnection, shared: &Shared, id: u64) -> Result<(), String> {
    if !same_user(connection) {
        shared.audit.note("", "connection", "refused: another user");
        return Err("the client runs as another user".to_owned());
    }
    let (inbox, reader) = Inbox::read(connection.input_stream());
    // The reader ends with the connection, however this ends.
    struct Stop(glib::JoinHandle<()>);
    impl Drop for Stop {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _reader = Stop(reader);
    let mut client: Option<String> = None;
    // The client context of this connection, once it said hello.
    let mut context: Option<String> = None;
    loop {
        let line = loop {
            let (line, too_large, closed) = {
                let mut inbox = inbox.borrow_mut();
                let line = inbox
                    .bytes
                    .iter()
                    .position(|&byte| byte == b'\n')
                    .map(|end| {
                        let line: Vec<u8> = inbox.bytes.drain(..=end).collect();
                        String::from_utf8_lossy(&line[..end]).into_owned()
                    });
                (line, inbox.bytes.len() > MAX_REQUEST_BYTES, inbox.closed)
            };
            if let Some(line) = line {
                break line;
            }
            if too_large {
                let error = RpcError::new(
                    ErrorKind::TooLarge,
                    "The request is larger than the protocol allows.",
                );
                send(connection, None, &Err(error)).await?;
                return Err("a request was too large".to_owned());
            }
            if closed {
                return Ok(());
            }
            let _ = Inbox::changed(&inbox).await;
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
        // In a client context, a call is turned to the context's tabs
        // first, and its answer changes the context.
        let mut method = request.method.clone();
        let mut params = request.params.clone();
        let scoped = match &context {
            Some(name) if client.is_some() && request.method != "session.hello" => {
                let prepared = shared
                    .contexts
                    .borrow()
                    .get(name)
                    .map(|scope| scope.before(&mut method, &mut params));
                match prepared {
                    Some(Ok(after)) => Some(after),
                    Some(Err(error)) => {
                        send(connection, Some(request.id), &Err(error)).await?;
                        continue;
                    }
                    None => None,
                }
            }
            _ => None,
        };
        let mut outcome = match Call::parse(&method, &params) {
            Err(error) => Err(error),
            Ok(Call::Hello {
                token,
                client: name,
                protocol,
                exclusive,
                context: wanted,
            }) => {
                if !paths::same_token(&shared.token, &token) {
                    let error = RpcError::new(
                        ErrorKind::Unauthorized,
                        "The session token is wrong. It is in the control directory of the \
                         browser that is running.",
                    );
                    shared
                        .audit
                        .note(&name, "session.hello", "refused: wrong token");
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
                } else if let Some(busy) = shared.refusal(id, exclusive) {
                    Err(busy)
                } else {
                    tracing::info!("Automation client connected: {name}");
                    shared.audit.note(
                        &name,
                        "session.hello",
                        if exclusive { "ok, exclusive" } else { "ok" },
                    );
                    if let Some(peer) = shared
                        .peers
                        .borrow_mut()
                        .iter_mut()
                        .find(|peer| peer.id == id)
                    {
                        peer.client = Some(name.clone());
                        peer.exclusive = exclusive;
                        peer.context = wanted.clone();
                    }
                    if let Some(wanted) = &wanted {
                        shared
                            .contexts
                            .borrow_mut()
                            .entry(wanted.clone())
                            .or_default();
                    }
                    context = wanted;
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
                let quitting = matches!(call, Call::Quit);
                let name = client.as_deref().unwrap_or("");
                let Some(mut outcome) = answer_or_leave(&inbox, (shared.handler)(call)).await
                else {
                    // Nobody waits for the answer: what the call was
                    // doing stops here.
                    shared
                        .audit
                        .note(name, &request.method, "given up: the client left");
                    return Err("the client left during a call".to_owned());
                };
                shared.audit.note(
                    name,
                    &request.method,
                    match &outcome {
                        Ok(_) => "ok",
                        Err(error) => error.kind.name(),
                    },
                );
                if let (true, Ok(result)) = (info, &mut outcome) {
                    result["profile"] = json!(shared.details.profile);
                    result["headless"] = json!(shared.details.headless);
                }
                // A browser that is closing takes no new client: the next
                // one finds no socket and starts a browser of its own,
                // instead of reaching this one as it ends.
                if quitting && outcome.is_ok() {
                    let _ = std::fs::remove_file(shared.directory.join(SOCKET_NAME));
                    let _ = std::fs::remove_file(shared.directory.join(TOKEN_NAME));
                }
                outcome
            }
        };
        if let (Some(after), Some(name), Ok(result)) = (&scoped, &context, &mut outcome)
            && let Some(scope) = shared.contexts.borrow_mut().get_mut(name)
        {
            scope.after(after, result);
        }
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
    fn clients_in_contexts_see_and_use_only_their_own_tabs() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        // A browser with one tab of the person's, "home0000", that opens
        // tabs with the next number and closes them.
        let tabs = Rc::new(RefCell::new(vec!["home0000".to_owned()]));
        let calls = Rc::new(RefCell::new(Vec::<String>::new()));
        let handler: Handler = {
            let (tabs, calls) = (tabs.clone(), calls.clone());
            Rc::new(move |call| {
                let (tabs, calls) = (tabs.clone(), calls.clone());
                Box::pin(async move {
                    calls.borrow_mut().push(format!("{call:?}"));
                    match call {
                        Call::TabOpen { .. } => {
                            let tab = format!("tab{:05}", tabs.borrow().len());
                            tabs.borrow_mut().push(tab.clone());
                            Ok(json!({ "tab": tab }))
                        }
                        Call::TabClose { tab } => {
                            tabs.borrow_mut().retain(|known| *known != tab);
                            Ok(json!({ "message": "Closed" }))
                        }
                        Call::TabsList => Ok(json!({ "tabs": tabs
                            .borrow()
                            .iter()
                            .map(|tab| json!({ "id": tab, "active": false, "opener": null }))
                            .collect::<Vec<_>>() })),
                        other => Ok(json!({ "call": format!("{other:?}") })),
                    }
                })
            })
        };
        let details = Details {
            profile: "Agent".to_owned(),
            headless: true,
        };
        let server = Server::start(&directory, details, handler).unwrap();
        let path = directory.clone();
        let (first, second, shared, foreign) = with_client(move || {
            let connect =
                |context: Option<&str>| Client::connect_in(&path, "test", false, context).unwrap();
            let (mut one, mut two) = (connect(Some("one")), connect(Some("two")));
            // Without a tab, nothing is taken from the person or the
            // other client: the first address opens the client's own tab.
            let empty = one.call("page.snapshot", json!({})).unwrap_err();
            one.call("page.navigate", json!({ "url": "https://example.org/" }))
                .unwrap();
            two.call("page.navigate", json!({ "url": "https://example.com/" }))
                .unwrap();
            let read = one.call("page.read", json!({})).unwrap();
            let first = (empty, read, one.call("tabs.list", json!({})).unwrap());
            let second = two.call("tabs.list", json!({})).unwrap();
            // A tab of another context is not there for this one.
            let foreign = two.call("page.read", json!({ "tab": "tab00001" }));
            // A client without a context sees every tab.
            let shared = connect(None).call("tabs.list", json!({})).unwrap();
            drop(one);
            (first, second, shared, foreign)
        });
        let (empty, read, listed) = first;
        assert!(
            matches!(&empty, ClientError::Rpc(error) if error.kind == ErrorKind::NoSuchTab),
            "{empty:?}"
        );
        assert!(
            read["call"].as_str().unwrap().contains("tab00001"),
            "{read}"
        );
        assert_eq!(
            listed,
            json!({ "tabs": [{ "id": "tab00001", "active": true, "opener": null }] })
        );
        assert_eq!(
            second,
            json!({ "tabs": [{ "id": "tab00002", "active": true, "opener": null }] })
        );
        assert!(
            matches!(&foreign, Err(ClientError::Rpc(error)) if error.kind == ErrorKind::NoSuchTab),
            "{foreign:?}"
        );
        assert_eq!(shared["tabs"].as_array().unwrap().len(), 3, "{shared}");
        // The first context ended with its connection: its tab closed, the
        // others stay. The second ends when its connection does.
        assert!(wait_until(WAIT, || !tabs
            .borrow()
            .contains(&"tab00001".to_owned())));
        assert!(wait_until(WAIT, || tabs.borrow().as_slice() == ["home0000"]));
        assert!(
            calls.borrow().iter().all(|call| !call.contains("home0000")),
            "{:?}",
            calls.borrow()
        );
        drop(server);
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

    #[gtk4::test]
    fn clients_share_the_browser_unless_one_asks_for_it_alone() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        let server = echo(&directory);
        let path = directory.clone();
        with_client(move || {
            // The server learns that a client left a moment after it did.
            let eventually = |exclusive: bool, name: &str| {
                let started = std::time::Instant::now();
                loop {
                    match Client::connect_as(&path, name, exclusive) {
                        Ok(client) => return client,
                        Err(error) if started.elapsed() > WAIT => panic!("{error}"),
                        Err(_) => std::thread::sleep(Duration::from_millis(20)),
                    }
                }
            };
            let busy = |outcome: Result<Client, ClientError>| match outcome {
                Err(ClientError::Rpc(error)) => {
                    assert_eq!(error.kind, ErrorKind::Busy, "{error}");
                    error.message
                }
                other => panic!("{:?}", other.map(|_| ())),
            };

            // Two clients at once: each gets the answers to its own calls.
            let mut first = Client::connect(&path, "first").unwrap();
            let mut second = Client::connect(&path, "second").unwrap();
            for _ in 0..20 {
                assert_eq!(
                    first.call("tabs.list", json!({})),
                    Ok(json!({ "call": "TabsList" }))
                );
                assert_eq!(
                    second.call("browser.info", json!({})).unwrap()["version"],
                    "test"
                );
            }
            // Nobody takes the browser for itself while others use it.
            let message = busy(Client::connect_as(&path, "third", true));
            assert!(
                message.contains("others are connected (first, second)"),
                "{message}"
            );
            drop(second);
            drop(first);

            let mut alone = eventually(true, "alone");
            let message = busy(Client::connect(&path, "late"));
            assert!(
                message.contains("“alone” has this browser for itself"),
                "{message}"
            );
            busy(Client::connect_as(&path, "late", true));
            assert!(alone.call("tabs.list", json!({})).is_ok());
            drop(alone);
            let mut after = eventually(false, "after");
            assert!(after.call("tabs.list", json!({})).is_ok());
        });
        drop(server);
    }

    #[gtk4::test]
    fn a_client_in_a_call_learns_that_the_browser_stopped() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        let started = Rc::new(Cell::new(false));
        let reached = started.clone();
        // A call that never ends, as a wait on a page can be.
        let handler: Handler = Rc::new(move |_| {
            reached.set(true);
            Box::pin(std::future::pending())
        });
        let details = Details {
            profile: "Agent".to_owned(),
            headless: true,
        };
        let server = Server::start(&directory, details, handler).unwrap();
        let (sender, receiver) = mpsc::channel();
        let path = directory.clone();
        std::thread::spawn(move || {
            let mut client = Client::connect(&path, "test").unwrap();
            let began = std::time::Instant::now();
            let outcome = client.call(
                "page.wait",
                json!({ "text": "never", "timeout_ms": 60_000 }),
            );
            sender.send((outcome, began.elapsed()))
        });
        assert!(wait_until(WAIT, || started.get()));
        drop(server);
        let mut result = None;
        assert!(wait_until(WAIT, || {
            result = receiver.try_recv().ok();
            result.is_some()
        }));
        let (outcome, took) = result.unwrap();
        assert!(
            matches!(outcome, Err(ClientError::Connection(_))),
            "{outcome:?}"
        );
        assert!(took < WAIT, "{took:?}");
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
    fn a_call_stops_when_its_client_leaves() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        // Says when the work of a call was given up.
        struct Work(Rc<Cell<bool>>);
        impl Drop for Work {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }
        let (started, stopped) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        let (begun, given_up) = (started.clone(), stopped.clone());
        let handler: Handler = Rc::new(move |call| {
            let forever = matches!(call, Call::Wait { .. });
            let work = forever.then(|| {
                begun.set(true);
                Work(given_up.clone())
            });
            Box::pin(async move {
                if forever {
                    // A wait that would last as long as anyone listens.
                    std::future::pending::<()>().await;
                }
                drop(work);
                Ok(json!({ "done": true }))
            })
        });
        let details = Details {
            profile: "Agent".to_owned(),
            headless: true,
        };
        let server = Server::start(&directory, details, handler).unwrap();
        let token = std::fs::read_to_string(directory.join(TOKEN_NAME)).unwrap();
        let socket = directory.join(SOCKET_NAME);
        let (release, held) = mpsc::channel::<()>();
        let client = std::thread::spawn(move || {
            let mut stream = UnixStream::connect(socket).unwrap();
            let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "session.hello",
                                "params": { "token": token.trim(), "client": "test" } });
            let wait = json!({ "jsonrpc": "2.0", "id": 2, "method": "page.wait",
                               "params": { "text": "never" } });
            stream
                .write_all(format!("{hello}\n{wait}\n").as_bytes())
                .unwrap();
            // Leave while the call runs.
            let _ = held.recv_timeout(WAIT);
        });
        assert!(wait_until(WAIT, || started.get()));
        assert!(!stopped.get());
        release.send(()).unwrap();
        client.join().unwrap();
        assert!(wait_until(WAIT, || stopped.get()));

        // A client that stays gets its answer, and what it sent while
        // the call ran is answered after it.
        let path = directory.clone();
        let answers = with_client(move || {
            let mut client = Client::connect(&path, "test").unwrap();
            [
                client.call("tabs.list", json!({})),
                client.call("browser.info", json!({})),
            ]
        });
        assert_eq!(answers[0], Ok(json!({ "done": true })));
        assert!(answers[1].is_ok());
        drop(server);
    }

    #[test]
    fn only_a_peer_of_the_same_user_may_connect() {
        assert!(allowed_peer(Some(1000), Some(1000)));
        assert!(!allowed_peer(Some(1001), Some(1000)));
        // Root is another user too.
        assert!(!allowed_peer(Some(0), Some(1000)));
        // What cannot be told is refused.
        assert!(!allowed_peer(None, Some(1000)));
        assert!(!allowed_peer(Some(1000), None));
        assert!(!allowed_peer(None, None));
    }

    /// The control directory of the server that the test below runs in a
    /// PID namespace of its own.
    const NAMESPACED: &str = "BITTER_TEST_NAMESPACED_CONTROL";

    /// Inside Flatpak the browser has a PID namespace of its own. The
    /// kernel cannot name a client outside it there (a program on the
    /// host, or `bitter-cli` in another instance of the application) and
    /// reports process 0, which GLib takes for broken credentials: every
    /// such client was refused as another user until 0.9.3. The test runs
    /// itself again as the server, in such a namespace, and is the client.
    #[gtk4::test]
    fn a_client_outside_the_browsers_pid_namespace_may_connect() {
        let _guard = gtk_lock();
        if let Some(directory) = std::env::var_os(NAMESPACED) {
            let directory = PathBuf::from(directory);
            let server = echo(&directory);
            assert!(wait_until(WAIT, || directory.join("done").exists()));
            drop(server);
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        let mut server = std::process::Command::new("bwrap")
            .args(["--unshare-user", "--unshare-pid", "--die-with-parent"])
            .args(["--dev-bind", "/", "/", "--proc", "/proc", "--"])
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "automation::tests::a_client_outside_the_browsers_pid_namespace_may_connect",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(NAMESPACED, &directory)
            .spawn()
            .expect("bubblewrap, which WebKitGTK needs too");
        assert!(wait_until(WAIT, || {
            paths::connect_socket(&directory.join(SOCKET_NAME)).is_ok()
        }));
        let answer = Client::connect(&directory, "outside")
            .and_then(|mut client| client.call("tabs.list", json!({})));
        std::fs::write(directory.join("done"), "").unwrap();
        assert!(server.wait().unwrap().success());
        assert_eq!(answer, Ok(json!({ "call": "TabsList" })));
    }

    #[gtk4::test]
    fn what_clients_do_is_recorded_without_what_they_send() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("control");
        let server = echo(&directory);
        let path = directory.clone();
        with_client(move || {
            let mut client = Client::connect(&path, "my\tscript\n<x>").unwrap();
            let _ = client.call(
                "page.navigate",
                json!({ "url": "https://secret.example/token=abc" }),
            );
            let _ = client.call("tabs.close", json!({ "tab": "t9" }));
            let _ = client.call("page.fly", json!({}));
        });
        // A wrong token is recorded too.
        raw(
            &directory,
            vec![
                b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"session.hello\",\"params\":{\"token\":\"guess\",\"client\":\"intruder\"}}\n"
                    .to_vec(),
            ],
            1,
        );
        let file = directory.join(AUDIT_NAME);
        assert!(wait_until(WAIT, || {
            std::fs::read_to_string(&file).is_ok_and(|text| text.contains("intruder"))
        }));
        let text = std::fs::read_to_string(&file).unwrap();
        let lines: Vec<Vec<&str>> = text
            .lines()
            .map(|line| line.split('\t').skip(1).collect())
            .collect();
        assert_eq!(
            lines,
            [
                vec!["myscriptx", "session.hello", "ok"],
                vec!["myscriptx", "page.navigate", "ok"],
                vec!["myscriptx", "tabs.close", "no_such_tab"],
                vec!["intruder", "session.hello", "refused: wrong token"],
            ]
        );
        // Each line starts with its time, and nothing a client sent is in
        // the file.
        assert!(text.lines().all(|line| {
            line.split('\t')
                .next()
                .is_some_and(|time| time.parse::<u64>().is_ok())
        }));
        assert!(!text.contains("secret.example") && !text.contains("t9"));
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // The record stays when the browser stops.
        drop(server);
        assert!(file.exists());
    }

    #[gtk4::test]
    fn a_control_directory_with_a_long_path_is_used_all_the_same() {
        let _guard = gtk_lock();
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("x".repeat(MAX_SOCKET_PATH));
        let handler: Handler = Rc::new(|_| Box::pin(async { Ok(json!({ "pong": true })) }));
        let details = Details {
            profile: "Agent".to_owned(),
            headless: true,
        };
        let server = Server::start(&directory, details, handler).expect("started");
        let socket = directory.join(SOCKET_NAME);
        assert!(socket.as_os_str().len() > MAX_SOCKET_PATH);
        assert!(socket.exists());
        assert!(bitter_agent::paths::connect_socket(&socket).is_ok());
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
