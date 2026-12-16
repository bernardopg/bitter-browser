//! A small forward proxy on loopback that slows the network down for an
//! automation session: every connection waits before it starts, and data
//! moves no faster than a limit.
//!
//! The engine has no setting for this, so the session's traffic is sent
//! through this proxy while throttling is on. It forwards plain HTTP
//! requests and tunnels everything else (`CONNECT`) without reading it.
//! It listens on loopback only, and only while throttling is on.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// The longest request head the proxy reads.
const MAX_HEAD: usize = 64 * 1024;
/// How long a connection to a site may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// How much is moved between two pauses.
const CHUNK: usize = 8 * 1024;

#[derive(Default)]
struct Limits {
    latency_ms: AtomicU64,
    bytes_per_second: AtomicU64,
    stopped: AtomicBool,
}

/// The running proxy. Dropping it stops it.
pub struct Throttle {
    port: u16,
    limits: Arc<Limits>,
}

impl Throttle {
    pub fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let limits = Arc::new(Limits::default());
        let shared = limits.clone();
        std::thread::Builder::new()
            .name("bitter-throttle".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if shared.stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let limits = shared.clone();
                    let _ = std::thread::Builder::new()
                        .name("bitter-throttle-connection".into())
                        .spawn(move || {
                            let _ = serve(stream, &limits);
                        });
                }
            })?;
        Ok(Self { port, limits })
    }

    /// The proxy's address for the engine.
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The delay of each connection and the speed limit in kilobits per
    /// second, as `set` gave them.
    pub fn limits(&self) -> (u64, u64) {
        (
            self.limits.latency_ms.load(Ordering::Relaxed),
            self.limits.bytes_per_second.load(Ordering::Relaxed) * 8 / 1000,
        )
    }

    /// Sets the delay of each connection and the speed limit in kilobits
    /// per second; zero means none.
    pub fn set(&self, latency_ms: u64, kbps: u64) {
        self.limits.latency_ms.store(latency_ms, Ordering::Relaxed);
        self.limits
            .bytes_per_second
            .store(kbps * 1000 / 8, Ordering::Relaxed);
    }
}

impl Drop for Throttle {
    fn drop(&mut self) {
        self.limits.stopped.store(true, Ordering::Relaxed);
        // Wakes the thread that waits for a connection.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn refuse(mut client: TcpStream, status: &str) -> std::io::Result<()> {
    client.write_all(
        format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes(),
    )
}

/// Where a request goes and what is sent there first.
#[derive(Debug, PartialEq, Eq)]
enum Route {
    /// A tunnel to `host:port`.
    Tunnel(String),
    /// A plain HTTP request for `host:port`, with its head rewritten for
    /// the site.
    Forward(String, Vec<u8>),
}

/// Reads a request head: `CONNECT host:port` or a request for an absolute
/// `http:` address.
fn route(head: &str) -> Option<Route> {
    let (first, rest) = head.split_once("\r\n")?;
    let mut words = first.split(' ');
    let (method, target, version) = (words.next()?, words.next()?, words.next()?);
    if method.eq_ignore_ascii_case("CONNECT") {
        return target
            .contains(':')
            .then(|| Route::Tunnel(target.to_owned()));
    }
    let address = url::Url::parse(target).ok()?;
    if address.scheme() != "http" {
        return None;
    }
    let host = address.host_str()?;
    let authority = format!("{host}:{}", address.port_or_known_default()?);
    let mut path = address.path().to_owned();
    if let Some(query) = address.query() {
        path.push('?');
        path.push_str(query);
    }
    // One request per connection, so each one waits its turn.
    let mut rewritten = format!("{method} {path} {version}\r\n");
    for line in rest.split("\r\n").filter(|line| !line.is_empty()) {
        let name = line.split(':').next().unwrap_or("").trim();
        if !name.eq_ignore_ascii_case("proxy-connection")
            && !name.eq_ignore_ascii_case("connection")
        {
            rewritten.push_str(line);
            rewritten.push_str("\r\n");
        }
    }
    rewritten.push_str("Connection: close\r\n\r\n");
    Some(Route::Forward(authority, rewritten.into_bytes()))
}

fn connect(authority: &str) -> std::io::Result<TcpStream> {
    let mut last = std::io::Error::other("the name has no address");
    for address in authority.to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Moves data one way, no faster than the limit, until one side ends.
fn pump(mut from: TcpStream, mut to: TcpStream, limits: &Limits) {
    let mut buffer = [0u8; CHUNK];
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        if to.write_all(&buffer[..read]).is_err() {
            break;
        }
        let rate = limits.bytes_per_second.load(Ordering::Relaxed);
        if rate > 0 {
            std::thread::sleep(Duration::from_secs_f64(read as f64 / rate as f64));
        }
        if limits.stopped.load(Ordering::Relaxed) {
            break;
        }
    }
    let _ = to.shutdown(Shutdown::Write);
    let _ = from.shutdown(Shutdown::Read);
}

fn serve(mut client: TcpStream, limits: &Arc<Limits>) -> std::io::Result<()> {
    client.set_read_timeout(Some(CONNECT_TIMEOUT))?;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() >= MAX_HEAD || client.read(&mut byte)? == 0 {
            return refuse(client, "400 Bad Request");
        }
        head.push(byte[0]);
    }
    client.set_read_timeout(None)?;
    let Some(route) = route(&String::from_utf8_lossy(&head)) else {
        return refuse(client, "400 Bad Request");
    };
    std::thread::sleep(Duration::from_millis(
        limits.latency_ms.load(Ordering::Relaxed),
    ));
    let (authority, first) = match &route {
        Route::Tunnel(authority) => (authority, None),
        Route::Forward(authority, head) => (authority, Some(head)),
    };
    let Ok(mut site) = connect(authority) else {
        return refuse(client, "502 Bad Gateway");
    };
    match first {
        Some(head) => site.write_all(head)?,
        None => client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")?,
    }
    let (client_read, site_write) = (client.try_clone()?, site.try_clone()?);
    let up = limits.clone();
    let upward = std::thread::spawn(move || pump(client_read, site_write, &up));
    pump(site, client, limits);
    let _ = upward.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A site that answers every connection with `body` after reading
    /// the request head, and echoes what follows.
    fn site(body: Vec<u8>) -> (u16, Arc<std::sync::Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let heads = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = heads.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let (body, seen) = (body.clone(), seen.clone());
                std::thread::spawn(move || {
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") {
                        if stream.read(&mut byte).unwrap_or(0) == 0 {
                            return;
                        }
                        head.push(byte[0]);
                    }
                    seen.lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&head).into_owned());
                    let _ = stream.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .as_bytes(),
                    );
                    let _ = stream.write_all(&body);
                });
            }
        });
        (port, heads)
    }

    fn ask(proxy: &Throttle, request: &str) -> (String, Duration) {
        let began = Instant::now();
        let mut stream = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        (
            String::from_utf8_lossy(&answer).into_owned(),
            began.elapsed(),
        )
    }

    #[test]
    fn plain_requests_are_forwarded_with_the_delay_and_the_speed_limit() {
        let (port, heads) = site(vec![b'x'; 20_000]);
        let proxy = Throttle::start().unwrap();
        assert!(proxy.address().starts_with("http://127.0.0.1:"));
        let request = format!(
            "GET http://127.0.0.1:{port}/a/b?c=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Proxy-Connection: keep-alive\r\nX-Kept: yes\r\n\r\n"
        );
        let (answer, fast) = ask(&proxy, &request);
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer:.80}");
        assert!(answer.ends_with(&"x".repeat(100)));
        let head = heads.lock().unwrap()[0].clone();
        assert!(head.starts_with("GET /a/b?c=1 HTTP/1.1\r\n"), "{head}");
        assert!(head.contains("X-Kept: yes\r\n") && head.contains("Connection: close\r\n"));
        assert!(!head.to_lowercase().contains("proxy-connection"));

        proxy.set(300, 0);
        let (_, delayed) = ask(&proxy, &request);
        assert!(delayed >= Duration::from_millis(300), "{delayed:?}");
        // 20 kB at 80 kbit/s (10 kB/s) take about two seconds.
        proxy.set(0, 80);
        let (answer, slow) = ask(&proxy, &request);
        assert!(answer.len() > 20_000);
        assert!(
            slow >= Duration::from_millis(1500),
            "{slow:?} after {fast:?}"
        );
        proxy.set(0, 0);
        assert!(ask(&proxy, &request).1 < Duration::from_millis(1500));
    }

    #[test]
    fn other_traffic_is_tunnelled_and_broken_requests_are_refused() {
        let (port, _) = site(b"tunnelled".to_vec());
        let proxy = Throttle::start().unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        stream
            .write_all(format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        let mut established = [0u8; 39];
        stream.read_exact(&mut established).unwrap();
        assert_eq!(
            &established[..],
            b"HTTP/1.1 200 Connection established\r\n\r\n"
        );
        stream.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.ends_with("tunnelled"), "{answer}");

        for (request, status) in [
            ("nonsense\r\n\r\n", "400"),
            ("GET /relative HTTP/1.1\r\n\r\n", "400"),
            ("GET ftp://a.example/ HTTP/1.1\r\n\r\n", "400"),
            ("CONNECT nowhere HTTP/1.1\r\n\r\n", "400"),
            ("CONNECT 127.0.0.1:1 HTTP/1.1\r\n\r\n", "502"),
        ] {
            let (answer, _) = ask(&proxy, request);
            assert!(
                answer.starts_with(&format!("HTTP/1.1 {status}")),
                "{request}: {answer}"
            );
        }
        // A head without an end is refused, not kept.
        let (answer, _) = ask(&proxy, &"x".repeat(MAX_HEAD + 10));
        assert!(answer.starts_with("HTTP/1.1 400"), "{answer:.40}");

        // After the proxy is dropped nothing listens.
        let port = proxy.port;
        drop(proxy);
        std::thread::sleep(Duration::from_millis(100));
        let gone = TcpStream::connect(("127.0.0.1", port))
            .and_then(|mut stream| {
                stream.write_all(b"GET http://127.0.0.1:1/ HTTP/1.1\r\n\r\n")?;
                let mut answer = Vec::new();
                stream.read_to_end(&mut answer).map(|_| answer)
            })
            .map_or(true, |answer| answer.is_empty());
        assert!(gone);
    }

    #[test]
    fn request_heads_say_where_they_go() {
        assert_eq!(
            route("CONNECT a.example:443 HTTP/1.1\r\nHost: a.example:443\r\n\r\n"),
            Some(Route::Tunnel("a.example:443".to_owned()))
        );
        assert_eq!(
            route("POST http://a.example/x HTTP/1.1\r\nConnection: keep-alive\r\nA: b\r\n\r\n"),
            Some(Route::Forward(
                "a.example:80".to_owned(),
                b"POST /x HTTP/1.1\r\nA: b\r\nConnection: close\r\n\r\n".to_vec()
            ))
        );
        for broken in ["", "GET\r\n\r\n", "GET https://a.example/ HTTP/1.1\r\n\r\n"] {
            assert_eq!(route(broken), None, "{broken}");
        }
    }
}
