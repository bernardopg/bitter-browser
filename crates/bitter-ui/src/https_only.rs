//! HTTPS-only mode: plain HTTP page loads are retried over HTTPS, and the
//! user is asked before a site that has no secure version is opened.
//!
//! The upgrade is the engine's: a content filter ([`filter_rules`]) asks
//! for the HTTPS version of every page loaded over plain HTTP, in the web
//! process, before the request is sent. Only that place knows whether a
//! navigation is the page's own or one of a frame inside it, which the
//! browser's navigation policy cannot tell apart.

use std::net::IpAddr;

/// The name of the content filter of HTTPS-only mode.
pub const FILTER_ID: &str = "bitter-https-only";

/// The content filter of HTTPS-only mode, for WebKit to compile.
///
/// A page (the top document of a tab, never a frame inside it) asked for
/// over plain HTTP is asked for over HTTPS instead. The engine changes
/// addresses on the default port only; one with another port is blocked
/// instead, and the browser asks for its HTTPS version itself. Hosts that
/// [`is_local`] names, and the `allowed` hosts the user chose to open
/// over HTTP, are left alone. Addresses are matched as the engine writes
/// them: scheme and host in lower case, a path after the host.
pub fn filter_rules(allowed: &[String]) -> String {
    let rule = |filter: String, action: &str| {
        serde_json::json!({
            "trigger": { "url-filter": filter, "resource-type": ["top-document"] },
            "action": { "type": action },
        })
    };
    // The start of an address up to its host, with any user name.
    const START: &str = "^http://([^/@]*@)?";
    // The end of a host: a final dot, then a port or the path.
    const END: &str = "\\.?[:/]";
    let mut rules = vec![
        rule("^http:".to_owned(), "make-https"),
        rule(format!("{START}[^/]*:[0-9]+/"), "block"),
    ];
    let mut local: Vec<String> = vec![
        // A name without dots.
        "[^./:@\\[]+".to_owned(),
        "127\\.[0-9]+\\.[0-9]+\\.[0-9]+".to_owned(),
        "10\\.[0-9]+\\.[0-9]+\\.[0-9]+".to_owned(),
        "192\\.168\\.[0-9]+\\.[0-9]+".to_owned(),
        "172\\.1[6-9]\\.[0-9]+\\.[0-9]+".to_owned(),
        "172\\.2[0-9]\\.[0-9]+\\.[0-9]+".to_owned(),
        "172\\.3[01]\\.[0-9]+\\.[0-9]+".to_owned(),
        "169\\.254\\.[0-9]+\\.[0-9]+".to_owned(),
        "0\\.0\\.0\\.0".to_owned(),
        "\\[::1?\\]".to_owned(),
        // Unique local (fc00::/7) and link-local (fe80::/10) addresses: the
        // engine writes each group without leading zeros, so these have four
        // digits.
        "\\[f[cd][0-9a-f][0-9a-f]:[^/]*\\]".to_owned(),
        "\\[fe[89ab][0-9a-f]:[^/]*\\]".to_owned(),
    ];
    local.extend(
        LOCAL_SUFFIXES
            .iter()
            .map(|suffix| format!("[^/:@]*{}", escape(suffix))),
    );
    local.extend(allowed.iter().map(|host| escape(host)));
    rules.extend(
        local
            .into_iter()
            .map(|host| rule(format!("{START}{host}{END}"), "ignore-previous-rules")),
    );
    serde_json::Value::Array(rules).to_string()
}

/// `text` as a pattern of the engine's regular expressions that matches
/// only itself.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if !(character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | ':' | '%')) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Name endings of hosts that cannot get a public certificate.
const LOCAL_SUFFIXES: [&str; 7] = [
    ".localhost",
    ".local",
    ".lan",
    ".home",
    ".internal",
    ".home.arpa",
    ".test",
];

/// The HTTPS address to load instead of `uri`, when it must be upgraded.
/// Sites the user chose to open over HTTP keep their address.
pub fn upgrade(uri: &str, allowed_insecure: impl Fn(&str) -> bool) -> Option<String> {
    let mut url = url::Url::parse(uri).ok()?;
    if url.scheme() != "http" {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    if is_local(&host) || allowed_insecure(&host) {
        return None;
    }
    let port = url.port();
    url.set_scheme("https").ok()?;
    // An explicit port 80 cannot speak TLS; use the HTTPS default instead.
    if port == Some(80) {
        url.set_port(None).ok()?;
    }
    Some(url.into())
}

/// Whether `failed` (an HTTPS address) is the upgrade of `original`.
pub fn is_upgrade_of(original: &str, failed: &str) -> bool {
    let (Ok(original), Ok(failed)) = (url::Url::parse(original), url::Url::parse(failed)) else {
        return false;
    };
    original.scheme() == "http"
        && failed.scheme() == "https"
        && original.host_str().map(str::to_ascii_lowercase)
            == failed.host_str().map(str::to_ascii_lowercase)
}

/// Hosts that cannot get a public certificate: loopback, private networks
/// and names without a public suffix.
pub fn is_local(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(address) = host.parse::<IpAddr>() {
        return match address {
            IpAddr::V4(address) => {
                address.is_loopback()
                    || address.is_private()
                    || address.is_link_local()
                    || address.is_unspecified()
            }
            IpAddr::V6(address) => {
                address.is_loopback()
                    || address.is_unspecified()
                    // Unique local (fc00::/7) and link-local (fe80::/10).
                    || (address.segments()[0] & 0xfe00) == 0xfc00
                    || (address.segments()[0] & 0xffc0) == 0xfe80
            }
        };
    }
    let host = host.trim_end_matches('.');
    !host.contains('.') || LOCAL_SUFFIXES.iter().any(|suffix| host.ends_with(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_sites_are_upgraded_keeping_path_and_custom_ports() {
        let never = |_: &str| false;
        assert_eq!(
            upgrade("http://Example.com/a?b=1#c", never).as_deref(),
            Some("https://example.com/a?b=1#c")
        );
        assert_eq!(
            upgrade("http://example.com:80/x", never).as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            upgrade("http://example.com:8080/x", never).as_deref(),
            Some("https://example.com:8080/x")
        );
        for unchanged in [
            "https://example.com/",
            "file:///tmp/a.html",
            "bitter://history",
            "about:blank",
            "not a url",
        ] {
            assert_eq!(upgrade(unchanged, never), None, "{unchanged}");
        }
        assert_eq!(
            upgrade("http://legacy.example.com/", |host| host
                == "legacy.example.com"),
            None
        );
    }

    #[test]
    fn local_and_private_hosts_stay_on_http() {
        for local in [
            "localhost",
            "router",
            "printer.local",
            "nas.lan",
            "app.localhost",
            "site.test",
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.1",
            "172.16.4.2",
            "169.254.1.1",
            "[::1]",
            "fd12::1",
            "fe80::1",
        ] {
            assert!(is_local(local), "{local}");
            assert_eq!(upgrade(&format!("http://{local}/"), |_| false), None);
        }
        for public in [
            "example.com",
            "8.8.8.8",
            "2001:4860::8888",
            "news.example.co.uk",
        ] {
            assert!(!is_local(public), "{public}");
        }
    }

    #[test]
    fn local_host_detection_handles_trailing_dots() {
        assert!(is_local("localhost."));
        assert!(is_local("printer.local."));
        assert!(is_local("app.home.arpa."));
        assert!(!is_local("example.com."));
        assert_eq!(
            upgrade("http://localhost./", |_| false),
            None,
            "trailing-dot localhost should stay on http"
        );
    }

    #[test]
    fn the_filter_upgrades_pages_and_leaves_local_and_allowed_hosts_alone() {
        let rules: serde_json::Value =
            serde_json::from_str(&filter_rules(&["legacy.example.com".to_owned()])).unwrap();
        let rules = rules.as_array().unwrap();
        let action = |rule: &serde_json::Value| rule["action"]["type"].as_str().unwrap().to_owned();
        let filter =
            |rule: &serde_json::Value| rule["trigger"]["url-filter"].as_str().unwrap().to_owned();
        // Pages only: frames, scripts and images are the engine's.
        for rule in rules {
            assert_eq!(
                rule["trigger"]["resource-type"],
                serde_json::json!(["top-document"])
            );
        }
        assert_eq!(
            (action(&rules[0]), filter(&rules[0])),
            ("make-https".into(), "^http:".into())
        );
        assert_eq!(
            (action(&rules[1]), filter(&rules[1])),
            ("block".into(), "^http://([^/@]*@)?[^/]*:[0-9]+/".into())
        );
        // Every exception comes after the rules it cancels.
        assert!(
            rules[2..]
                .iter()
                .all(|rule| action(rule) == "ignore-previous-rules")
        );
        let exceptions: Vec<String> = rules[2..].iter().map(filter).collect();
        assert!(
            exceptions
                .contains(&"^http://([^/@]*@)?127\\.[0-9]+\\.[0-9]+\\.[0-9]+\\.?[:/]".to_owned())
        );
        assert!(exceptions.contains(&"^http://([^/@]*@)?[^/:@]*\\.home\\.arpa\\.?[:/]".to_owned()));
        assert_eq!(
            exceptions.last().map(String::as_str),
            Some("^http://([^/@]*@)?legacy\\.example\\.com\\.?[:/]")
        );
        assert_eq!(rules.len(), 2 + 12 + LOCAL_SUFFIXES.len() + 1);
    }

    #[test]
    fn allowed_hosts_match_only_themselves() {
        assert_eq!(escape("a-b.example"), "a-b\\.example");
        assert_eq!(escape("[fd12::1]"), "\\[fd12::1\\]");
        assert_eq!(escape("xn--bcher-kva.example"), "xn--bcher-kva\\.example");
    }

    #[test]
    fn recognizes_the_failed_upgrade_of_a_page() {
        assert!(is_upgrade_of(
            "http://Example.com/a",
            "https://example.com/a"
        ));
        assert!(is_upgrade_of(
            "http://example.com/a",
            "https://example.com/other"
        ));
        assert!(!is_upgrade_of("http://example.com/", "https://other.com/"));
        assert!(!is_upgrade_of(
            "https://example.com/",
            "https://example.com/"
        ));
        assert!(!is_upgrade_of("not a url", "https://example.com/"));
        assert!(!is_upgrade_of("http://example.com/", "not a url"));
    }
}
