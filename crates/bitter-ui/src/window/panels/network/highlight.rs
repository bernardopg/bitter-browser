//! Syntax colors for the response bodies of the Network panel
//! (DEV-05.3): a small lexer for JSON, HTML, CSS and JavaScript.
//!
//! It finds three kinds of token and nothing else: names (keys, tags,
//! properties, keywords), quoted text and comments. Everything else stays
//! plain text, as the brand book asks of the panels. It never fails: text
//! it does not understand stays plain.

use std::ops::Range;

/// The language of a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Syntax {
    Json,
    Html,
    Css,
    Script,
    Plain,
}

/// What a colored stretch of text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Token {
    /// A key, tag, property or keyword: the accent color.
    Name,
    /// Quoted text: the success color.
    Text,
    /// A comment: italic, in the text color.
    Comment,
}

/// The language of a body, from its MIME type, else its address.
pub(super) fn syntax(mime: &str, url: &str) -> Syntax {
    let essence = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match essence.as_str() {
        "application/json" | "text/json" | "application/manifest+json" => return Syntax::Json,
        "text/html"
        | "application/xhtml+xml"
        | "image/svg+xml"
        | "application/xml"
        | "text/xml" => return Syntax::Html,
        "text/css" => return Syntax::Css,
        _ if essence.ends_with("+json") => return Syntax::Json,
        _ if essence.ends_with("+xml") => return Syntax::Html,
        _ if essence.contains("javascript") || essence.contains("ecmascript") => {
            return Syntax::Script;
        }
        _ => {}
    }
    let path = url::Url::parse(url)
        .map(|url| url.path().to_ascii_lowercase())
        .unwrap_or_default();
    match path.rsplit_once('.').map_or("", |(_, extension)| extension) {
        "json" | "map" | "webmanifest" => Syntax::Json,
        "html" | "htm" | "svg" | "xml" => Syntax::Html,
        "css" => Syntax::Css,
        "js" | "mjs" | "cjs" => Syntax::Script,
        _ => Syntax::Plain,
    }
}

/// The colored stretches of `text`, as byte ranges in order.
pub(super) fn spans(syntax: Syntax, text: &str) -> Vec<(Range<usize>, Token)> {
    let mut out = Vec::new();
    match syntax {
        Syntax::Json => json(text, 0, &mut out),
        Syntax::Html => html(text, &mut out),
        Syntax::Css => css(text, 0, &mut out),
        Syntax::Script => script(text, 0, &mut out),
        Syntax::Plain => {}
    }
    out
}

/// The end of a quoted text that starts at `start` (on its quote), past
/// its closing quote; the end of the line or of the text when it is not
/// closed.
fn quoted(bytes: &[u8], start: usize, multiline: bool) -> usize {
    let quote = bytes[start];
    let mut at = start + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'\n' if !multiline => return at,
            byte if byte == quote => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

fn json(text: &str, offset: usize, out: &mut Vec<(Range<usize>, Token)>) {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'"' {
            let end = quoted(bytes, at, false).min(bytes.len());
            let mut next = end;
            while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                next += 1;
            }
            let token = if bytes.get(next) == Some(&b':') {
                Token::Name
            } else {
                Token::Text
            };
            out.push((offset + at..offset + end, token));
            at = end;
        } else {
            at += 1;
        }
    }
}

const KEYWORDS: &[&str] = &[
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "null",
    "of",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

fn script(text: &str, offset: usize, out: &mut Vec<(Range<usize>, Token)>) {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                let end = text[at..].find('\n').map_or(bytes.len(), |line| at + line);
                out.push((offset + at..offset + end, Token::Comment));
                at = end;
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                let end = text[at + 2..]
                    .find("*/")
                    .map_or(bytes.len(), |close| at + 2 + close + 2);
                out.push((offset + at..offset + end, Token::Comment));
                at = end;
            }
            b'"' | b'\'' | b'`' => {
                let end = quoted(bytes, at, byte == b'`');
                out.push((offset + at..offset + end, Token::Text));
                at = end;
            }
            _ if is_word(byte) => {
                let start = at;
                while at < bytes.len() && is_word(bytes[at]) {
                    at += 1;
                }
                let preceded = start > 0 && bytes[start - 1] == b'.';
                if !preceded && KEYWORDS.contains(&&text[start..at]) {
                    out.push((offset + start..offset + at, Token::Name));
                }
            }
            _ => at += 1,
        }
    }
}

fn css(text: &str, offset: usize, out: &mut Vec<(Range<usize>, Token)>) {
    let bytes = text.as_bytes();
    let mut at = 0;
    // Braces deep: outside every block is a selector or an at-rule.
    let mut depth = 0usize;
    // Where the selector or property being read began.
    let mut name: Option<usize> = None;
    let close = |name: &mut Option<usize>, end: usize, out: &mut Vec<(Range<usize>, Token)>| {
        if let Some(start) = name.take() {
            let trimmed = text[start..end].trim_end();
            if !trimmed.is_empty() {
                out.push((offset + start..offset + start + trimmed.len(), Token::Name));
            }
        }
    };
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                close(&mut name, at, out);
                let end = text[at + 2..]
                    .find("*/")
                    .map_or(bytes.len(), |close| at + 2 + close + 2);
                out.push((offset + at..offset + end, Token::Comment));
                at = end;
            }
            b'"' | b'\'' => {
                close(&mut name, at, out);
                let end = quoted(bytes, at, false);
                out.push((offset + at..offset + end, Token::Text));
                at = end;
            }
            b'{' => {
                close(&mut name, at, out);
                depth += 1;
                at += 1;
            }
            b'}' => {
                name = None;
                depth = depth.saturating_sub(1);
                at += 1;
            }
            b':' if depth > 0 && name.is_some() => {
                // A property; nested rules (`a:hover {`) stay names.
                let rest = &text[at..];
                let nested = rest
                    .find(['{', ';', '}'])
                    .is_some_and(|stop| rest.as_bytes()[stop] == b'{');
                if !nested {
                    close(&mut name, at, out);
                }
                at += 1;
            }
            b';' => {
                name = None;
                at += 1;
            }
            _ if byte.is_ascii_whitespace() => at += 1,
            _ => {
                if name.is_none() && (depth == 0 || is_start_of_property(text, at)) {
                    name = Some(at);
                }
                at += 1;
            }
        }
    }
    if depth == 0 {
        close(&mut name, bytes.len(), out);
    }
}

/// Whether a property, or a nested rule, starts at `at`: the first
/// character after `{` or `;` and the spaces that follow it.
fn is_start_of_property(text: &str, at: usize) -> bool {
    text[..at]
        .trim_end()
        .as_bytes()
        .last()
        .is_some_and(|byte| matches!(byte, b'{' | b';' | b'}'))
}

fn html(text: &str, out: &mut Vec<(Range<usize>, Token)>) {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'<' {
            at += 1;
            continue;
        }
        if text[at..].starts_with("<!--") {
            let end = text[at + 4..]
                .find("-->")
                .map_or(bytes.len(), |close| at + 4 + close + 3);
            out.push((at..end, Token::Comment));
            at = end;
            continue;
        }
        // A tag: its name, then its attributes up to `>`.
        let start = at;
        at += 1;
        if matches!(bytes.get(at), Some(b'/' | b'!' | b'?')) {
            at += 1;
        }
        let name_start = at;
        // A name starts with a letter: `a <3` is text.
        if !bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        while at < bytes.len() && (is_word(bytes[at]) || matches!(bytes[at], b'-' | b':')) {
            at += 1;
        }
        if at == name_start {
            continue;
        }
        let tag = text[name_start..at].to_ascii_lowercase();
        out.push((start..at, Token::Name));
        while at < bytes.len() && bytes[at] != b'>' {
            match bytes[at] {
                b'"' | b'\'' => {
                    let end = quoted(bytes, at, true);
                    out.push((at..end, Token::Text));
                    at = end;
                }
                _ => at += 1,
            }
        }
        if at < bytes.len() {
            out.push((at..at + 1, Token::Name));
            at += 1;
        }
        // The contents of a script or a style, in their own language.
        let opening = bytes[start + 1] != b'/';
        if opening && (tag == "script" || tag == "style") {
            let close = format!("</{tag}");
            let end = text[at..]
                .to_ascii_lowercase()
                .find(&close)
                .map_or(bytes.len(), |found| at + found);
            if tag == "script" {
                script(&text[at..end], at, out);
            } else {
                css(&text[at..end], at, out);
            }
            at = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colored words of `text`.
    fn colored(syntax: Syntax, text: &str) -> Vec<(&str, Token)> {
        spans(syntax, text)
            .into_iter()
            .map(|(range, token)| (&text[range], token))
            .collect()
    }

    #[test]
    fn the_language_comes_from_the_mime_type_then_the_address() {
        assert_eq!(syntax("application/json; charset=utf-8", ""), Syntax::Json);
        assert_eq!(syntax("application/problem+json", ""), Syntax::Json);
        assert_eq!(syntax("TEXT/HTML", ""), Syntax::Html);
        assert_eq!(syntax("image/svg+xml", ""), Syntax::Html);
        assert_eq!(syntax("text/css", ""), Syntax::Css);
        assert_eq!(syntax("application/x-javascript", ""), Syntax::Script);
        assert_eq!(syntax("", "https://a.test/app.mjs?v=2"), Syntax::Script);
        assert_eq!(
            syntax("text/plain", "https://a.test/data.json"),
            Syntax::Json
        );
        assert_eq!(syntax("text/plain", "https://a.test/notes"), Syntax::Plain);
        assert!(spans(Syntax::Plain, "\"text\"").is_empty());
    }

    #[test]
    fn json_keys_are_names_and_values_text() {
        assert_eq!(
            colored(
                Syntax::Json,
                r#"{"answer" : 42, "list": ["a\"b", true], "x": "c:d"}"#
            ),
            [
                (r#""answer""#, Token::Name),
                (r#""list""#, Token::Name),
                (r#""a\"b""#, Token::Text),
                (r#""x""#, Token::Name),
                (r#""c:d""#, Token::Text),
            ]
        );
        // A quote that is never closed colors the rest of its line only.
        assert_eq!(
            colored(Syntax::Json, "\"open\n\"next\""),
            [("\"open", Token::Text), ("\"next\"", Token::Text)]
        );
    }

    #[test]
    fn script_keywords_text_and_comments() {
        assert_eq!(
            colored(
                Syntax::Script,
                "const a = 'x'; // note\nif (a.new) { return `t\n${a}`; } /* end */"
            ),
            [
                ("const", Token::Name),
                ("'x'", Token::Text),
                ("// note", Token::Comment),
                ("if", Token::Name),
                ("return", Token::Name),
                ("`t\n${a}`", Token::Text),
                ("/* end */", Token::Comment),
            ]
        );
        assert_eq!(
            colored(Syntax::Script, "constant = /* open"),
            [("/* open", Token::Comment)]
        );
    }

    #[test]
    fn css_selectors_and_properties_are_names() {
        assert_eq!(
            colored(
                Syntax::Css,
                "/* a */ p, .b > a:hover { color: red; font-family: \"X Y\" }\n@media (x) { a { top: 0 } }"
            ),
            [
                ("/* a */", Token::Comment),
                ("p, .b > a:hover", Token::Name),
                ("color", Token::Name),
                ("font-family", Token::Name),
                ("\"X Y\"", Token::Text),
                ("@media (x)", Token::Name),
                ("a", Token::Name),
                ("top", Token::Name),
            ]
        );
    }

    #[test]
    fn html_tags_attributes_and_embedded_code() {
        assert_eq!(
            colored(
                Syntax::Html,
                "<!doctype html><!-- c --><p class=\"a b\">x < y</p>\
                 <script>let s = \"</p>\";</script><style>p { top: 0 }</style>"
            ),
            [
                ("<!doctype", Token::Name),
                (">", Token::Name),
                ("<!-- c -->", Token::Comment),
                ("<p", Token::Name),
                ("\"a b\"", Token::Text),
                (">", Token::Name),
                ("</p", Token::Name),
                (">", Token::Name),
                ("<script", Token::Name),
                (">", Token::Name),
                ("let", Token::Name),
                ("\"</p>\"", Token::Text),
                ("</script", Token::Name),
                (">", Token::Name),
                ("<style", Token::Name),
                (">", Token::Name),
                ("p", Token::Name),
                ("top", Token::Name),
                ("</style", Token::Name),
                (">", Token::Name),
            ]
        );
        // Text that is not a tag, and a tag that never ends.
        assert_eq!(colored(Syntax::Html, "a <3 <b"), [("<b", Token::Name)]);
    }

    #[test]
    fn every_span_lies_on_character_boundaries() {
        let text = "{\"é\": \"ü\"} <p title='ñ'>ç</p> /* ø */ `ß`";
        for syntax in [Syntax::Json, Syntax::Html, Syntax::Css, Syntax::Script] {
            let mut last = 0;
            for (range, _) in spans(syntax, text) {
                assert!(range.start >= last && range.end <= text.len(), "{syntax:?}");
                assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
                last = range.end;
            }
        }
    }
}
