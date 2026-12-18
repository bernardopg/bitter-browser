//! The navigation policy: where a page may send the browser.
//!
//! Addresses the user types and links from other applications are checked
//! where they enter (`navigation_target`, `external_uri`). This module
//! decides the navigations a *page* starts: links, scripts, redirects and
//! frames. The written policy is `docs/navigation-policy.md`.

/// Why a navigation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A web page tried to open a file on this computer.
    LocalFile,
    /// A web page tried to open one of the browser's own pages.
    InternalPage,
    /// An address for another application, without a click or key press.
    ExternalWithoutGesture,
    /// Not an address the browser or another application can take.
    Unsupported,
}

impl Refusal {
    /// What the user is told when their own click was refused.
    pub fn message(self) -> &'static str {
        match self {
            Self::LocalFile => crate::i18n::tr("Web pages cannot open files on this computer."),
            Self::InternalPage => crate::i18n::tr("Web pages cannot open browser pages."),
            Self::ExternalWithoutGesture => {
                crate::i18n::tr("A page tried to open another application.")
            }
            Self::Unsupported => crate::i18n::tr("This address cannot be opened."),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The engine loads the address.
    Allow,
    Refuse(Refusal),
    /// The address belongs to another application; ask before handing it
    /// over.
    External,
}

/// The lower-case scheme of an address, when it has a well-formed one.
pub fn scheme(address: &str) -> Option<String> {
    let (scheme, _) = address.trim_start().split_once(':')?;
    let mut bytes = scheme.bytes();
    (bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic())
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte)))
    .then(|| scheme.to_ascii_lowercase())
}

/// Decides a navigation that the page at `source` started towards `target`.
/// `user_gesture` says whether a click or key press caused it.
pub fn decide(source: &str, target: &str, user_gesture: bool) -> Decision {
    let Some(target_scheme) = scheme(target) else {
        return Decision::Refuse(Refusal::Unsupported);
    };
    let source_scheme = scheme(source).unwrap_or_default();
    match target_scheme.as_str() {
        "http" | "https" => Decision::Allow,
        // The engine applies its own rules to these page-made documents.
        "blob" | "data" | "javascript" => Decision::Allow,
        // WebKit's built-in PDF viewer and resources.
        "webkit-pdfjs-viewer" | "resource" => Decision::Allow,
        "about" => {
            let page = target.trim_start()[6..]
                .split(['#', '?'])
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if matches!(page.as_str(), "blank" | "srcdoc") {
                Decision::Allow
            } else {
                Decision::Refuse(Refusal::Unsupported)
            }
        }
        "file" if source_scheme == "file" => Decision::Allow,
        "file" => Decision::Refuse(Refusal::LocalFile),
        "bitter" if source_scheme == "bitter" => Decision::Allow,
        "bitter" => Decision::Refuse(Refusal::InternalPage),
        // Script-like schemes are never handed to another application.
        "vbscript" | "view-source" | "wyciwyg" | "chrome" | "jar" => {
            Decision::Refuse(Refusal::Unsupported)
        }
        _ if user_gesture => Decision::External,
        _ => Decision::Refuse(Refusal::ExternalWithoutGesture),
    }
}

/// Decides where a page that is loading may redirect, from `source` to
/// `target`. A server redirect stays on the web: `http` and `https` only.
/// Anything else is refused, also what a page itself may open, because no
/// site has a reason to redirect to a page-made document; other
/// applications are reached as from a page, only after a click.
pub fn decide_redirect(source: &str, target: &str, user_gesture: bool) -> Decision {
    match decide(source, target, user_gesture) {
        Decision::Allow if !matches!(scheme(target).as_deref(), Some("http" | "https")) => {
            Decision::Refuse(Refusal::Unsupported)
        }
        decision => decision,
    }
}

/// A short form of an address for a question to the user: no more than
/// `limit` characters, with the cut marked.
pub fn shortened(address: &str, limit: usize) -> String {
    let clean: String = address.chars().filter(|ch| !ch.is_control()).collect();
    if clean.chars().count() <= limit {
        clean
    } else {
        let head: String = clean.chars().take(limit.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Decision::*;

    const WEB: &str = "https://example.test/page";

    #[test]
    fn web_addresses_and_page_made_documents_load() {
        for target in [
            "https://other.example.test/",
            "http://127.0.0.1:8080/x",
            "HTTPS://UPPER.example.test/",
            "  https://spaced.example.test/",
            "about:blank",
            "about:blank#anchor",
            "ABOUT:SRCDOC",
            "blob:https://example.test/1c2f",
            "data:text/html,<p>x</p>",
            "javascript:void(0)",
            "webkit-pdfjs-viewer://pdfjs/web/viewer.html",
        ] {
            for gesture in [false, true] {
                assert_eq!(decide(WEB, target, gesture), Allow, "{target}");
            }
        }
    }

    #[test]
    fn web_pages_cannot_reach_files_or_browser_pages() {
        for (source, gesture) in [
            (WEB, true),
            (WEB, false),
            ("http://127.0.0.1/", true),
            ("data:text/html,x", true),
            ("about:blank", true),
            ("", true),
        ] {
            assert_eq!(
                decide(source, "file:///etc/passwd", gesture),
                Refuse(Refusal::LocalFile),
                "{source}"
            );
            assert_eq!(
                decide(source, "FILE:///etc/passwd", gesture),
                Refuse(Refusal::LocalFile)
            );
            for target in [
                "bitter://history",
                "bitter://history/delete?url=https%3A%2F%2Fexample.test%2F",
                "bitter://bookmarks/delete?url=x",
                "bitter://settings",
                "Bitter://newtab",
            ] {
                assert_eq!(
                    decide(source, target, gesture),
                    Refuse(Refusal::InternalPage),
                    "{source} -> {target}"
                );
            }
        }
        // A local file may link to another, and internal pages to each other.
        assert_eq!(
            decide("file:///home/a.html", "file:///home/b.html", false),
            Allow
        );
        assert_eq!(
            decide("bitter://history", "bitter://bookmarks", true),
            Allow
        );
        // But a local file is not a browser page, and the reverse.
        assert_eq!(
            decide("file:///home/a.html", "bitter://history", true),
            Refuse(Refusal::InternalPage)
        );
        assert_eq!(
            decide("bitter://history", "file:///etc/passwd", true),
            Refuse(Refusal::LocalFile)
        );
    }

    #[test]
    fn other_applications_need_a_click_and_a_question() {
        for target in [
            "mailto:someone@example.test",
            "tel:+5511999999999",
            "magnet:?xt=urn:btih:abc",
            "ftp://files.example.test/",
            "custom+app.scheme-1:payload",
            "steam://run/1",
        ] {
            assert_eq!(decide(WEB, target, true), External, "{target}");
            assert_eq!(
                decide(WEB, target, false),
                Refuse(Refusal::ExternalWithoutGesture),
                "{target}"
            );
        }
    }

    #[test]
    fn malformed_and_script_like_addresses_are_refused() {
        for target in [
            "",
            "   ",
            "no scheme at all",
            "://missing",
            "1http://digit-first.test/",
            "ht tp://space.test/",
            "bad_scheme://x",
            "about:config",
            "about:",
            "about:blankish",
            "vbscript:msgbox(1)",
            "view-source:https://example.test/",
            "chrome://settings",
            "jar:file:///x!/y",
        ] {
            for gesture in [false, true] {
                assert_eq!(
                    decide(WEB, target, gesture),
                    Refuse(Refusal::Unsupported),
                    "{target:?}"
                );
            }
        }
    }

    #[test]
    fn schemes_are_read_strictly() {
        assert_eq!(scheme("HTTPS://x").as_deref(), Some("https"));
        assert_eq!(scheme("a+b-c.d:x").as_deref(), Some("a+b-c.d"));
        assert_eq!(scheme("mailto:x").as_deref(), Some("mailto"));
        assert_eq!(scheme("no-colon"), None);
        assert_eq!(scheme(":empty"), None);
        assert_eq!(scheme("9x:digit"), None);
        assert_eq!(scheme("a b:space"), None);
    }

    #[test]
    fn refusals_explain_themselves_and_addresses_are_shortened() {
        for refusal in [
            Refusal::LocalFile,
            Refusal::InternalPage,
            Refusal::ExternalWithoutGesture,
            Refusal::Unsupported,
        ] {
            assert!(refusal.message().ends_with('.'));
        }
        assert_eq!(shortened("mailto:a@b.test", 40), "mailto:a@b.test");
        assert_eq!(shortened("abcdefghij", 5), "abcd…");
        assert_eq!(shortened("line\nbreak\u{0007}", 40), "linebreak");
        assert_eq!(shortened("ação", 3), "aç…");
    }

    #[test]
    fn redirects_stay_on_the_web() {
        for target in ["https://other.example.test/", "http://127.0.0.1:8080/x"] {
            assert_eq!(decide_redirect(WEB, target, false), Allow, "{target}");
        }
        for target in [
            "data:text/html,<p>x</p>",
            "javascript:void(0)",
            "blob:https://example.test/1c2f",
            "about:blank",
            "about:config",
            "vbscript:x",
            "not an address",
        ] {
            for gesture in [false, true] {
                assert_eq!(
                    decide_redirect(WEB, target, gesture),
                    Refuse(Refusal::Unsupported),
                    "{target}"
                );
            }
        }
        assert_eq!(
            decide_redirect(WEB, "file:///etc/passwd", false),
            Refuse(Refusal::LocalFile)
        );
        assert_eq!(
            decide_redirect(WEB, "bitter://settings", true),
            Refuse(Refusal::InternalPage)
        );
        assert_eq!(
            decide_redirect(WEB, "mailto:a@example.test", false),
            Refuse(Refusal::ExternalWithoutGesture)
        );
        assert_eq!(
            decide_redirect(WEB, "mailto:a@example.test", true),
            External
        );
    }
}
