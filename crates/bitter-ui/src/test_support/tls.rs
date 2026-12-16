//! A disposable certificate authority and loopback TLS servers (SEC-04).
//!
//! `scripts/test-authority.sh` makes an authority for each run and runs its
//! command in a private mount namespace in which that authority is the only
//! trust anchor (see `docs/navigation-policy.md#a-trusted-test-authority`).
//! A test that needs it calls [`authority_or_rerun`]: outside the namespace
//! that runs the same test again inside one and checks that it passed.
//! Certificates are issued with the `openssl` command, which CI installs for
//! the smoke test.

use gtk4::gio;
use gtk4::gio::prelude::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};

/// The variable `scripts/test-authority.sh` sets to its directory.
const VARIABLE: &str = "BITTER_TEST_AUTHORITY";

/// The authority this process trusts, or `None` after the test named
/// `test` (its path below the crate, such as `window::tls_tests::name`)
/// ran again in a namespace that trusts one, and passed there.
///
/// Where no such namespace can be made (status 77 of the script: neither
/// nested bubblewrap nor passwordless sudo), the test fails on CI and is
/// skipped elsewhere, with the reason on its output.
pub fn authority_or_rerun(test: &str) -> Option<Authority> {
    if let Some(dir) = std::env::var_os(VARIABLE) {
        return Some(Authority {
            dir: PathBuf::from(dir),
        });
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/test-authority.sh");
    let status = Command::new(&script)
        .arg("--")
        .arg(std::env::current_exe().expect("the test binary"))
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .status()
        .unwrap_or_else(|error| panic!("{} did not start: {error}", script.display()));
    if status.code() == Some(77) && std::env::var_os("CI").is_none() {
        eprintln!("skipped: {test} needs a private trust store (see the script's message)");
        return None;
    }
    assert!(status.success(), "{test} failed with the test authority");
    None
}

/// The disposable authority of this run.
pub struct Authority {
    dir: PathBuf,
}

/// Who signs a certificate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Issuer {
    /// The run's authority, which the browser trusts.
    Authority,
    /// The certificate's own key.
    SelfSigned,
    /// Another authority, made for the certificate and trusted by nothing.
    Unknown,
}

/// A server certificate to issue.
pub struct Leaf<'a> {
    /// `subjectAltName` entries, such as `IP:127.0.0.1` or `DNS:a.example`.
    pub names: &'a [&'a str],
    /// `notBefore` and `notAfter` as `YYYYMMDDHHMMSSZ`; by default from
    /// now to a day from now.
    pub valid: Option<(&'a str, &'a str)>,
    pub issuer: Issuer,
    /// More extension lines for `openssl x509 -extfile`.
    pub extensions: &'a [&'a str],
}

impl Default for Leaf<'_> {
    fn default() -> Self {
        Self {
            names: &["IP:127.0.0.1"],
            valid: None,
            issuer: Issuer::Authority,
            extensions: &[],
        }
    }
}

/// A certificate and its private key, as PEM.
#[derive(Clone)]
pub struct Identity {
    pub pem: String,
}

fn openssl(dir: &Path, args: &[&str]) {
    let output = Command::new("openssl")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("the openssl command");
    assert!(
        output.status.success(),
        "openssl {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

impl Authority {
    pub fn certificate(&self) -> PathBuf {
        self.dir.join("authority.pem")
    }

    /// Issues a server certificate for `leaf`.
    pub fn issue(&self, leaf: &Leaf) -> Identity {
        let work = tempfile::tempdir().unwrap();
        let dir = work.path();
        openssl(
            dir,
            &[
                "genpkey",
                "-algorithm",
                "EC",
                "-pkeyopt",
                "ec_paramgen_curve:P-256",
                "-out",
                "leaf.key",
            ],
        );
        let mut extensions = vec![
            "basicConstraints=critical,CA:FALSE".to_owned(),
            "keyUsage=critical,digitalSignature".to_owned(),
            "extendedKeyUsage=serverAuth".to_owned(),
            format!("subjectAltName={}", leaf.names.join(",")),
        ];
        extensions.extend(leaf.extensions.iter().map(|line| (*line).to_owned()));
        std::fs::write(dir.join("leaf.ext"), extensions.join("\n") + "\n").unwrap();
        let subject = format!(
            "/O=Bitter Browser tests/CN={}",
            leaf.names[0]
                .split_once(':')
                .map_or(leaf.names[0], |(_, name)| name)
        );
        let (signer, signer_key) = match leaf.issuer {
            Issuer::Authority => (
                self.certificate().display().to_string(),
                self.dir.join("authority.key").display().to_string(),
            ),
            Issuer::SelfSigned => ("leaf.key".to_owned(), "leaf.key".to_owned()),
            Issuer::Unknown => {
                openssl(
                    dir,
                    &[
                        "req",
                        "-x509",
                        "-new",
                        "-newkey",
                        "ec",
                        "-pkeyopt",
                        "ec_paramgen_curve:P-256",
                        "-nodes",
                        "-days",
                        "2",
                        "-subj",
                        "/O=Bitter Browser tests/CN=Unknown test authority",
                        "-addext",
                        "basicConstraints=critical,CA:TRUE",
                        "-addext",
                        "keyUsage=critical,keyCertSign,cRLSign",
                        "-keyout",
                        "other.key",
                        "-out",
                        "other.pem",
                    ],
                );
                ("other.pem".to_owned(), "other.key".to_owned())
            }
        };
        openssl(
            dir,
            &[
                "req", "-new", "-key", "leaf.key", "-subj", &subject, "-out", "leaf.csr",
            ],
        );
        let serial = format!("0x{}", uuid::Uuid::new_v4().simple());
        let mut sign = vec!["x509", "-req", "-in", "leaf.csr", "-set_serial", &serial];
        if leaf.issuer == Issuer::SelfSigned {
            sign.extend(["-key", "leaf.key"]);
        } else {
            sign.extend(["-CA", &signer, "-CAkey", &signer_key]);
        }
        match leaf.valid {
            Some((from, to)) => sign.extend(["-not_before", from, "-not_after", to]),
            None => sign.extend(["-days", "1"]),
        }
        sign.extend(["-extfile", "leaf.ext", "-out", "leaf.pem"]);
        openssl(dir, &sign);
        let mut pem = std::fs::read_to_string(dir.join("leaf.pem")).unwrap();
        pem.push_str(&std::fs::read_to_string(dir.join("leaf.key")).unwrap());
        Identity { pem }
    }
}

/// A request a [`TlsServer`] answered.
#[derive(Clone, Debug)]
pub struct Request {
    /// It came over TLS.
    pub secure: bool,
    /// The request line and headers.
    pub head: String,
}

impl Request {
    /// The path asked for, also when a proxy got the whole address.
    pub fn path(&self) -> &str {
        let target = self.head.split(' ').nth(1).unwrap_or("/");
        match target.split_once("://") {
            Some((_, rest)) => rest.find('/').map_or("/", |at| &rest[at..]),
            None => target,
        }
    }

    /// `https GET /path` or `http GET http://host/path`.
    pub fn line(&self) -> String {
        let first = self.head.lines().next().unwrap_or_default();
        let words: Vec<&str> = first.split(' ').take(2).collect();
        format!(
            "{} {}",
            if self.secure { "https" } else { "http" },
            words.join(" ")
        )
    }
}

#[derive(Default)]
struct Log {
    /// One entry per TLS handshake: `Ok` or the server's error.
    handshakes: Vec<Result<(), String>>,
    requests: Vec<Request>,
}

/// A loopback server that speaks TLS and plain HTTP on the same port, as a
/// site or as a proxy. A connection that starts with a TLS record gets a
/// handshake with the server's certificate; one that starts with
/// `CONNECT` is answered as a proxy and then gets the same handshake; any
/// other is read as plain HTTP. So a page can name `http:` and `https:`
/// addresses on the one port, and the log tells which were asked for over
/// which protocol.
pub struct TlsServer {
    port: u16,
    log: Arc<Mutex<Log>>,
}

impl TlsServer {
    pub fn start(
        identity: &Identity,
        respond: impl Fn(&Request) -> Vec<u8> + Send + Sync + 'static,
    ) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Log::default()));
        let respond = Arc::new(respond);
        let (shared, pem) = (log.clone(), identity.pem.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let (log, respond, pem) = (shared.clone(), respond.clone(), pem.clone());
                // One thread per connection: the engine opens several.
                std::thread::spawn(move || serve(stream, &pem, &log, &*respond));
            }
        });
        Self { port, log }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The TLS handshakes so far: `Ok`, or the error the server saw.
    pub fn handshakes(&self) -> Vec<Result<(), String>> {
        self.lock().handshakes.clone()
    }

    /// The requests answered so far, oldest first.
    pub fn requests(&self) -> Vec<Request> {
        self.lock().requests.clone()
    }

    /// [`Request::line`] of each request, without icon requests.
    pub fn lines(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(Request::line)
            .filter(|line| !line.contains("favicon"))
            .collect()
    }
}

/// Reads a request head, one byte at a time so nothing after it is lost.
fn read_head(mut read: impl FnMut(&mut [u8]) -> bool) -> Option<String> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 * 1024 || !read(&mut byte) {
            return None;
        }
        head.push(byte[0]);
    }
    Some(String::from_utf8_lossy(&head).into_owned())
}

fn serve(
    mut stream: std::net::TcpStream,
    pem: &str,
    log: &Mutex<Log>,
    respond: &dyn Fn(&Request) -> Vec<u8>,
) {
    let record = |request: Request| {
        let response = respond(&request);
        log.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .requests
            .push(request);
        response
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let mut first = [0u8; 1];
    if !matches!(stream.peek(&mut first), Ok(1)) {
        return;
    }
    // 0x16 starts a TLS handshake record.
    if first[0] != 0x16 {
        let Some(head) = read_head(|byte| matches!(stream.read(byte), Ok(1))) else {
            return;
        };
        if !head.starts_with("CONNECT ") {
            let response = record(Request {
                secure: false,
                head,
            });
            let _ = stream.write_all(&response);
            return;
        }
        if stream
            .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .is_err()
        {
            return;
        }
    }
    let note = |result: Result<(), String>| {
        log.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .handshakes
            .push(result);
    };
    let Ok(socket) = gio::Socket::from_fd(std::os::fd::OwnedFd::from(stream)) else {
        return;
    };
    socket.set_timeout(10);
    let connection = socket.connection_factory_create_connection();
    let certificate = gio::TlsCertificate::from_pem(pem).expect("the server certificate");
    let Ok(tls) = gio::TlsServerConnection::new(&connection, Some(&certificate)) else {
        return;
    };
    if let Err(error) = tls.handshake(gio::Cancellable::NONE) {
        note(Err(error.to_string()));
        return;
    }
    note(Ok(()));
    let input = tls.input_stream();
    let Some(head) = read_head(|byte| matches!(input.read(byte, gio::Cancellable::NONE), Ok(1)))
    else {
        return;
    };
    let response = record(Request { secure: true, head });
    let _ = tls
        .output_stream()
        .write_all(&response, gio::Cancellable::NONE);
    let _ = tls.close(gio::Cancellable::NONE);
}
