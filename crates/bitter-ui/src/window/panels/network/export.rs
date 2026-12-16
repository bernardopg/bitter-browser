//! *Copy as cURL* of the Network panel (DEV-05.4).

use bitter_agent::protocol::secret_header;

/// `text` as one argument of a POSIX shell: in single quotes, with each
/// single quote closed, escaped and opened again.
pub(super) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Headers `curl` writes itself from the command: copying them would
/// give wrong values once the command changes.
const OWN: &[&str] = &["host", "content-length", "connection"];

/// A `curl` command that sends the request again: its method, address,
/// headers and the body the page reported. Cookies, authorization and
/// the other secret headers are left out unless `secrets`.
pub(super) fn curl(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&str>,
    secrets: bool,
) -> String {
    let mut parts = vec![format!("curl {}", quote(url))];
    let has_body = body.is_some_and(|body| !body.contains('\0'));
    let implied = if has_body { "POST" } else { "GET" };
    if !method.eq_ignore_ascii_case(implied) {
        parts.push(format!("-X {}", quote(method)));
    }
    let mut compressed = false;
    for (name, value) in headers {
        let lower = name.to_ascii_lowercase();
        if OWN.contains(&lower.as_str()) || (!secrets && secret_header(name)) {
            continue;
        }
        compressed |= lower == "accept-encoding";
        parts.push(format!("-H {}", quote(&format!("{name}: {value}"))));
    }
    match body {
        Some(body) if has_body => parts.push(format!("--data-raw {}", quote(body))),
        // A shell argument cannot carry a NUL byte.
        Some(_) => parts.push("# The body holds a NUL byte and is left out.".to_owned()),
        None => {}
    }
    if compressed {
        parts.push("--compressed".to_owned());
    }
    parts.join(" \\\n  ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn quotes_survive_a_shell() {
        assert_eq!(quote("plain"), "'plain'");
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(
            quote("$(rm -rf ~) `x` \"y\"\n"),
            "'$(rm -rf ~) `x` \"y\"\n'"
        );
    }

    #[test]
    fn a_curl_command_leaves_secrets_out_unless_asked() {
        let headers = pairs(&[
            ("Accept", "*/*"),
            ("Cookie", "id=1"),
            ("Authorization", "Bearer t"),
            ("Host", "a.test"),
            ("Accept-Encoding", "gzip"),
            ("X-Note", "it's"),
        ]);
        let plain = curl("GET", "https://a.test/x?q=1&r=2", &headers, None, false);
        assert_eq!(
            plain,
            "curl 'https://a.test/x?q=1&r=2' \\\n  -H 'Accept: */*' \\\n  \
             -H 'Accept-Encoding: gzip' \\\n  -H 'X-Note: it'\\''s' \\\n  --compressed"
        );
        let all = curl("GET", "https://a.test/", &headers, None, true);
        assert!(all.contains("-H 'Cookie: id=1'"), "{all}");
        assert!(all.contains("-H 'Authorization: Bearer t'"), "{all}");
        assert!(!all.contains("Host"), "{all}");

        let post = curl("POST", "https://a.test/f", &[], Some("a=1&b='2'"), false);
        assert_eq!(
            post,
            "curl 'https://a.test/f' \\\n  --data-raw 'a=1&b='\\''2'\\'''"
        );
        let put = curl("PUT", "https://a.test/f", &[], Some("{}"), false);
        assert!(put.starts_with("curl 'https://a.test/f' \\\n  -X 'PUT' \\\n  --data-raw '{}'"));
        let delete = curl("DELETE", "https://a.test/f", &[], None, false);
        assert!(delete.ends_with("-X 'DELETE'"), "{delete}");
        let nul = curl("POST", "https://a.test/f", &[], Some("a\0b"), false);
        assert!(
            nul.contains("-X 'POST'") && nul.ends_with("left out."),
            "{nul}"
        );
    }
}
