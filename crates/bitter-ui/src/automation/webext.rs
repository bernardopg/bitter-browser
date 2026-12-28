//! The browser's side of the web process extension (`webext.c`).
//!
//! The extension sees every request of every page before it is sent. The
//! browser tells it, through a rules file, which headers to add and which
//! requests to answer with a made-up response; the responses themselves
//! are served here, under the `bitter-mock:` scheme.
//!
//! All of it exists only in a browser started with `--automation`.

use bitter_agent::protocol::{MockRule, pattern_to_regex};
use gtk4::prelude::*;
use gtk4::{gio, glib};
use std::cell::RefCell;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The extension, as the build compiled it.
const LIBRARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libbitter-webext.so"));
const LIBRARY_NAME: &str = "libbitter-webext.so";
const RULES_NAME: &str = "rules";
/// The scheme of made-up responses.
pub const MOCK_SCHEME: &str = "bitter-mock";

/// The number of the rule and the escaped address of a made-up answer,
/// `bitter-mock://HOST/rule/N?ADDRESS`. HOST is the host of ADDRESS: the
/// network process ends a web process whose made-up document stands for
/// a site the process was not given (see `webext.c`).
fn mock_parts(uri: &str) -> Option<(&str, &str)> {
    let rest = uri.strip_prefix(MOCK_SCHEME)?.strip_prefix("://")?;
    let (_host, path) = rest.split_once('/')?;
    path.strip_prefix("rule/")?.split_once('?')
}

/// The address a made-up answer stands for: what follows `?` in
/// `bitter-mock://HOST/rule/N?ADDRESS`. None for any other address.
pub fn original_address(uri: &str) -> Option<String> {
    let (_, escaped) = mock_parts(uri)?;
    glib::Uri::unescape_string(escaped, None::<&str>).map(|original| original.to_string())
}

/// A made-up HTML document with a `<base>` of the address it stands for,
/// so its relative links and resources reach that site.
fn with_base(body: &str, original: &str) -> String {
    let escaped = original
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;");
    let base = format!("<base href=\"{escaped}\">");
    let lower = body.to_ascii_lowercase();
    if lower.contains("<base") {
        return body.to_owned();
    }
    match lower
        .find("<head")
        .and_then(|at| lower[at..].find('>').map(|end| at + end + 1))
    {
        Some(after) => format!("{}{base}{}", &body[..after], &body[after..]),
        None => format!("{base}{body}"),
    }
}

/// Where the extension goes for a browser with this control directory:
/// beside its socket, or inside Flatpak (`flatpak_cache`, the
/// application's cache directory) below that directory.
///
/// The control directory is in the runtime directory. Flatpak's portal,
/// which makes the sandbox of each web process there, shares nothing below
/// `/run` with it and says nothing about it: the engine would find no
/// extension, and rules would silently miss every request. The path of the
/// control directory keeps the extensions of several sessions apart.
pub fn directory_for(control: &Path, flatpak_cache: Option<&Path>) -> PathBuf {
    match flatpak_cache {
        Some(cache) => cache
            .join("bitter-browser")
            .join("webext")
            .join(control.strip_prefix("/").unwrap_or(control)),
        None => control.join("webext"),
    }
}

thread_local! {
    /// The installed extension: one per process, like the web context.
    static INSTALLED: RefCell<Option<Rc<WebExtension>>> = const { RefCell::new(None) };
}

/// The installed extension and its rules.
pub struct WebExtension {
    directory: PathBuf,
    mocks: RefCell<Vec<MockRule>>,
}

/// The rules file for the extension: a line for each header and mock.
pub fn rules_text(
    headers: &[(String, String)],
    mocks: &[MockRule],
    redirects: &[(String, String)],
) -> String {
    let mut text = String::new();
    // A tab or a line end would break the format; neither belongs in a
    // header or a pattern.
    let clean = |text: &str| text.replace(['\t', '\n', '\r'], " ");
    for (name, value) in headers {
        text.push_str(&format!("H\t{}\t{}\n", clean(name), clean(value)));
    }
    for (pattern, to) in redirects {
        text.push_str(&format!(
            "R\t{}\t^{}$\n",
            clean(to),
            clean(&pattern_to_regex(pattern))
        ));
    }
    for (index, mock) in mocks.iter().enumerate() {
        text.push_str(&format!(
            "M\t{index}\t^{}$\n",
            clean(&pattern_to_regex(&mock.pattern))
        ));
    }
    text
}

/// Empties the rules of the installed extension when the browser ends.
/// They can hold what a client gave for its own use, such as an
/// `Authorization` header, and inside Flatpak their file is on the disk.
pub fn forget_rules() {
    if let Some(installed) = INSTALLED.with(|installed| installed.borrow().clone())
        && let Err(_reason) = installed.set_rules(&[], &[], &[])
    {
        tracing::warn!("Could not reset network rules");
    }
}

impl WebExtension {
    /// Puts the extension in `directory` and tells the engine to load it
    /// into the web processes it starts from now on. Returns the one
    /// already installed when there is one.
    pub fn install(directory: &Path) -> Result<Rc<Self>, String> {
        // The engine takes one directory for the life of the process: a
        // later call gets the same extension, with its files put back
        // when something removed them.
        if let Some(installed) = INSTALLED.with(|installed| installed.borrow().clone()) {
            installed.write_library()?;
            installed.write_rules(&[], &[], &[])?;
            installed.mocks.borrow_mut().clear();
            return Ok(installed);
        }
        let context = webkit6::WebContext::default().ok_or("There is no web context.")?;
        let extension = Rc::new(Self {
            directory: directory.to_owned(),
            mocks: RefCell::default(),
        });
        extension.write_library()?;
        extension.write_rules(&[], &[], &[])?;

        let folder = directory.to_string_lossy().into_owned();
        let rules = extension.rules_path().to_string_lossy().into_owned();
        context.connect_initialize_web_process_extensions(move |context| {
            context.set_web_process_extensions_directory(&folder);
            context.set_web_process_extensions_initialization_user_data(&rules.to_variant());
        });
        // Also for processes this signal already passed by.
        context.set_web_process_extensions_directory(&directory.to_string_lossy());

        let serving = Rc::downgrade(&extension);
        context.register_uri_scheme(MOCK_SCHEME, move |request| {
            let rule = serving.upgrade().and_then(|extension| {
                let uri = request.uri()?;
                let id: usize = mock_parts(&uri)?.0.parse().ok()?;
                extension.mocks.borrow().get(id).cloned()
            });
            let Some(rule) = rule else {
                let mut gone = glib::Error::new(gio::IOErrorEnum::NotFound, "No such mock rule.");
                request.finish_error(&mut gone);
                return;
            };
            let mut body = rule.body;
            if rule.content_type.starts_with("text/html")
                && let Some(original) = request.uri().and_then(|uri| original_address(&uri))
            {
                body = with_base(&body, &original);
            }
            let body = glib::Bytes::from_owned(body.into_bytes());
            let length = body.len() as i64;
            let stream = gio::MemoryInputStream::from_bytes(&body);
            let response = webkit6::URISchemeResponse::new(&stream, length);
            response.set_status(u32::from(rule.status), None);
            response.set_content_type(&rule.content_type);
            // A page of any site may read the answer, as it could read
            // the real one it stands for.
            let headers =
                webkit6::soup::MessageHeaders::new(webkit6::soup::MessageHeadersType::Response);
            headers.append("Access-Control-Allow-Origin", "*");
            headers.append("Cache-Control", "no-store");
            response.set_http_headers(headers);
            request.finish_with_response(&response);
        });
        if let Some(security) = context.security_manager() {
            security.register_uri_scheme_as_cors_enabled(MOCK_SCHEME);
            security.register_uri_scheme_as_secure(MOCK_SCHEME);
        }
        INSTALLED.with(|installed| installed.replace(Some(extension.clone())));
        Ok(extension)
    }

    /// Writes the library into the directory, which it makes when needed.
    fn write_library(&self) -> Result<(), String> {
        let failed = |what: &str, error: std::io::Error| format!("{what}: {error}");
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.directory)
            .map_err(|error| failed("The extension directory could not be made", error))?;
        let library = self.directory.join(LIBRARY_NAME);
        // A library of an earlier run may be mapped by a process that is
        // still ending: replace the file, do not write into it.
        let _ = std::fs::remove_file(&library);
        std::io::Write::write_all(
            &mut std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o500)
                .open(&library)
                .map_err(|error| failed("The extension could not be written", error))?,
            LIBRARY,
        )
        .map_err(|error| failed("The extension could not be written", error))
    }

    pub(crate) fn rules_path(&self) -> PathBuf {
        self.directory.join(RULES_NAME)
    }

    fn write_rules(
        &self,
        headers: &[(String, String)],
        mocks: &[MockRule],
        redirects: &[(String, String)],
    ) -> Result<(), String> {
        // Written beside and moved over: the web process never reads half
        // a file.
        let fresh = self.directory.join(format!("{RULES_NAME}.new"));
        let _ = std::fs::remove_file(&fresh);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&fresh)
            .and_then(|mut file| {
                std::io::Write::write_all(
                    &mut file,
                    rules_text(headers, mocks, redirects).as_bytes(),
                )
            })
            .and_then(|()| std::fs::rename(&fresh, self.rules_path()))
            .map_err(|error| format!("The rules of the extension could not be written: {error}"))
    }

    /// Gives the extension the headers to add and the requests to mock.
    pub fn set_rules(
        &self,
        headers: &[(String, String)],
        mocks: &[MockRule],
        redirects: &[(String, String)],
    ) -> Result<(), String> {
        self.mocks.replace(mocks.to_vec());
        self.write_rules(headers, mocks, redirects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_lines_of_three_fields() {
        let mock = |pattern: &str| MockRule {
            pattern: pattern.to_owned(),
            status: 200,
            content_type: "text/plain".to_owned(),
            body: "x".to_owned(),
        };
        assert_eq!(rules_text(&[], &[], &[]), "");
        assert_eq!(
            rules_text(
                &[],
                &[],
                &[(
                    "https://cdn.example/*".to_owned(),
                    "http://127.0.0.1:9/a\tb".to_owned()
                )]
            ),
            "R\thttp://127.0.0.1:9/a b\t^https:\\/\\/cdn\\.example\\/.*$\n"
        );
        assert_eq!(
            rules_text(
                &[("X-Agent".to_owned(), "a\tb".to_owned())],
                &[mock("*/api/user"), mock("https://a.example/x.png")],
                &[]
            ),
            "H\tX-Agent\ta b\nM\t0\t^.*\\/api\\/user$\nM\t1\t^https:\\/\\/a\\.example\\/x\\.png$\n"
        );
    }

    #[test]
    fn a_made_up_answer_names_the_address_it_stands_for() {
        assert_eq!(
            original_address(
                "bitter-mock://shop.example/rule/3?https%3A%2F%2Fshop.example%2Fa%3Fb%3D1"
            ),
            Some("https://shop.example/a?b=1".to_owned())
        );
        assert_eq!(
            mock_parts("bitter-mock://[::1]/rule/12?http%3A%2F%2F%5B%3A%3A1%5D%2F"),
            Some(("12", "http%3A%2F%2F%5B%3A%3A1%5D%2F"))
        );
        assert_eq!(
            original_address("bitter-mock:///rule/0?file%3A%2F%2F%2Ftmp%2Fa.html"),
            Some("file:///tmp/a.html".to_owned())
        );
        assert_eq!(original_address("https://shop.example/"), None);
        // The form before the host was kept: a fixed host, which the
        // network process does not let a page's process use.
        assert_eq!(original_address("bitter-mock://rule/3?x"), None);
        assert_eq!(
            with_base("<html><head><title>x</title>", "https://a.example/d/"),
            "<html><head><base href=\"https://a.example/d/\"><title>x</title>"
        );
        assert_eq!(
            with_base("<p>hi", "https://a.example/?a&b"),
            "<base href=\"https://a.example/?a&amp;b\"><p>hi"
        );
        assert_eq!(
            with_base("<base href=/x><p>", "https://a.example/"),
            "<base href=/x><p>"
        );
    }

    #[test]
    fn inside_flatpak_the_extension_is_where_web_processes_can_see_it() {
        let control = Path::new("/run/user/1000/app/br.com.example/bitter-browser");
        assert_eq!(directory_for(control, None), control.join("webext"));
        let cache = Path::new("/home/a/.var/app/br.com.example/cache");
        let main = directory_for(control, Some(cache));
        assert_eq!(
            main,
            cache.join("bitter-browser/webext/run/user/1000/app/br.com.example/bitter-browser")
        );
        // Each session has an extension, and so rules, of its own.
        assert_ne!(
            directory_for(&control.join("sessions/side"), Some(cache)),
            main
        );
    }

    #[test]
    fn the_embedded_library_is_a_shared_object() {
        assert_eq!(&LIBRARY[..4], b"\x7fELF");
    }
}
