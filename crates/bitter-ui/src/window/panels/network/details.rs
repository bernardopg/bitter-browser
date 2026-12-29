//! *Details* of the Network panel (DEV-05.3): the selected request's
//! headers, its query and form parameters, its response body with syntax
//! colors or as a picture, and its timing.

use super::highlight::{self, Syntax, Token};
use super::*;
use crate::webview::agent_log::KEPT_BODY_BYTES;

/// The most text of a body that gets syntax colors; the rest stays
/// plain. ADR 0002 gives the panels 512 KiB of network text on screen.
pub(super) const COLORED_BYTES: usize = 512 * 1024;

/// A text with the names of the tags of its stretches, in characters.
#[derive(Default)]
struct Doc {
    text: String,
    chars: usize,
    marks: Vec<(usize, usize, &'static str)>,
}

impl Doc {
    fn push(&mut self, text: &str, tag: Option<&'static str>) {
        let count = text.chars().count();
        if let Some(tag) = tag {
            self.marks.push((self.chars, self.chars + count, tag));
        }
        self.text.push_str(text);
        self.chars += count;
    }

    fn heading(&mut self, title: &str) {
        if !self.text.is_empty() {
            self.push("\n", None);
        }
        self.push(title, Some("heading"));
        self.push("\n", None);
    }

    fn pair(&mut self, name: &str, value: &str) {
        self.push(name, Some("key"));
        self.push(": ", None);
        self.push(value, None);
        self.push("\n", None);
    }

    fn line(&mut self, text: &str) {
        self.push(text, None);
        self.push("\n", None);
    }

    /// `text` with the colors of `syntax` on its first `COLORED_BYTES`.
    fn code(&mut self, text: &str, syntax: Syntax) {
        let colored = if text.len() > COLORED_BYTES {
            let mut end = COLORED_BYTES;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            &text[..end]
        } else {
            text
        };
        let base = self.chars;
        // Byte ranges in order become character offsets in one pass.
        let (mut byte, mut char) = (0, 0);
        let mut to_chars = |at: usize| {
            char += text[byte..at].chars().count();
            byte = at;
            base + char
        };
        for (range, token) in highlight::spans(syntax, colored) {
            let start = to_chars(range.start);
            let end = to_chars(range.end);
            self.marks.push((
                start,
                end,
                match token {
                    Token::Name => "name",
                    Token::Text => "text",
                    Token::Comment => "comment",
                },
            ));
        }
        self.text.push_str(text);
        self.chars += text.chars().count();
    }
}

/// A text view of the details, with the tags a `Doc` names.
fn text_view(name: &str) -> (gtk4::ScrolledWindow, gtk4::TextView) {
    let (scroll, view) = output("Details");
    view.set_widget_name(name);
    let buffer = view.buffer();
    let table = buffer.tag_table();
    for tag in [
        gtk4::TextTag::builder()
            .name("heading")
            .weight(700)
            .family("sans")
            .pixels_below_lines(4)
            .build(),
        gtk4::TextTag::builder().name("key").weight(700).build(),
        gtk4::TextTag::builder().name("name").build(),
        gtk4::TextTag::builder().name("text").build(),
        gtk4::TextTag::builder()
            .name("comment")
            .style(gtk4::pango::Style::Italic)
            .build(),
    ] {
        table.add(&tag);
    }
    (scroll, view)
}

fn render(view: &gtk4::TextView, doc: &Doc) {
    let buffer = view.buffer();
    buffer.set_text(&doc.text);
    for (start, end, tag) in &doc.marks {
        let (start, end) = (
            buffer.iter_at_offset(*start as i32),
            buffer.iter_at_offset(*end as i32),
        );
        buffer.apply_tag_by_name(tag, &start, &end);
    }
}

/// What the details show, to draw them again only when it changes.
#[derive(Clone, PartialEq)]
struct Shown {
    row: Row,
    redirects: Vec<(u32, String)>,
    sent: Option<String>,
}

pub(super) struct Pane {
    pub(super) root: gtk4::Box,
    headers: gtk4::TextView,
    payload: gtk4::TextView,
    body: gtk4::Stack,
    body_note: gtk4::Label,
    body_text: gtk4::TextView,
    picture: gtk4::Picture,
    picture_caption: gtk4::Label,
    body_message: gtk4::Label,
    timing: gtk4::TextView,
    /// Labels never shown, styled `.accent` and `.success`: the colors
    /// of names and quoted text follow the style and the accent.
    probes: [gtk4::Label; 2],
    shown: RefCell<Option<Shown>>,
    /// Counts the requests shown, so a body or a timing that arrives late
    /// for an earlier one is dropped.
    generation: Cell<u64>,
}

/// The ways the body can be shown.
pub(super) enum Body {
    Text {
        text: String,
        syntax: Syntax,
        note: String,
    },
    Image {
        texture: gdk::Texture,
        caption: String,
    },
    Message(String),
}

/// How a body is shown: as a picture, as text with the colors of its
/// language, or as a message.
pub(super) fn body_view(bytes: &[u8], mime: &str, url: &str) -> Body {
    if bytes.is_empty() {
        return Body::Message(crate::i18n::tr("The response has no body.").into());
    }
    // WebKitGTK gives a single NUL for a body it discarded.
    if bytes == [0] {
        return Body::Message(crate::i18n::tr("The engine did not keep this body.").into());
    }
    if bytes.len() > KEPT_BODY_BYTES {
        return Body::Message(too_large(bytes.len() as u64));
    }
    let essence = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if (essence.starts_with("image/") || Kind::of_url(url) == Kind::Image)
        && let Ok(texture) = gdk::Texture::from_bytes(&glib::Bytes::from(bytes))
    {
        let caption = format!(
            "{}, {}{}",
            crate::i18n::tr("{width} × {height} pixels")
                .replace("{width}", &texture.width().to_string())
                .replace("{height}", &texture.height().to_string()),
            size(bytes.len() as u64),
            if essence.is_empty() {
                String::new()
            } else {
                format!(", {essence}")
            }
        );
        return Body::Image { texture, caption };
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Body::Message(
            crate::i18n::tr("A body of {size} that is not text{mime}.")
                .replace("{size}", &size(bytes.len() as u64))
                .replace(
                    "{mime}",
                    &if essence.is_empty() {
                        String::new()
                    } else {
                        format!(" ({essence})")
                    },
                ),
        );
    };
    let syntax = highlight::syntax(mime, url);
    let mut note = Vec::new();
    let text = match syntax {
        // Formatted, so a long answer is not one line.
        Syntax::Json => match serde_json::from_str::<Value>(text) {
            Ok(value) => {
                note.push(crate::i18n::tr("JSON shown formatted.").to_owned());
                serde_json::to_string_pretty(&value).unwrap_or_else(|_| text.to_owned())
            }
            Err(_) => text.to_owned(),
        },
        _ => text.to_owned(),
    };
    if syntax != Syntax::Plain && text.len() > COLORED_BYTES {
        note.push(
            crate::i18n::tr("Colors stop after the first {size}.")
                .replace("{size}", &size(COLORED_BYTES as u64)),
        );
    }
    Body::Text {
        text,
        syntax,
        note: note.join(" "),
    }
}

fn too_large(bytes: u64) -> String {
    crate::i18n::tr(
        "The body is {size}. The panel shows bodies of up to {limit}; read larger ones with \
         `bitter-cli agent body` while the page is shown.",
    )
    .replace("{size}", &size(bytes))
    .replace("{limit}", &size(KEPT_BODY_BYTES as u64))
}

impl Pane {
    pub(super) fn new() -> Rc<Self> {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        root.set_widget_name("network-details-pane");
        let pages = gtk4::Stack::builder().vexpand(true).build();
        pages.set_widget_name("network-details-pages");
        let switcher = gtk4::StackSwitcher::builder().stack(&pages).build();
        let bar = toolbar();
        bar.append(&switcher);
        root.append(&scrolling(&bar));

        let (scroll, headers) = text_view("network-headers");
        pages.add_titled(&scroll, Some("headers"), crate::i18n::tr("Headers"));
        let (scroll, payload) = text_view("network-payload");
        pages.add_titled(&scroll, Some("payload"), crate::i18n::tr("Payload"));

        let response = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let body_note = gtk4::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .margin_start(12)
            .margin_end(12)
            .margin_top(4)
            .build();
        body_note.add_css_class("caption");
        body_note.set_widget_name("network-body-note");
        response.append(&body_note);
        let body = gtk4::Stack::builder().vexpand(true).build();
        body.set_widget_name("network-body");
        let (scroll, body_text) = text_view("network-body-text");
        body.add_named(&scroll, Some("text"));
        let picture = gtk4::Picture::builder()
            .can_shrink(true)
            .content_fit(gtk4::ContentFit::ScaleDown)
            .vexpand(true)
            .build();
        picture.set_widget_name("network-body-picture");
        let picture_caption = cell_label(&["caption", "numeric"], false);
        picture_caption.set_widget_name("network-body-caption");
        picture_caption.set_margin_start(12);
        picture_caption.set_margin_bottom(6);
        let image = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        image.set_margin_top(12);
        image.append(&picture);
        image.append(&picture_caption);
        body.add_named(&image, Some("image"));
        let body_message = gtk4::Label::builder()
            .wrap(true)
            .justify(gtk4::Justification::Center)
            .valign(gtk4::Align::Center)
            .margin_start(24)
            .margin_end(24)
            .vexpand(true)
            .build();
        body_message.set_widget_name("network-body-message");
        body.add_named(&body_message, Some("message"));
        response.append(&body);
        pages.add_titled(&response, Some("response"), crate::i18n::tr("Response"));
        let (scroll, timing) = text_view("network-timing");
        pages.add_titled(&scroll, Some("timing"), crate::i18n::tr("Timing"));
        root.append(&pages);

        let probes = ["accent", "success"].map(|class| {
            let probe = gtk4::Label::new(None);
            probe.set_widget_name(&format!("network-probe-{class}"));
            probe.add_css_class(class);
            probe.set_visible(false);
            root.append(&probe);
            probe
        });
        Rc::new(Self {
            root,
            headers,
            payload,
            body,
            body_note,
            body_text,
            picture,
            picture_caption,
            body_message,
            timing,
            probes,
            shown: RefCell::default(),
            generation: Cell::new(0),
        })
    }

    /// The colors of names and quoted text: the accent and success
    /// colors of the style in use.
    pub(super) fn colors(&self) -> [gdk::RGBA; 2] {
        [self.probes[0].color(), self.probes[1].color()]
    }

    /// Gives the color tags the colors of the style in use.
    fn recolor(&self) {
        let [name, text] = self.colors();
        for view in [&self.headers, &self.payload, &self.body_text, &self.timing] {
            let table = view.buffer().tag_table();
            for (tag, color) in [("name", &name), ("text", &text)] {
                if let Some(tag) = table.lookup(tag)
                    && tag.foreground_rgba().as_ref() != Some(color)
                {
                    tag.set_foreground_rgba(Some(color));
                }
            }
        }
    }

    /// Shows `message` in every page: no request is selected.
    fn nothing(&self, message: &str) {
        let mut doc = Doc::default();
        doc.line(message);
        for view in [&self.headers, &self.payload, &self.timing] {
            render(view, &doc);
        }
        self.body_note.set_visible(false);
        self.body_message.set_text(message);
        self.body.set_visible_child_name("message");
    }

    /// Discard hidden bodies too. Invalidate pending body and timing callbacks
    /// so that they cannot restore a previous selection after a clear.
    pub(super) fn clear(&self) {
        self.shown.take();
        self.generation.set(self.generation.get() + 1);
        self.body_text.buffer().set_text("");
        self.body_note.set_text("");
        self.picture.set_paintable(None::<&gdk::Paintable>);
        self.picture.reset_property(gtk4::AccessibleProperty::Label);
        self.picture_caption.set_text("");
        self.nothing(crate::i18n::tr("Select a request to see its details."));
    }

    /// Shows the request selected in `network`, when it changed.
    pub(super) fn update(self: &Rc<Self>, network: &Network) {
        self.recolor();
        let Some(entry) = network.selected() else {
            if self.shown.borrow().is_some() || self.generation.get() == 0 {
                self.clear();
            }
            return;
        };
        let request = entry.borrow();
        let row = Row::of(&request);
        let sent = network.sent_body(&request);
        let shown = Shown {
            row: row.clone(),
            redirects: request.redirects.clone(),
            sent: sent.clone(),
        };
        if self.shown.borrow().as_ref() == Some(&shown) {
            return;
        }
        // A request still under way is drawn again when it ends; its body
        // is read once it has one.
        let body_known = self
            .shown
            .borrow()
            .as_ref()
            .is_some_and(|old| old.row.id == row.id && old.row.status == row.status);
        self.shown.replace(Some(shown));
        render(&self.headers, &headers_doc(&request, &row));
        render(&self.payload, &payload_doc(&request, sent.as_deref()));
        render(&self.timing, &timing_doc(&row, None));
        if body_known {
            return;
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        drop(request);
        self.load_body(&entry, &row, generation);
        self.load_timing(network, &row, generation);
    }

    fn show_body(&self, body: Body) {
        self.body_note.set_visible(false);
        match body {
            Body::Text { text, syntax, note } => {
                let mut doc = Doc::default();
                doc.code(&text, syntax);
                render(&self.body_text, &doc);
                self.body_note.set_text(&note);
                self.body_note.set_visible(!note.is_empty());
                self.body.set_visible_child_name("text");
            }
            Body::Image { texture, caption } => {
                self.picture.set_paintable(Some(&texture));
                self.picture
                    .update_property(&[gtk4::accessible::Property::Label(&caption)]);
                self.picture_caption.set_text(&caption);
                self.body.set_visible_child_name("image");
            }
            Body::Message(message) => {
                self.body_message.set_text(&message);
                self.body.set_visible_child_name("message");
            }
        }
    }

    /// Reads the body of `entry` and shows it, unless another request is
    /// shown by then.
    fn load_body(self: &Rc<Self>, entry: &Rc<RefCell<Request>>, row: &Row, generation: u64) {
        let has_body = entry.borrow().kept.is_some();
        let message = match row.status {
            Status::Pending if !has_body => {
                Some(crate::i18n::tr("The response has not arrived yet.").to_owned())
            }
            Status::Failed | Status::Blocked => Some(
                crate::i18n::tr("No response: {error}").replace(
                    "{error}",
                    row.error
                        .as_deref()
                        .unwrap_or(crate::i18n::tr("the request did not end.")),
                ),
            ),
            _ if has_body => None,
            _ if row.size as usize > KEPT_BODY_BYTES => Some(too_large(row.size)),
            // A media stream can be long and never end.
            _ if row.kind == Kind::Media => Some(
                crate::i18n::tr("The panel does not read the bodies of media streams.").to_owned(),
            ),
            _ => None,
        };
        if let Some(message) = message {
            self.show_body(Body::Message(message));
            return;
        }
        self.show_body(Body::Message(crate::i18n::tr("Reading the body…").into()));
        let pane = Rc::downgrade(self);
        let entry = entry.clone();
        let (mime, url) = (row.mime.clone(), row.url.clone());
        glib::spawn_future_local(async move {
            let read = crate::window::automation_net::request_body(&entry).await;
            let Some(pane) = pane.upgrade() else {
                return;
            };
            if pane.generation.get() != generation {
                return;
            }
            pane.show_body(match read {
                Ok(bytes) => body_view(&bytes, &mime, &url),
                Err(error) => Body::Message(error.message),
            });
        });
    }

    /// Asks the page for the phases of the request, as its own timing
    /// entries give them.
    fn load_timing(self: &Rc<Self>, network: &Network, row: &Row, generation: u64) {
        let Some(web) = network.web.upgrade() else {
            return;
        };
        let pane = Rc::downgrade(self);
        let row = row.clone();
        glib::spawn_future_local(async move {
            let timings =
                crate::window::automation::web_call(&web, "timings", json!({}), 5000).await;
            let Some(pane) = pane.upgrade() else {
                return;
            };
            if pane.generation.get() != generation {
                return;
            }
            // The newest entry of the address: a page loads it again
            // after the requests before.
            let phase = timings.ok().and_then(|timings| {
                timings["entries"]
                    .as_array()?
                    .iter()
                    .rev()
                    .find(|entry| entry["url"] == row.url.as_str())
                    .cloned()
            });
            render(&pane.timing, &timing_doc(&row, phase.as_ref()));
        });
    }
}

fn headers_doc(request: &Request, row: &Row) -> Doc {
    let mut doc = Doc::default();
    doc.heading(crate::i18n::tr("General"));
    doc.pair(crate::i18n::tr("Address"), &row.url);
    doc.pair(crate::i18n::tr("Method"), &row.method);
    doc.pair(crate::i18n::tr("Status"), &row.status.text());
    for (status, to) in &request.redirects {
        doc.pair(
            crate::i18n::tr("Redirected"),
            &crate::i18n::tr("{status} to {address}")
                .replace("{status}", &status.to_string())
                .replace("{address}", to),
        );
    }
    doc.pair(
        crate::i18n::tr("Type"),
        &if row.mime.is_empty() {
            row.kind.label().to_owned()
        } else {
            format!("{} ({})", row.kind.label(), row.mime)
        },
    );
    doc.pair(
        crate::i18n::tr("Initiator"),
        if row.referrer.is_empty() {
            &row.initiator
        } else {
            &row.referrer
        },
    );
    doc.pair(crate::i18n::tr("Size"), &transferred(row));
    doc.pair(crate::i18n::tr("Time"), &row.time());
    if let Some(error) = &row.error {
        doc.pair(crate::i18n::tr("Error"), crate::i18n::tr(error));
    }
    for (title, list) in [
        (crate::i18n::tr("Request headers"), &request.request_headers),
        (
            crate::i18n::tr("Response headers"),
            &request.response_headers,
        ),
    ] {
        doc.heading(title);
        if list.is_empty() {
            doc.line(crate::i18n::tr("None."));
        }
        for (name, value) in headers(list) {
            doc.pair(name, value);
        }
    }
    doc
}

fn payload_doc(request: &Request, sent: Option<&str>) -> Doc {
    let mut doc = Doc::default();
    let query: Vec<(String, String)> = url::Url::parse(&request.url)
        .map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default();
    if !query.is_empty() {
        doc.heading(crate::i18n::tr("Query string"));
        for (name, value) in &query {
            doc.pair(name, value);
        }
    }
    if let Some(body) = sent {
        let kind = header(&request.request_headers, "Content-Type")
            .unwrap_or("")
            .to_ascii_lowercase();
        let form = kind.starts_with("application/x-www-form-urlencoded")
            || (kind.is_empty()
                && !body.is_empty()
                && body.split('&').all(|pair| pair.contains('='))
                && !body.contains(char::is_whitespace));
        if form {
            doc.heading(crate::i18n::tr("Form data"));
            for (name, value) in url::form_urlencoded::parse(body.as_bytes()) {
                doc.pair(&name, &value);
            }
        } else {
            doc.heading(crate::i18n::tr("Request body"));
            let syntax = highlight::syntax(&kind, "");
            match serde_json::from_str::<Value>(body) {
                Ok(value) if syntax == Syntax::Json || kind.is_empty() => {
                    let pretty = serde_json::to_string_pretty(&value).unwrap_or_default();
                    doc.code(&pretty, Syntax::Json);
                }
                _ => doc.code(body, syntax),
            }
            doc.push("\n", None);
        }
    }
    if doc.text.is_empty() {
        doc.line(crate::i18n::tr(
            "This request has no query string, and the page reported no body for it.",
        ));
    }
    doc
}

fn timing_doc(row: &Row, phase: Option<&Value>) -> Doc {
    let mut doc = Doc::default();
    doc.heading(crate::i18n::tr("Request"));
    doc.pair(
        crate::i18n::tr("Started"),
        &crate::i18n::tr("{time} after the tab began recording")
            .replace("{time}", &duration(row.started_ms)),
    );
    doc.pair(crate::i18n::tr("Total"), &row.time());
    doc.heading(crate::i18n::tr("Phases"));
    let Some(phase) = phase.filter(|phase| phase.get("wait_ms").is_some()) else {
        doc.line(crate::i18n::tr(
            "The page reports no phases for this request: it belongs to a frame or an earlier \
             page, or its site does not allow its timing to be read.",
        ));
        return doc;
    };
    let ms = |name: &str| phase[name].as_u64().map_or("—".to_owned(), duration);
    doc.pair(crate::i18n::tr("DNS lookup"), &ms("dns_ms"));
    doc.pair(crate::i18n::tr("Connection"), &ms("connect_ms"));
    doc.pair(crate::i18n::tr("Secure connection"), &ms("tls_ms"));
    doc.pair(crate::i18n::tr("Waiting for the server"), &ms("wait_ms"));
    doc.pair(crate::i18n::tr("Download"), &ms("receive_ms"));
    if let Some(protocol) = phase["protocol"].as_str() {
        doc.pair(crate::i18n::tr("Protocol"), protocol);
    }
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doc_marks_characters_not_bytes() {
        let mut doc = Doc::default();
        doc.heading("Ação");
        doc.pair("ç", "é");
        doc.code(r#"{"ü": "ß"}"#, Syntax::Json);
        assert_eq!(doc.text, "Ação\nç: é\n{\"ü\": \"ß\"}");
        assert_eq!(
            doc.marks,
            [
                (0, 4, "heading"),
                (5, 6, "key"),
                (11, 14, "name"),
                (16, 19, "text")
            ]
        );
    }

    #[test]
    fn bodies_are_shown_as_text_pictures_or_messages() {
        let message = |body: Body| match body {
            Body::Message(message) => message,
            _ => panic!("not a message"),
        };
        assert_eq!(message(body_view(b"", "", "")), "The response has no body.");
        assert!(message(body_view(&[0], "", "")).contains("did not keep"));
        assert!(
            message(body_view(&[0xff, 0xfe, 0], "application/octet-stream", ""))
                .contains("not text (application/octet-stream)")
        );
        let large = vec![b'a'; KEPT_BODY_BYTES + 1];
        assert!(message(body_view(&large, "text/plain", "")).contains("bitter-cli agent body"));
        match body_view(br#"{"a":[1,2]}"#, "application/json", "") {
            Body::Text { text, syntax, note } => {
                assert_eq!(syntax, Syntax::Json);
                assert!(text.starts_with("{\n  \"a\": [\n"), "{text}");
                assert_eq!(note, "JSON shown formatted.");
            }
            _ => panic!("not text"),
        }
        match body_view(b"{ broken", "application/json", "") {
            Body::Text { text, note, .. } => {
                assert_eq!((text.as_str(), note.as_str()), ("{ broken", ""))
            }
            _ => panic!("not text"),
        }
        let long = format!("/* {} */", "x".repeat(COLORED_BYTES));
        match body_view(long.as_bytes(), "text/javascript", "") {
            Body::Text { syntax, note, .. } => {
                assert_eq!(syntax, Syntax::Script);
                assert!(note.starts_with("Colors stop after the first"), "{note}");
            }
            _ => panic!("not text"),
        }
        // A picture the image loaders cannot read is shown as text.
        match body_view(b"not a picture", "image/png", "") {
            Body::Text { syntax, .. } => assert_eq!(syntax, Syntax::Plain),
            _ => panic!("not text"),
        }
    }

    #[test]
    fn payload_shows_query_and_form_or_body() {
        let mut request = Request {
            url: "https://a.test/s?q=a+b&n=%C3%A9".into(),
            ..Request::default()
        };
        let doc = payload_doc(&request, Some("user=me&note=x%26y"));
        assert_eq!(
            doc.text,
            "Query string\nq: a b\nn: é\n\nForm data\nuser: me\nnote: x&y\n"
        );
        request.url = "https://a.test/api".into();
        request
            .request_headers
            .push(("Content-Type".into(), "application/json".into()));
        let doc = payload_doc(&request, Some(r#"{"a":1}"#));
        assert_eq!(doc.text, "Request body\n{\n  \"a\": 1\n}\n");
        assert!(doc.marks.contains(&(17, 20, "name")));
        let doc = payload_doc(&request, None);
        assert!(doc.text.starts_with("This request has no query string"));
    }

    #[test]
    fn timing_reads_the_phases_the_page_gives() {
        let row = Row {
            started_ms: 1500,
            duration_ms: Some(42),
            ..Row::default()
        };
        let doc = timing_doc(&row, None);
        assert!(
            doc.text
                .contains("Started: 1.50 s after the tab began recording")
        );
        assert!(doc.text.contains("Total: 42 ms"));
        assert!(doc.text.contains("reports no phases"));
        let phase = json!({ "dns_ms": 0, "connect_ms": 1, "tls_ms": 0, "wait_ms": 30,
            "receive_ms": 5, "protocol": "http/1.1" });
        let doc = timing_doc(&row, Some(&phase));
        assert!(
            doc.text
                .contains("Waiting for the server: 30 ms\nDownload: 5 ms\nProtocol: http/1.1"),
            "{}",
            doc.text
        );
    }
}
