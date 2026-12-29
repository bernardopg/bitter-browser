//! The Network panel of Bitter DevTools (DEV-05): a tab's requests in a
//! virtualized list, filters by type, status and text, a summary line,
//! the details of a request, export as HAR and `curl`, and the network
//! conditions automation has: throttling, offline mode and blocked
//! addresses.
//!
//! The panel reads the tab's recorder (ADR 0002) and never changes it.
//! *Clear*, and a navigation while *Preserve log* is off, hide what was
//! recorded so far from this panel only, so an automation client that
//! reads the same recorder still sees it. The network conditions are the
//! window's, shared with automation: the throttling proxy serves the
//! window's network sessions, and the blocking filter every tab.
use super::*;
use crate::webview::agent_log::Request;
use gtk4::glib::BoxedAnyObject;
use gtk4::{gdk, graphene};
use std::f64::consts::PI;

mod details;
mod export;
mod highlight;

/// The throttling profiles: name, delay of each connection in
/// milliseconds and speed limit in kbit/s.
const PROFILES: [(&str, u64, u64); 4] = [
    ("Fast 4G", 40, 9_000),
    ("Slow 4G", 150, 1_600),
    ("3G", 300, 750),
    ("Slow 3G", 400, 400),
];

/// What a request fetched, as the type filter groups it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    Document,
    Script,
    Style,
    Image,
    Font,
    Fetch,
    Media,
    #[default]
    Other,
}

impl Kind {
    /// The kinds in the order of the type filter.
    const ALL: [Self; 8] = [
        Self::Document,
        Self::Script,
        Self::Style,
        Self::Image,
        Self::Font,
        Self::Fetch,
        Self::Media,
        Self::Other,
    ];

    /// The word in the Type column.
    fn label(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Script => "script",
            Self::Style => "style",
            Self::Image => "image",
            Self::Font => "font",
            Self::Fetch => "fetch",
            Self::Media => "media",
            Self::Other => "other",
        }
    }

    /// The name in the type filter.
    fn title(self) -> &'static str {
        match self {
            Self::Document => "Document",
            Self::Script => "Script",
            Self::Style => "Style",
            Self::Image => "Image",
            Self::Font => "Font",
            Self::Fetch => "Fetch and XHR",
            Self::Media => "Media",
            Self::Other => "Other",
        }
    }

    /// What a request is: the destination the engine gave it
    /// (`Sec-Fetch-Dest`), else its MIME type, else its address.
    fn of(request: &Request) -> Self {
        match header(&request.request_headers, "Sec-Fetch-Dest").unwrap_or("") {
            "document" | "iframe" | "frame" => return Self::Document,
            "script" | "worker" | "sharedworker" | "serviceworker" | "audioworklet"
            | "paintworklet" => return Self::Script,
            "style" => return Self::Style,
            "image" => return Self::Image,
            "font" => return Self::Font,
            // fetch, XMLHttpRequest, beacons and event streams.
            "empty" => return Self::Fetch,
            "audio" | "video" | "track" => return Self::Media,
            "" => {}
            _ => return Self::Other,
        }
        let mime = request.mime.to_ascii_lowercase();
        let essence = mime.split(';').next().unwrap_or("").trim();
        match essence {
            "text/html" | "application/xhtml+xml" => return Self::Document,
            "text/css" => return Self::Style,
            "application/vnd.ms-fontobject" => return Self::Font,
            _ if essence.contains("javascript") || essence.contains("ecmascript") => {
                return Self::Script;
            }
            _ if essence.starts_with("image/") => return Self::Image,
            _ if essence.starts_with("font/")
                || essence.starts_with("application/font-")
                || essence.starts_with("application/x-font") =>
            {
                return Self::Font;
            }
            _ if essence.starts_with("audio/") || essence.starts_with("video/") => {
                return Self::Media;
            }
            _ => {}
        }
        Self::of_url(&request.url)
    }

    /// What an address names, by its file name's extension.
    fn of_url(address: &str) -> Self {
        let path = url::Url::parse(address)
            .map(|url| url.path().to_ascii_lowercase())
            .unwrap_or_default();
        let name = path.rsplit('/').next().unwrap_or("");
        match name.rsplit_once('.').map_or("", |(_, extension)| extension) {
            "html" | "htm" => Self::Document,
            "js" | "mjs" => Self::Script,
            "css" => Self::Style,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "ico" | "bmp" => Self::Image,
            "woff" | "woff2" | "ttf" | "otf" | "eot" => Self::Font,
            "mp3" | "mp4" | "m4a" | "webm" | "ogg" | "oga" | "ogv" | "opus" | "wav" | "flac"
            | "m3u8" | "mpd" => Self::Media,
            _ => Self::Other,
        }
    }
}

/// The value of the header `name` in `list`.
fn header<'a>(list: &'a [(String, String)], name: &str) -> Option<&'a str> {
    list.iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Where a request ended, as the Status column and the waterfall show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Pending,
    /// An answer with this HTTP status; 0 for an address that is not an
    /// HTTP one.
    Done(u32),
    /// No answer.
    Failed,
    /// The browser blocked it: a content filter, a blocked address or
    /// offline mode.
    Blocked,
}

/// The groups of the status filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Success,
    Redirect,
    ClientError,
    ServerError,
    Failed,
    Blocked,
    Pending,
}

/// The status filter's groups and their names.
const CLASSES: [(Class, &str); 7] = [
    (Class::Success, "1xx and 2xx"),
    (Class::Redirect, "3xx"),
    (Class::ClientError, "4xx"),
    (Class::ServerError, "5xx"),
    (Class::Failed, "Failed"),
    (Class::Blocked, "Blocked"),
    (Class::Pending, "Pending"),
];

impl Status {
    fn of(request: &Request) -> Self {
        if request.blocked {
            Self::Blocked
        } else if request.error.is_some() && request.status == 0 {
            Self::Failed
        } else if request.duration_ms.is_none() && request.error.is_none() {
            Self::Pending
        } else {
            Self::Done(request.status)
        }
    }

    fn text(self) -> String {
        match self {
            Self::Pending => crate::i18n::tr("Pending").into(),
            Self::Done(0) => "—".into(),
            Self::Done(code) => code.to_string(),
            Self::Failed => crate::i18n::tr("Failed").into(),
            Self::Blocked => crate::i18n::tr("Blocked").into(),
        }
    }

    fn class(self) -> Class {
        match self {
            Self::Pending => Class::Pending,
            Self::Done(0..=299) => Class::Success,
            Self::Done(300..=399) => Class::Redirect,
            Self::Done(400..=499) => Class::ClientError,
            Self::Done(_) => Class::ServerError,
            Self::Failed => Class::Failed,
            Self::Blocked => Class::Blocked,
        }
    }

    /// The icon of the Status column and its style class.
    fn icon(self) -> Option<(&'static str, &'static str)> {
        match self.class() {
            Class::Pending => Some(("content-loading-symbolic", "dim-label")),
            Class::ClientError => Some(("dialog-warning-symbolic", "warning")),
            Class::ServerError => Some(("dialog-error-symbolic", "error")),
            Class::Failed => Some(("network-error-symbolic", "error")),
            Class::Blocked => Some(("action-unavailable-symbolic", "dim-label")),
            Class::Success | Class::Redirect => None,
        }
    }

    /// The style class of the status text and of the waterfall bar; none
    /// for plain text and an accent bar.
    fn color(self) -> Option<&'static str> {
        match self.class() {
            Class::ClientError => Some("warning"),
            Class::ServerError | Class::Failed => Some("error"),
            _ => None,
        }
    }
}

/// What the list shows of one request.
#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    id: u64,
    method: String,
    url: String,
    status: Status,
    kind: Kind,
    /// What started it: `navigation`, or the name of the referring page.
    initiator: String,
    /// The referring page's whole address, when the engine gave one.
    referrer: String,
    mime: String,
    /// The bytes of the body the server sent: the length it announced,
    /// else the body kept.
    transferred: u64,
    /// The size of the body once decoded, when it was kept; else the
    /// announced length.
    size: u64,
    started_ms: u64,
    duration_ms: Option<u64>,
    error: Option<String>,
    /// The status of the first redirect and the address the request
    /// ended at, when it was redirected.
    redirect: Option<(u32, String)>,
}

/// The name of an address: its last path segment, or its host.
fn short(address: &str) -> String {
    let Ok(url) = url::Url::parse(address) else {
        return address.to_owned();
    };
    if let Some(name) = url
        .path_segments()
        .and_then(|mut segments| segments.rfind(|segment| !segment.is_empty()))
    {
        return name.to_owned();
    }
    match (url.host_str(), url.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.to_owned(),
        _ => address.to_owned(),
    }
}

impl Row {
    fn of(request: &Request) -> Self {
        // WebKitGTK gives a single NUL for a body it discarded.
        let kept = request
            .kept
            .as_deref()
            .filter(|bytes| *bytes != [0])
            .map(|bytes| bytes.len() as u64);
        let kind = Kind::of(request);
        let referrer = header(&request.request_headers, "Referer")
            .unwrap_or("")
            .to_owned();
        let navigation = header(&request.request_headers, "Sec-Fetch-Mode") == Some("navigate")
            && header(&request.request_headers, "Sec-Fetch-Dest") == Some("document");
        let initiator = if navigation {
            "navigation".to_owned()
        } else if referrer.is_empty() {
            "other".to_owned()
        } else {
            short(&referrer)
        };
        Self {
            id: request.id,
            method: request.method.clone(),
            url: request.url.clone(),
            status: Status::of(request),
            kind,
            initiator,
            referrer,
            mime: request.mime.clone(),
            transferred: if request.size > 0 {
                request.size
            } else {
                kept.unwrap_or(0)
            },
            size: kept.unwrap_or(request.size),
            started_ms: request.started_ms,
            duration_ms: request.duration_ms,
            error: request.error.clone(),
            redirect: request
                .redirects
                .first()
                .zip(request.redirects.last())
                .map(|((status, _), (_, to))| (*status, to.clone())),
        }
    }

    /// When it ended, in milliseconds from the start of the recorder.
    fn end(&self) -> Option<u64> {
        self.duration_ms.map(|duration| self.started_ms + duration)
    }

    fn time(&self) -> String {
        match (self.duration_ms, self.status) {
            (Some(ms), _) => duration(ms),
            (None, Status::Pending) => crate::i18n::tr("Pending").into(),
            (None, _) => "—".into(),
        }
    }

    fn matches(&self, filter: &Filter) -> bool {
        filter.kind.is_none_or(|kind| kind == self.kind)
            && filter
                .class
                .is_none_or(|class| class == self.status.class())
            && (filter.text.is_empty()
                || [
                    self.url.as_str(),
                    self.method.as_str(),
                    &self.status.text(),
                    self.kind.label(),
                    self.mime.as_str(),
                ]
                .iter()
                .any(|text| text.to_lowercase().contains(&filter.text)))
    }

    /// The row's name for a screen reader: it says the status in words.
    fn accessible(&self) -> String {
        let status = match self.status {
            Status::Done(0) => crate::i18n::tr("done").to_owned(),
            Status::Done(code) => {
                crate::i18n::tr("status {code}").replace("{code}", &code.to_string())
            }
            other => other.text().to_lowercase(),
        };
        format!(
            "{} {}, {status}, {}, {}, {}",
            self.method,
            self.url,
            self.kind.label(),
            size(self.size),
            self.time()
        )
    }

    /// The row as one line of text, for *Copy*.
    fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            self.method,
            self.status.text(),
            self.kind.label(),
            size(self.size),
            self.time(),
            self.url
        )
    }
}

fn duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        format!("{:.2} s", ms as f64 / 1000.0)
    }
}

/// What came over the network, and how large it is without compression.
fn transferred(row: &Row) -> String {
    crate::i18n::tr("{sent} transferred, {size} resource")
        .replace("{sent}", &size(row.transferred))
        .replace("{size}", &size(row.size))
}

fn size(bytes: u64) -> String {
    glib::format_size(bytes).to_string()
}

/// A number with a comma between thousands, as the brand book writes them.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// What the filters let through.
#[derive(Default)]
struct Filter {
    /// Lowercase.
    text: String,
    kind: Option<Kind>,
    class: Option<Class>,
}

/// The summary line: requests, transferred and decoded sizes, and the
/// time from the start of the first request to the end of the last.
/// `total` is the number of requests before the filters.
fn summary(shown: &[Row], total: usize) -> String {
    let noun = crate::i18n::tr(if total == 1 { "request" } else { "requests" });
    let requests = if shown.len() == total {
        format!("{} {noun}", grouped(total))
    } else {
        format!(
            "{} {} {} {noun}",
            grouped(shown.len()),
            crate::i18n::tr("of"),
            grouped(total)
        )
    };
    let mut parts = vec![
        requests,
        format!(
            "{} {}",
            size(shown.iter().map(|row| row.transferred).sum()),
            crate::i18n::tr("transferred")
        ),
        format!(
            "{} {}",
            size(shown.iter().map(|row| row.size).sum()),
            crate::i18n::tr("resources")
        ),
    ];
    if let (Some(start), Some(end)) = (
        shown.iter().map(|row| row.started_ms).min(),
        shown.iter().filter_map(Row::end).max(),
    ) {
        parts.push(
            crate::i18n::tr("loaded in {time}")
                .replace("{time}", &duration(end.saturating_sub(start))),
        );
    }
    parts.join(" · ")
}

/// Fills a cell's widget from its row.
type Fill = Rc<dyn Fn(&Row)>;

/// A request's waterfall bar.
#[derive(Clone, Copy, PartialEq)]
struct Bar {
    start: u64,
    end: Option<u64>,
    status: Status,
}

pub(super) struct Network {
    log: Rc<AgentLog>,
    store: gio::ListStore,
    selection: gtk4::SingleSelection,
    /// Requests up to this number are hidden: *Clear*, or a navigation
    /// while *Preserve log* is off.
    mark: Cell<u64>,
    filter: gtk4::SearchEntry,
    kinds: gtk4::DropDown,
    statuses: gtk4::DropDown,
    details: gtk4::CheckButton,
    content: gtk4::Stack,
    unmatched: adw::StatusPage,
    dropped: gtk4::Box,
    dropped_text: gtk4::Label,
    summary: gtk4::Label,
    pane: Rc<details::Pane>,
    list: gtk4::ColumnView,
    /// The window, for the network conditions it shares with automation.
    browser: Weak<Browser>,
    web: glib::WeakRef<webkit6::WebView>,
    offline: gtk4::CheckButton,
    throttling: gtk4::DropDown,
    unblock: gtk4::Button,
    /// True while the controls are set from the window's state, so their
    /// handlers do not set it back.
    syncing: Cell<bool>,
    /// The cells and rows the list made, to fill again when their request
    /// changes.
    cells: RefCell<Vec<(glib::WeakRef<glib::Object>, Fill)>>,
    bars: RefCell<Vec<glib::WeakRef<gtk4::DrawingArea>>>,
    /// The waterfall's time span: the first start and the last end of the
    /// rows shown, in milliseconds from the start of the recorder.
    scale: Rc<Cell<(u64, u64)>>,
}

/// The row of a list item, or of a list row.
fn row_of(object: &glib::Object) -> Option<BoxedAnyObject> {
    object
        .property::<Option<glib::Object>>("item")
        .and_downcast::<BoxedAnyObject>()
}

/// Keeps `fill` for `object` (a cell or a row of the list): it runs when
/// the object shows another request, and when its request changes.
fn watch(network: &Weak<Network>, object: &glib::Object, fill: Fill) {
    let filling = fill.clone();
    object.connect_notify_local(Some("item"), move |object, _| {
        if let Some(row) = row_of(object) {
            filling(&row.borrow::<Row>());
        }
    });
    if let Some(network) = network.upgrade() {
        let mut cells = network.cells.borrow_mut();
        cells.retain(|(cell, _)| cell.upgrade().is_some());
        cells.push((object.downgrade(), fill));
    }
}

/// A label of a cell.
fn cell_label(classes: &[&str], end: bool) -> gtk4::Label {
    let label = gtk4::Label::builder()
        .xalign(if end { 1.0 } else { 0.0 })
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .build();
    for class in classes {
        label.add_css_class(class);
    }
    label
}

/// A column whose cells `make` builds.
fn column(
    network: &Rc<Network>,
    title: &str,
    make: impl Fn() -> (gtk4::Widget, Fill) + 'static,
) -> gtk4::ColumnViewColumn {
    let factory = gtk4::SignalListItemFactory::new();
    let weak = Rc::downgrade(network);
    factory.connect_setup(move |_, object| {
        let Some(item) = object.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let (widget, fill) = make();
        item.set_child(Some(&widget));
        // A right click selects the row and opens its menu.
        let click = gtk4::GestureClick::builder().button(3).build();
        let (network, held) = (weak.clone(), item.downgrade());
        click.connect_pressed(move |gesture, _, x, y| {
            let (Some(network), Some(item)) = (network.upgrade(), held.upgrade()) else {
                return;
            };
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            network.selection.set_selected(item.position());
            let at = gesture
                .widget()
                .and_then(|cell| {
                    cell.compute_point(&network.list, &graphene::Point::new(x as f32, y as f32))
                })
                .map(|point| (f64::from(point.x()), f64::from(point.y())));
            network.popup_menu(at);
        });
        widget.add_controller(click);
        watch(&weak, object, fill);
    });
    let column = gtk4::ColumnViewColumn::new(Some(crate::i18n::tr(title)), Some(factory));
    match title {
        "Status" => column.set_fixed_width(86),
        "Time" | "Method" => column.set_fixed_width(66),
        _ => {}
    }
    column.set_resizable(true);
    column
}

/// A column of one label per cell.
fn text_column(
    network: &Rc<Network>,
    title: &str,
    classes: &'static [&'static str],
    end: bool,
    text: impl Fn(&Row) -> (String, String) + 'static,
) -> gtk4::ColumnViewColumn {
    let text = Rc::new(text);
    column(network, title, move || {
        let label = cell_label(classes, end);
        let shown = label.clone();
        let text = text.clone();
        (
            label.upcast(),
            Rc::new(move |row: &Row| {
                let (value, tooltip) = text(row);
                shown.set_text(&value);
                shown.set_tooltip_text(
                    Some(&tooltip)
                        .filter(|tip| !tip.is_empty())
                        .map(|tip| tip.as_str()),
                );
            }),
        )
    })
}

/// Whether `widget` is drawn in a smaller density.
fn dense(widget: &gtk4::Widget) -> bool {
    std::iter::successors(widget.parent(), gtk4::Widget::parent).any(|ancestor| {
        ancestor.has_css_class("density-compact") || ancestor.has_css_class("density-ultra-compact")
    })
}

/// Draws a waterfall bar: filled with round ends, or for a pending
/// request a 1 px outline open towards the present.
fn draw_bar(
    area: &gtk4::DrawingArea,
    cr: &gtk4::cairo::Context,
    width: i32,
    height: i32,
    bar: Bar,
    scale: (u64, u64),
) {
    if bar.status == Status::Blocked {
        return;
    }
    let (first, last) = scale;
    let span = last.saturating_sub(first).max(1) as f64;
    let width = f64::from(width);
    let thickness = if dense(area.upcast_ref()) { 4.0 } else { 6.0 };
    let radius = thickness / 2.0;
    let at = |ms: u64| (ms.saturating_sub(first) as f64 / span * (width - thickness)) + radius;
    let left = at(bar.start);
    let right = at(bar.end.unwrap_or(last)).max(left);
    let top = (f64::from(height) - thickness) / 2.0;
    let color = area.color();
    cr.set_source_rgba(
        color.red().into(),
        color.green().into(),
        color.blue().into(),
        0.12,
    );
    cr.rectangle(0., top, width, thickness);
    let _ = cr.fill();
    cr.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        f64::from(color.alpha()),
    );
    if bar.status == Status::Pending {
        cr.set_line_width(1.0);
        cr.move_to(right + radius, top + 0.5);
        cr.line_to(left, top + 0.5);
        cr.arc_negative(left, top + radius, radius - 0.5, -PI / 2.0, PI / 2.0);
        cr.line_to(right + radius, top + thickness - 0.5);
        let _ = cr.stroke();
    } else {
        cr.new_sub_path();
        cr.arc(left, top + radius, radius, PI / 2.0, 3.0 * PI / 2.0);
        cr.arc(right, top + radius, radius, -PI / 2.0, PI / 2.0);
        cr.close_path();
        let _ = cr.fill();
    }
}

impl Network {
    fn current_filter(&self) -> Filter {
        let kind = self.kinds.selected() as usize;
        let class = self.statuses.selected() as usize;
        Filter {
            text: self.filter.text().to_lowercase(),
            kind: kind
                .checked_sub(1)
                .and_then(|at| Kind::ALL.get(at).copied()),
            class: class
                .checked_sub(1)
                .and_then(|at| CLASSES.get(at).map(|(class, _)| *class)),
        }
    }

    /// The requests after the mark, oldest first, and how many of the
    /// ones the panel would show the recorder dropped.
    fn requests(&self) -> (Vec<Rc<RefCell<Request>>>, u64) {
        let (mut requests, dropped) = self.log.network.list(false);
        let mark = self.mark.get();
        requests.retain(|request| request.borrow().id > mark);
        let lost = requests
            .first()
            .map_or(0, |first| (first.borrow().id - mark - 1).min(dropped));
        (requests, lost)
    }

    /// The rows the panel shows now and the number before the filters.
    fn rows(&self) -> (Vec<Row>, usize, u64) {
        let (requests, lost) = self.requests();
        let filter = self.current_filter();
        let total = requests.len();
        let rows = requests
            .iter()
            .map(|request| Row::of(&request.borrow()))
            .filter(|row| row.matches(&filter))
            .collect();
        (rows, total, lost)
    }

    pub(super) fn recorder_cleared(&self) {
        self.pane.clear();
        self.refresh();
    }

    /// Brings the list up to date with the recorder.
    fn refresh(&self) {
        let (rows, total, lost) = self.rows();
        self.summary.set_text(&summary(&rows, total));
        self.dropped.set_visible(lost > 0);
        if lost > 0 {
            let lost = usize::try_from(lost).unwrap_or(usize::MAX);
            self.dropped_text.set_text(
                &crate::i18n::tr(if lost == 1 {
                    "{count} older request dropped. The panel keeps the newest {limit}."
                } else {
                    "{count} older requests dropped. The panel keeps the newest {limit}."
                })
                .replace("{count}", &grouped(lost))
                .replace("{limit}", &crate::webview::agent_log::CAPACITY.to_string()),
            );
        }
        let now = self.log.created.elapsed().as_millis() as u64;
        let scale = (
            rows.iter().map(|row| row.started_ms).min().unwrap_or(0),
            rows.iter()
                .map(|row| {
                    row.end().unwrap_or(if row.status == Status::Pending {
                        now
                    } else {
                        row.started_ms
                    })
                })
                .max()
                .unwrap_or(0),
        );
        let pending = rows.iter().any(|row| row.status == Status::Pending);
        let rescaled = self.scale.replace(scale) != scale;
        let state = if total == 0 {
            "empty"
        } else if rows.is_empty() {
            let text = self.filter.text();
            self.unmatched
                .set_description(Some(&glib::markup_escape_text(&if text.is_empty() {
                    "No request matches these filters.".to_owned()
                } else {
                    crate::i18n::tr("Nothing matches “{text}”.").replace("{text}", &text)
                })));
            "unmatched"
        } else {
            "list"
        };
        if self.sync(rows) {
            self.fill_all();
        } else if rescaled || pending {
            self.redraw_bars();
        }
        self.content.set_visible_child_name(state);
        self.show_details();
        self.sync_controls();
    }

    /// Sets the controls of the network conditions from the window's
    /// state, which automation and the panels of other tabs change too.
    fn sync_controls(&self) {
        let Some(browser) = self.browser.upgrade() else {
            return;
        };
        self.syncing.set(true);
        self.offline.set_active(browser.is_offline());
        let current = browser.throttling();
        let list = self
            .throttling
            .model()
            .and_downcast::<gtk4::StringList>()
            .expect("a list of names");
        let custom = PROFILES.len() as u32 + 1;
        let at = if current == (0, 0) {
            Some(0)
        } else {
            PROFILES
                .iter()
                .position(|(_, latency, kbps)| (*latency, *kbps) == current)
                .map(|at| at as u32 + 1)
        };
        let name = crate::i18n::tr("Custom: {delay} ms, {speed} kbit/s")
            .replace("{delay}", &current.0.to_string())
            .replace("{speed}", &current.1.to_string());
        match at {
            Some(at) => {
                if list.n_items() > custom {
                    list.remove(custom);
                }
                self.throttling.set_selected(at);
            }
            None => {
                if list.string(custom).as_deref() != Some(name.as_str()) {
                    list.splice(custom, list.n_items() - custom, &[name.as_str()]);
                }
                self.throttling.set_selected(custom);
            }
        }
        let blocked = browser.blocked_patterns().len();
        self.unblock.set_visible(blocked > 0);
        self.unblock
            .set_label(&crate::i18n::tr("{count} blocked").replace("{count}", &grouped(blocked)));
        self.syncing.set(false);
    }

    /// Blocks the address of the selected request in every tab of the
    /// window, or lets it through again.
    fn block_selected(&self, block: bool) {
        let (Some(browser), Some(entry)) = (self.browser.upgrade(), self.selected()) else {
            return;
        };
        let url = entry.borrow().url.clone();
        let mut patterns = browser.blocked_patterns();
        patterns.retain(|pattern| *pattern != url);
        if block {
            patterns.push(url.clone());
        }
        let message = if block {
            crate::i18n::tr("Requests to {url} are blocked").replace("{url}", &short(&url))
        } else {
            crate::i18n::tr("Requests to {url} are no longer blocked")
                .replace("{url}", &short(&url))
        };
        self.change_conditions(&browser, message, async move |browser| {
            browser.set_blocked(patterns).await
        });
    }

    /// Changes the window's network conditions, says so, and sets the
    /// controls from the outcome.
    fn change_conditions<F>(&self, browser: &Rc<Browser>, done: String, change: F)
    where
        F: AsyncFnOnce(Rc<Browser>) -> Result<(), bitter_agent::protocol::RpcError> + 'static,
    {
        let browser = browser.clone();
        let unblock = self.unblock.downgrade();
        glib::spawn_future_local(async move {
            let outcome = change(browser.clone()).await;
            browser.toast(&match outcome {
                Ok(()) => done,
                Err(error) => error.message,
            });
            // The next refresh sets the controls; the button now.
            if let Some(unblock) = unblock.upgrade() {
                let blocked = browser.blocked_patterns().len();
                unblock.set_visible(blocked > 0);
                unblock.set_label(
                    &crate::i18n::tr("{count} blocked").replace("{count}", &grouped(blocked)),
                );
            }
        });
    }

    /// The menu of the selected request.
    fn row_menu(&self) -> gio::Menu {
        let menu = gio::Menu::new();
        let copy = gio::Menu::new();
        copy.append(
            Some(crate::i18n::tr(
                "Copy as cURL Without Cookies or Authorization",
            )),
            Some("network.copy-curl"),
        );
        copy.append(
            Some(crate::i18n::tr(
                "Copy as cURL With Cookies and Authorization",
            )),
            Some("network.copy-curl-secrets"),
        );
        copy.append(
            Some(crate::i18n::tr("Copy Address")),
            Some("network.copy-address"),
        );
        menu.append_section(None, &copy);
        let blocked =
            self.selected()
                .zip(self.browser.upgrade())
                .is_some_and(|(entry, browser)| {
                    browser.blocked_patterns().contains(&entry.borrow().url)
                });
        let block = gio::Menu::new();
        if blocked {
            block.append(
                Some(crate::i18n::tr("Unblock Request Address")),
                Some("network.unblock"),
            );
        } else {
            block.append(
                Some(crate::i18n::tr("Block Request Address")),
                Some("network.block"),
            );
        }
        menu.append_section(None, &block);
        menu
    }

    /// Opens the menu of the selected request at `at` in the list.
    fn popup_menu(&self, at: Option<(f64, f64)>) {
        if self.selected().is_none() {
            return;
        }
        let popover = gtk4::PopoverMenu::from_model(Some(&self.row_menu()));
        crate::a11y::name_menu(&popover);
        popover.set_parent(&self.list);
        popover.set_has_arrow(false);
        popover.set_halign(gtk4::Align::Start);
        if let Some((x, y)) = at {
            popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        }
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    }

    /// Makes the store hold `rows`, keeping the items of requests it
    /// holds already. Whether a request it kept changed.
    fn sync(&self, rows: Vec<Row>) -> bool {
        let store = &self.store;
        let id_at = |position: u32| {
            store
                .item(position)
                .and_downcast::<BoxedAnyObject>()
                .map(|item| item.borrow::<Row>().id)
        };
        let mut changed = false;
        let mut position = 0;
        let mut rows = rows.into_iter().peekable();
        loop {
            match (id_at(position), rows.peek().map(|row| row.id)) {
                (None, None) => break,
                (None, Some(_)) => {
                    let rest: Vec<BoxedAnyObject> = rows.map(BoxedAnyObject::new).collect();
                    store.splice(position, 0, &rest);
                    break;
                }
                (Some(_), None) => {
                    store.splice(position, store.n_items() - position, &[] as &[glib::Object]);
                    break;
                }
                (Some(held), Some(next)) if held < next => {
                    let mut end = position + 1;
                    while id_at(end).is_some_and(|id| id < next) {
                        end += 1;
                    }
                    store.splice(position, end - position, &[] as &[glib::Object]);
                }
                (Some(held), Some(next)) if held == next => {
                    let row = rows.next().unwrap();
                    let item = store
                        .item(position)
                        .and_downcast::<BoxedAnyObject>()
                        .unwrap();
                    if *item.borrow::<Row>() != row {
                        item.replace(row);
                        changed = true;
                    }
                    position += 1;
                }
                (Some(held), Some(_)) => {
                    let mut run = Vec::new();
                    while let Some(row) = rows.next_if(|row| row.id < held) {
                        run.push(BoxedAnyObject::new(row));
                    }
                    store.splice(position, 0, &run);
                    position += run.len() as u32;
                }
            }
        }
        changed
    }

    /// Fills every cell and row again, for requests that changed.
    fn fill_all(&self) {
        let cells: Vec<_> = self.cells.borrow().clone();
        for (cell, fill) in cells {
            if let Some(row) = cell.upgrade().as_ref().and_then(row_of) {
                fill(&row.borrow::<Row>());
            }
        }
        self.redraw_bars();
    }

    fn redraw_bars(&self) {
        self.bars
            .borrow_mut()
            .retain(|bar| bar.upgrade().inspect(|bar| bar.queue_draw()).is_some());
    }

    /// The request of the selected row.
    fn selected(&self) -> Option<Rc<RefCell<Request>>> {
        let id = self
            .selection
            .selected_item()
            .and_downcast::<BoxedAnyObject>()?
            .borrow::<Row>()
            .id;
        self.log
            .network
            .list(false)
            .0
            .into_iter()
            .find(|request| request.borrow().id == id)
    }

    /// *Details* of the selected request.
    fn show_details(&self) {
        let on = self.details.is_active();
        self.pane.root.set_visible(on);
        if on {
            self.pane.update(self);
        }
    }

    /// The body the page reported sending with `request`: of the reports
    /// of its method and address, the one in the same place among them as
    /// `request` among the requests.
    fn sent_body(&self, request: &Request) -> Option<String> {
        let same = |method: &str, url: &str| method == request.method && url == request.url;
        let place = self
            .log
            .network
            .list(false)
            .0
            .iter()
            .take_while(|entry| entry.borrow().id != request.id)
            .filter(|entry| {
                let entry = entry.borrow();
                same(&entry.method, &entry.url)
            })
            .count();
        let sent = self.log.sent.borrow();
        let reports: Vec<&String> = sent
            .iter()
            .filter(|(method, url, _)| same(method, url))
            .map(|(_, _, body)| body)
            .collect();
        reports
            .get(place)
            .or(reports.last())
            .map(|body| (*body).clone())
    }

    /// The selected request as a `curl` command; with `secrets`, also its
    /// cookies and authorization.
    fn curl(&self, secrets: bool) -> Option<String> {
        let entry = self.selected()?;
        let request = entry.borrow();
        let body = self.sent_body(&request);
        Some(export::curl(
            &request.method,
            &request.url,
            &request.request_headers,
            body.as_deref(),
            secrets,
        ))
    }

    /// The requests after the mark as HAR, with secret headers left out
    /// and the request bodies the page reported.
    fn har(&self) -> String {
        let rows: Vec<Value> = self
            .requests()
            .0
            .iter()
            .map(|entry| {
                let r = entry.borrow();
                let mut row = json!({"id":r.id,"url":r.url,"method":r.method,"status":r.status,"mime":r.mime,"size":r.size,
                "started_ms":r.started_ms,"duration_ms":r.duration_ms,"error":r.error,
                "request_headers":headers(&r.request_headers),"response_headers":headers(&r.response_headers)});
                if let Some(body) = self.sent_body(&r) {
                    row["request_body"] = json!(body);
                }
                if let Some((_, to)) = r.redirects.first() {
                    row["redirect_url"] = json!(to);
                }
                row
            })
            .collect();
        let start = glib::DateTime::now_utc()
            .and_then(|now| now.add_seconds(-self.log.created.elapsed().as_secs_f64()))
            .and_then(|start| start.format_iso8601())
            .map(|start| start.to_string())
            .unwrap_or_default();
        bitter_agent::har::document(&json!({ "requests": rows }), &start).to_string()
    }

    /// The rows shown, as text, for *Copy*.
    fn text(&self) -> String {
        self.rows()
            .0
            .iter()
            .map(|row| format!("{}\n", row.line()))
            .collect()
    }

    /// *Clear*: hides the requests recorded so far from this panel.
    fn clear(&self) {
        self.mark.set(self.log.last_id());
        self.refresh();
    }
}

/// The actions of the panel's menus, in the group `network` of `page`.
fn actions(network: &Rc<Network>, page: &gtk4::Box) {
    let group = gio::SimpleActionGroup::new();
    let add = |name: &str, run: fn(&Network, &gtk4::Box)| {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(network);
        let held = page.downgrade();
        action.connect_activate(move |_, _| {
            if let (Some(network), Some(page)) = (weak.upgrade(), held.upgrade()) {
                run(&network, &page);
            }
        });
        group.add_action(&action);
    };
    fn copied(network: &Network, page: &gtk4::Box, text: Option<String>, what: &str) {
        if let Some(text) = text {
            page.clipboard().set_text(&text);
            if let Some(browser) = network.browser.upgrade() {
                browser.toast(crate::i18n::tr(what));
            }
        }
    }
    add("copy-curl", |network, page| {
        copied(network, page, network.curl(false), "Copied as cURL");
    });
    add("copy-curl-secrets", |network, page| {
        copied(
            network,
            page,
            network.curl(true),
            "Copied as cURL, with cookies and authorization",
        );
    });
    add("copy-address", |network, page| {
        let url = network.selected().map(|entry| entry.borrow().url.clone());
        copied(network, page, url, "Copied the address");
    });
    add("menu", |network, _| network.popup_menu(None));
    add("block", |network, _| network.block_selected(true));
    add("unblock", |network, _| network.block_selected(false));
    add("copy-har", |network, page| {
        copied(network, page, Some(network.har()), "Copied as HAR");
    });
    add("save-har", |network, page| {
        let host = network
            .web
            .upgrade()
            .and_then(|web| web.uri())
            .and_then(|uri| url::Url::parse(&uri).ok())
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "requests".to_owned());
        let dialog = gtk4::FileDialog::builder()
            .title(crate::i18n::tr("Save as HAR"))
            .accept_label(crate::i18n::tr("Save"))
            .modal(true)
            .initial_name(format!("{host}.har"))
            .build();
        let har = network.har();
        let browser = network.browser.clone();
        let window = page.root().and_downcast::<gtk4::Window>();
        dialog.save(window.as_ref(), gio::Cancellable::NONE, move |result| {
            let Some(path) = result.ok().and_then(|file| file.path()) else {
                return;
            };
            let message = match std::fs::write(&path, har) {
                Ok(()) => {
                    crate::i18n::tr("Saved {file}").replace("{file}", &path.display().to_string())
                }
                Err(error) => crate::i18n::tr("Could not save {file}: {error}")
                    .replace("{file}", &path.display().to_string())
                    .replace("{error}", &error.to_string()),
            };
            if let Some(browser) = browser.upgrade() {
                browser.toast(&message);
            }
        });
    });
    page.insert_action_group("network", Some(&group));
}

/// The Network panel of a tab.
pub(super) fn panel(
    browser: &Rc<Browser>,
    view: &Rc<TabView>,
    log: &Rc<AgentLog>,
    preserve: &gtk4::CheckButton,
) -> (gtk4::Box, Rc<Network>) {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let row = toolbar();
    let filter = gtk4::SearchEntry::builder()
        .placeholder_text(crate::i18n::tr("Filter by address, method or status"))
        .hexpand(true)
        .build();
    filter.set_widget_name("network-filter");
    filter.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
        "Filter requests",
    ))]);
    row.append(&filter);
    let mut types = vec![crate::i18n::tr("All types")];
    types.extend(Kind::ALL.iter().map(|kind| crate::i18n::tr(kind.title())));
    let kinds = gtk4::DropDown::from_strings(&types);
    kinds.set_widget_name("network-type");
    kinds.set_tooltip_text(Some(crate::i18n::tr("Show requests of one type")));
    kinds.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr("Type"))]);
    row.append(&kinds);
    let mut names = vec![crate::i18n::tr("All statuses")];
    names.extend(CLASSES.iter().map(|(_, name)| crate::i18n::tr(name)));
    let statuses = gtk4::DropDown::from_strings(&names);
    statuses.set_widget_name("network-status");
    statuses.set_tooltip_text(Some(crate::i18n::tr("Show requests of one status")));
    statuses.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr("Status"))]);
    row.append(&statuses);
    let details = gtk4::CheckButton::with_label(crate::i18n::tr("Details"));
    details.set_widget_name("network-details");
    row.append(&details);
    let copy = icon_button("edit-copy-symbolic", "Copy");
    copy.set_widget_name("network-copy");
    row.append(&copy);
    let exports = gio::Menu::new();
    exports.append(
        Some(crate::i18n::tr("Save as HAR…")),
        Some("network.save-har"),
    );
    exports.append(
        Some(crate::i18n::tr("Copy as HAR")),
        Some("network.copy-har"),
    );
    let export = gtk4::MenuButton::builder()
        .icon_name("document-save-symbolic")
        .tooltip_text(crate::i18n::tr("Export"))
        .menu_model(&exports)
        .build();
    export.add_css_class("flat");
    export.set_widget_name("network-export");
    export.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr("Export"))]);
    crate::a11y::name_menu_of(&export);
    row.append(&export);
    let clear = icon_button("edit-clear-all-symbolic", "Clear");
    clear.set_widget_name("network-clear");
    row.append(&clear);
    // The network conditions of the window, shared with automation.
    row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    let offline = gtk4::CheckButton::with_label(crate::i18n::tr("Offline"));
    offline.set_widget_name("network-offline");
    offline.set_tooltip_text(Some(crate::i18n::tr(
        "Cut every tab of this window off from the network",
    )));
    row.append(&offline);
    let mut names = vec![crate::i18n::tr("No throttling")];
    names.extend(PROFILES.iter().map(|(name, _, _)| crate::i18n::tr(name)));
    let throttling = gtk4::DropDown::from_strings(&names);
    throttling.set_widget_name("network-throttling");
    throttling.set_tooltip_text(Some(crate::i18n::tr(
        "Slow the network of every tab of this window down",
    )));
    throttling.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
        "Throttling",
    ))]);
    row.append(&throttling);
    let unblock = gtk4::Button::new();
    unblock.add_css_class("flat");
    unblock.set_widget_name("network-unblock");
    unblock.set_tooltip_text(Some(crate::i18n::tr(
        "Unblock every address blocked in this window",
    )));
    unblock.set_visible(false);
    row.append(&unblock);
    filter.set_size_request(165, -1);
    let tools = scrolling(&row);
    page.append(&tools);

    let dropped = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    dropped.set_widget_name("network-dropped");
    dropped.set_margin_start(12);
    dropped.set_margin_end(12);
    dropped.set_margin_top(4);
    dropped.set_margin_bottom(4);
    let info = gtk4::Image::from_icon_name("dialog-information-symbolic");
    info.add_css_class("dim-label");
    dropped.append(&info);
    let dropped_text = cell_label(&["caption"], false);
    dropped.append(&dropped_text);
    dropped.set_visible(false);
    page.append(&dropped);

    let store = gio::ListStore::new::<BoxedAnyObject>();
    let selection = gtk4::SingleSelection::builder()
        .model(&store)
        .autoselect(false)
        .can_unselect(true)
        .build();
    let list = gtk4::ColumnView::new(Some(selection.clone()));
    list.set_widget_name("network-list");
    list.add_css_class("devtools-list");
    list.add_css_class("data-table");
    list.set_reorderable(false);
    list.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
        "Requests",
    ))]);
    let scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&list)
        .build();
    let pane = details::Pane::new();
    pane.root.set_visible(false);
    let split = gtk4::Paned::builder()
        .orientation(gtk4::Orientation::Vertical)
        .start_child(&scroll)
        .end_child(&pane.root)
        .resize_start_child(true)
        .shrink_end_child(false)
        .vexpand(true)
        .build();

    split.set_widget_name("network-split");
    // A wide dock can show the request list and full response side by side.
    tools.hadjustment().connect_page_size_notify(glib::clone!(
        #[weak]
        split,
        move |adjustment| {
            let side = adjustment.page_size() >= 1050.;
            let direction = if side {
                gtk4::Orientation::Horizontal
            } else {
                gtk4::Orientation::Vertical
            };
            if split.orientation() != direction {
                split.set_orientation(direction);
                split.set_position(if side {
                    (adjustment.page_size() * 0.56) as i32
                } else {
                    -1
                });
            }
        }
    ));
    let content = gtk4::Stack::new();
    content.set_widget_name("network-content");
    content.add_named(&split, Some("list"));
    let empty = empty_state(
        "network-transmit-receive-symbolic",
        "No requests",
        "Requests this tab makes from now on appear here. Reload the page to record its own.",
    );
    let web = view.web.downgrade();
    empty_action(&empty, "Reload").connect_clicked(move |_| {
        if let Some(web) = web.upgrade() {
            web.reload();
        }
    });
    content.add_named(&empty, Some("empty"));
    let unmatched = empty_state("edit-find-symbolic", "No matches", "");
    content.add_named(&unmatched, Some("unmatched"));
    content.set_visible_child_name("empty");
    page.append(&content);

    let summary = cell_label(&["caption", "numeric"], false);
    summary.set_widget_name("network-summary");
    summary.set_margin_start(12);
    summary.set_margin_end(12);
    summary.set_margin_top(4);
    summary.set_margin_bottom(4);
    let footer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    footer.add_css_class("devtools-summary");
    footer.append(&summary);
    page.append(&footer);

    let network = Rc::new(Network {
        log: log.clone(),
        store,
        selection: selection.clone(),
        mark: Cell::new(0),
        filter: filter.clone(),
        kinds: kinds.clone(),
        statuses: statuses.clone(),
        details: details.clone(),
        content,
        unmatched: unmatched.clone(),
        dropped,
        dropped_text,
        summary,
        pane,
        list: list.clone(),
        browser: Rc::downgrade(browser),
        web: view.web.downgrade(),
        offline: offline.clone(),
        throttling: throttling.clone(),
        unblock: unblock.clone(),
        syncing: Cell::new(false),
        cells: RefCell::default(),
        bars: RefCell::default(),
        scale: Rc::new(Cell::new((0, 0))),
    });

    // The columns.
    let name = text_column(&network, "Name", &[], false, |row| {
        (
            file_name(&row.url),
            match &row.error {
                Some(error) => format!("{}\n{error}", row.url),
                None => row.url.clone(),
            },
        )
    });
    name.set_expand(true);
    name.set_fixed_width(180);
    list.append_column(&name);
    list.append_column(&text_column(
        &network,
        "Method",
        &["caption"],
        false,
        |row| (row.method.clone(), String::new()),
    ));
    list.append_column(&column(&network, "Status", || {
        let cell = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let icon = gtk4::Image::new();
        icon.set_pixel_size(12);
        let label = cell_label(&["numeric"], false);
        cell.append(&icon);
        cell.append(&label);
        let shown = cell.clone();
        (
            cell.upcast(),
            Rc::new(move |row: &Row| {
                for class in ["error", "warning", "dim-label"] {
                    icon.remove_css_class(class);
                    label.remove_css_class(class);
                }
                match row.status.icon() {
                    Some((name, class)) => {
                        icon.set_icon_name(Some(name));
                        icon.add_css_class(class);
                        icon.set_visible(true);
                    }
                    None => icon.set_visible(false),
                }
                if let Some(class) = row.status.color() {
                    label.add_css_class(class);
                }
                label.set_text(&row.status.text());
                shown.set_tooltip_text(match row.status {
                    Status::Done(0) => Some(crate::i18n::tr(
                        "No HTTP status: the address is not an HTTP one.",
                    )),
                    _ => None,
                });
                if let Some((status, to)) = &row.redirect {
                    shown.set_tooltip_text(Some(
                        &crate::i18n::tr("Redirected ({status}) to {to}")
                            .replace("{status}", &status.to_string())
                            .replace("{to}", to),
                    ));
                }
                if let Some(error) = &row.error {
                    shown.set_tooltip_text(Some(error));
                }
            }),
        )
    }));
    list.append_column(&text_column(&network, "Type", &["caption"], false, |row| {
        (row.kind.label().to_owned(), row.mime.clone())
    }));
    let initiator = text_column(&network, "Initiator", &["caption"], false, |row| {
        (row.initiator.clone(), row.referrer.clone())
    });
    list.append_column(&initiator);
    list.append_column(&text_column(
        &network,
        "Size",
        &["caption", "numeric"],
        true,
        |row| (size(row.size), transferred(row)),
    ));
    list.append_column(&text_column(
        &network,
        "Time",
        &["caption", "numeric"],
        true,
        |row| (row.time(), String::new()),
    ));
    let weak = Rc::downgrade(&network);
    let scale = network.scale.clone();
    let waterfall = column(&network, "Waterfall", move || {
        let area = gtk4::DrawingArea::builder()
            .content_width(60)
            .hexpand(true)
            .build();
        let bar = Rc::new(Cell::new(None::<Bar>));
        let drawn = bar.clone();
        let span = scale.clone();
        area.set_draw_func(move |area, cr, width, height| {
            if let Some(bar) = drawn.get() {
                draw_bar(area, cr, width, height, bar, span.get());
            }
        });
        if let Some(network) = weak.upgrade() {
            network.bars.borrow_mut().push(area.downgrade());
        }
        let shown = area.clone();
        (
            area.upcast(),
            Rc::new(move |row: &Row| {
                for class in ["accent", "warning", "error"] {
                    shown.remove_css_class(class);
                }
                shown.add_css_class(row.status.color().unwrap_or("accent"));
                bar.set(Some(Bar {
                    start: row.started_ms,
                    end: row.end(),
                    status: row.status,
                }));
                shown.queue_draw();
            }),
        )
    });
    waterfall.set_fixed_width(130);

    scroll.hadjustment().connect_page_size_notify(glib::clone!(
        #[weak]
        list,
        move |a| {
            let width = a.page_size();
            for column in list.columns().iter::<gtk4::ColumnViewColumn>().flatten() {
                let minimum = match column.title().as_deref() {
                    Some(t) if t == crate::i18n::tr("Initiator") => 900.,
                    Some(t) if [crate::i18n::tr("Type"), crate::i18n::tr("Size")].contains(&t) => {
                        780.
                    }
                    Some(t) if t == crate::i18n::tr("Method") => 480.,
                    Some(t) if t == crate::i18n::tr("Waterfall") => 620.,
                    _ => 0.,
                };
                column.set_visible(width >= minimum);
            }
        }
    ));
    list.append_column(&waterfall);
    // Each row's accessible name says the status in words.
    let rows = gtk4::SignalListItemFactory::new();
    let weak = Rc::downgrade(&network);
    rows.connect_setup(move |_, object| {
        let Some(row) = object.downcast_ref::<gtk4::ColumnViewRow>() else {
            return;
        };
        let named = row.clone();
        watch(
            &weak,
            object,
            Rc::new(move |row: &Row| named.set_accessible_label(&row.accessible())),
        );
    });
    list.set_row_factory(Some(&rows));

    // The controls.
    let weak = Rc::downgrade(&network);
    let refresh = move || {
        if let Some(network) = weak.upgrade() {
            network.refresh();
        }
    };
    let again = refresh.clone();
    filter.connect_search_changed(move |_| again());
    let again = refresh.clone();
    kinds.connect_selected_notify(move |_| again());
    let again = refresh.clone();
    statuses.connect_selected_notify(move |_| again());
    let again = refresh.clone();
    details.connect_toggled(glib::clone!(
        #[weak]
        split,
        #[weak]
        tools,
        move |details| {
            // A request may arrive before the list is allocated. The toolbar
            // already spans the dock even when the empty state was visible.
            if details.is_active() && split.orientation() == gtk4::Orientation::Horizontal {
                split.set_position((tools.hadjustment().page_size() * 0.56) as i32);
            }
            again();
        }
    ));
    let weak = Rc::downgrade(&network);
    selection.connect_selected_notify(move |_| {
        if let Some(network) = weak.upgrade() {
            network.show_details();
        }
    });
    let weak = Rc::downgrade(&network);
    empty_action(&unmatched, "Clear Filter").connect_clicked(move |_| {
        if let Some(network) = weak.upgrade() {
            network.filter.set_text("");
            network.kinds.set_selected(0);
            network.statuses.set_selected(0);
            network.refresh();
        }
    });
    let weak = Rc::downgrade(&network);
    clear.connect_clicked(move |_| {
        if let Some(network) = weak.upgrade() {
            network.clear();
        }
    });
    let weak = Rc::downgrade(&network);
    copy.connect_clicked(move |button| {
        if let Some(network) = weak.upgrade() {
            button.clipboard().set_text(&network.text());
        }
    });
    actions(&network, &page);

    // The network conditions.
    let weak = Rc::downgrade(&network);
    offline.connect_toggled(move |check| {
        let Some(network) = weak.upgrade() else {
            return;
        };
        let Some(browser) = network.browser.upgrade() else {
            return;
        };
        if network.syncing.get() {
            return;
        }
        let on = check.is_active();
        let message = if on {
            crate::i18n::tr("Every tab of this window is offline")
        } else {
            crate::i18n::tr("Tabs of this window reach the network again")
        };
        network.change_conditions(&browser, message.to_owned(), async move |browser| {
            browser.set_offline(on).await
        });
    });
    let weak = Rc::downgrade(&network);
    throttling.connect_selected_notify(move |dropdown| {
        let Some(network) = weak.upgrade() else {
            return;
        };
        let Some(browser) = network.browser.upgrade() else {
            return;
        };
        if network.syncing.get() {
            return;
        }
        let at = dropdown.selected() as usize;
        let (latency, kbps) = match at {
            0 => (0, 0),
            _ => match PROFILES.get(at - 1) {
                Some((_, latency, kbps)) => (*latency, *kbps),
                // The custom limits automation set stay.
                None => return,
            },
        };
        if let Err(error) = browser.set_throttling(latency, kbps) {
            browser.toast(&error.message);
        }
        network.sync_controls();
    });
    let weak = Rc::downgrade(&network);
    unblock.connect_clicked(move |_| {
        let Some(network) = weak.upgrade() else {
            return;
        };
        let Some(browser) = network.browser.upgrade() else {
            return;
        };
        network.change_conditions(
            &browser,
            crate::i18n::tr("No address is blocked").to_owned(),
            async move |browser| browser.set_blocked(Vec::new()).await,
        );
    });

    // The menu of a request: a right click on its row, or the menu key.
    let weak = Rc::downgrade(&network);
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let menu = key == gdk::Key::Menu
            || (key == gdk::Key::F10 && modifiers.contains(gdk::ModifierType::SHIFT_MASK));
        if menu && let Some(network) = weak.upgrade() {
            network.popup_menu(None);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    list.add_controller(keys);

    // A navigation hides the requests before it, unless *Preserve log*
    // is on. The main document starts after this.
    let weak = Rc::downgrade(&network);
    let keep = preserve.downgrade();
    let handler = Cell::new(Some(view.web.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Started
            && keep.upgrade().is_some_and(|preserve| !preserve.is_active())
            && let Some(network) = weak.upgrade()
        {
            network.mark.set(network.log.last_id());
        }
    })));
    let web = view.web.downgrade();
    page.connect_destroy(move |_| {
        if let (Some(web), Some(id)) = (web.upgrade(), handler.take()) {
            web.disconnect(id);
        }
    });

    // The dock owns the state. Stop polling when it releases the panel.
    let weak = page.downgrade();
    let panel = Rc::downgrade(&network);
    glib::timeout_add_local(Duration::from_millis(300), move || {
        let (Some(page), Some(network)) = (weak.upgrade(), panel.upgrade()) else {
            return glib::ControlFlow::Break;
        };
        if page.is_mapped() {
            network.refresh();
        }
        glib::ControlFlow::Continue
    });
    (page, network)
}

#[cfg(test)]
mod tests {
    use super::super::super::browser_tests::{Fixture, WAIT};
    use super::*;
    use crate::test_support::{Server, wait_until};
    use bitter_agent::protocol::Call;

    /// The page of the fixtures: one request of each type, a 404, a 500
    /// and a request that fails. `CLOSED` is an address nothing answers.
    const INDEX: &str = r#"<!doctype html><title>Network</title>
<link rel=stylesheet href=/s.css>
<style>@font-face { font-family: Probe; src: url(/f.woff2) } p { font-family: Probe }</style>
<script src=/a.js></script>
<p>text</p><img src=/i.png><iframe src=/frame></iframe>
<audio src=/m.mp3 preload=auto></audio>
<iframe src=/doc.xml></iframe>
<script>
const x = new XMLHttpRequest(); x.open("GET", "/x"); x.send();
Promise.allSettled([fetch("/api"), fetch("/missing"), fetch("/boom"), fetch("CLOSED/gone")])
  .then(() => { document.title = "Network done"; });
</script>"#;

    /// The status, type and body the fixture server answers `path` with;
    /// `closed` is an address nothing answers.
    fn route(path: &str, closed: &str) -> (u16, &'static str, String) {
        let html = "text/html; charset=utf-8";
        match path {
            "/" => (200, html, INDEX.replace("CLOSED", closed)),
            "/other" | "/third" => (
                200,
                html,
                format!("<!doctype html><title>{path}</title><img src=/o.png>"),
            ),
            "/s.css" => (200, "text/css", "p { color: red }".into()),
            "/a.js" => (200, "text/javascript", "window.loaded = 1;".into()),
            "/i.png" | "/o.png" => (200, "image/png", "not a picture".into()),
            "/f.woff2" => (200, "font/woff2", "wOF2".into()),
            "/frame" => (
                200,
                html,
                "<!doctype html><title>Frame</title><p>frame".into(),
            ),
            "/m.mp3" => (200, "audio/mpeg", "ID3 not a sound".into()),
            // An XML document styled by XSLT: the style sheet's
            // destination is `xslt`, which the panel calls other.
            "/doc.xml" => (
                200,
                "application/xml",
                r#"<?xml version="1.0"?><?xml-stylesheet type="text/xsl" href="/t.xsl"?><root/>"#
                    .into(),
            ),
            "/t.xsl" => (
                200,
                "application/xslt+xml",
                r#"<?xml version="1.0"?><xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><html><body>styled</body></html></xsl:template></xsl:stylesheet>"#
                    .into(),
            ),
            "/api" => (200, "application/json", r#"{"answer":42}"#.into()),
            "/x" => (200, "text/plain", "xhr".into()),
            "/boom" => (500, "text/plain", "broken".into()),
            _ => (404, "text/plain", "nothing here".into()),
        }
    }

    fn site(closed: &str) -> Server {
        let closed = closed.to_owned();
        Server::start(move |head| {
            let path = head.split(' ').nth(1).unwrap_or("/");
            if path == "/redir" {
                return b"HTTP/1.1 302 Found\r\nLocation: /blocked.js\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
            }
            let (status, kind, body) = route(path, &closed);
            format!(
                "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
                 Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_bytes()
        })
    }

    /// An address on the loopback interface that nothing answers.
    fn closed() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port())
    }

    /// Runs one call of an automation client, as the control socket does.
    fn automate(f: &Fixture, method: &str, params: Value) -> Value {
        let call = Call::parse(method, &params).unwrap();
        let outcome = Rc::new(RefCell::new(None));
        let (slot, browser) = (outcome.clone(), f.browser.clone());
        glib::spawn_future_local(async move {
            let result = browser.automate(call).await;
            slot.replace(Some(result));
        });
        assert!(
            wait_until(WAIT, || outcome.borrow().is_some()),
            "{method} did not answer"
        );
        outcome
            .take()
            .unwrap()
            .unwrap_or_else(|error| panic!("{method} {params}: {error}"))
    }

    /// The first widget below `root` that `test` accepts.
    fn below(root: &gtk4::Widget, test: &dyn Fn(&gtk4::Widget) -> bool) -> Option<gtk4::Widget> {
        let mut child = root.first_child();
        while let Some(current) = child {
            if test(&current) {
                return Some(current);
            }
            if let Some(found) = below(&current, test) {
                return Some(found);
            }
            child = current.next_sibling();
        }
        None
    }

    /// The widget named `name` below `root`.
    fn named<T: IsA<gtk4::Widget>>(root: &gtk4::Widget, name: &str) -> T {
        below(root, &|widget| widget.widget_name() == name)
            .and_downcast::<T>()
            .unwrap_or_else(|| panic!("no {name}"))
    }

    /// The Network panel of a tab, shown.
    fn open(f: &Fixture, view: &TabView) -> gtk4::Widget {
        if view.panels.borrow().is_none() {
            f.browser.command("diagnostics");
        }
        let stack = view.panels.borrow().as_ref().unwrap().stack.clone();
        stack.set_visible_child_name("network");
        stack.child_by_name("network").unwrap()
    }

    /// The rows the list holds.
    fn listed(page: &gtk4::Widget) -> Vec<Row> {
        let list = named::<gtk4::ColumnView>(page, "network-list");
        let model = list
            .model()
            .and_downcast::<gtk4::SingleSelection>()
            .unwrap()
            .model()
            .unwrap();
        (0..model.n_items())
            .map(|at| {
                model
                    .item(at)
                    .and_downcast::<BoxedAnyObject>()
                    .unwrap()
                    .borrow::<Row>()
                    .clone()
            })
            .collect()
    }

    fn path(row: &Row) -> String {
        url::Url::parse(&row.url).map_or_else(|_| row.url.clone(), |url| url.path().to_owned())
    }

    fn paths(page: &gtk4::Widget) -> Vec<String> {
        listed(page).iter().map(path).collect()
    }

    fn summary_text(page: &gtk4::Widget) -> String {
        named::<gtk4::Label>(page, "network-summary")
            .text()
            .to_string()
    }

    fn content(page: &gtk4::Widget) -> String {
        named::<gtk4::Stack>(page, "network-content")
            .visible_child_name()
            .unwrap_or_default()
            .to_string()
    }

    /// The panels' *Preserve log*.
    fn preserve(view: &TabView) -> gtk4::CheckButton {
        let frame = view.panels.borrow().as_ref().unwrap().frame.clone();
        below(frame.upcast_ref(), &|widget| {
            widget
                .downcast_ref::<gtk4::CheckButton>()
                .is_some_and(|check| check.label().as_deref() == Some("Preserve log"))
        })
        .and_downcast()
        .unwrap()
    }

    /// The text of the text view named `name`.
    fn read(page: &gtk4::Widget, name: &str) -> String {
        let buffer = named::<gtk4::TextView>(page, name).buffer();
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string()
    }

    /// The names of the tags at the start of `needle` in the text view
    /// named `name`.
    fn tags_at(page: &gtk4::Widget, name: &str, needle: &str) -> Vec<String> {
        let text = read(page, name);
        let Some(at) = text.find(needle) else {
            return Vec::new();
        };
        let buffer = named::<gtk4::TextView>(page, name).buffer();
        buffer
            .iter_at_offset(text[..at].chars().count() as i32)
            .tags()
            .iter()
            .filter_map(|tag| tag.name().map(|name| name.to_string()))
            .collect()
    }

    /// Selects the row of the request to `want`.
    fn select(page: &gtk4::Widget, want: &str) {
        let at = listed(page)
            .iter()
            .position(|row| path(row) == want)
            .unwrap_or_else(|| panic!("no row of {want}: {:?}", paths(page)));
        named::<gtk4::ColumnView>(page, "network-list")
            .model()
            .and_downcast::<gtk4::SingleSelection>()
            .unwrap()
            .set_selected(at as u32);
    }

    /// What the clipboard holds now.
    fn clipboard(widget: &impl IsA<gtk4::Widget>) -> String {
        let copied = Rc::new(RefCell::new(None));
        let reply = copied.clone();
        widget
            .clipboard()
            .read_text_async(gio::Cancellable::NONE, move |text| {
                reply.replace(Some(
                    text.ok()
                        .flatten()
                        .map(|text| text.to_string())
                        .unwrap_or_default(),
                ));
            });
        assert!(wait_until(WAIT, || copied.borrow().is_some()));
        copied.take().unwrap()
    }

    /// Runs an action of the panel's menus, as a click on its item does,
    /// and returns what it copied.
    fn copy_with(page: &gtk4::Widget, action: &str) -> String {
        page.clipboard().set_text("");
        assert!(
            page.activate_action(&format!("network.{action}"), None)
                .is_ok(),
            "{action}"
        );
        let mut copied = String::new();
        assert!(
            wait_until(WAIT, || {
                copied = clipboard(page);
                !copied.is_empty()
            }),
            "{action} copied nothing"
        );
        copied
    }

    /// The items of the selected request's menu, opened as the menu key
    /// opens it.
    fn menu(page: &gtk4::Widget) -> Vec<String> {
        assert!(page.activate_action("network.menu", None).is_ok());
        let list = named::<gtk4::ColumnView>(page, "network-list");
        let popover = below(list.upcast_ref(), &|widget| {
            widget.is::<gtk4::PopoverMenu>()
        })
        .and_downcast::<gtk4::PopoverMenu>()
        .expect("the menu");
        let model = popover.menu_model().unwrap();
        popover.popdown();
        popover.unparent();
        let mut labels = Vec::new();
        for section in 0..model.n_items() {
            let items = model.item_link(section, "section").unwrap();
            for at in 0..items.n_items() {
                labels.push(
                    items
                        .item_attribute_value(at, "label", None)
                        .and_then(|label| label.get::<String>())
                        .unwrap(),
                );
            }
        }
        labels
    }

    /// Saves a screenshot of the screen when `BITTER_PANEL_SHOTS` names a
    /// folder, with the browser's style sheet, which the other tests do
    /// without.
    fn screenshot(label: &str) {
        if let Ok(folder) = std::env::var("BITTER_PANEL_SHOTS") {
            static STYLED: std::sync::Once = std::sync::Once::new();
            STYLED.call_once(crate::style::load);
            let _ = wait_until(Duration::from_millis(600), || false);
            assert!(
                std::process::Command::new("import")
                    .args(["-window", "root", &format!("{folder}/{label}.png")])
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }

    fn request(headers: &[(&str, &str)], mime: &str, url: &str) -> Request {
        Request {
            url: url.into(),
            mime: mime.into(),
            request_headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            ..Request::default()
        }
    }

    #[test]
    fn a_request_is_typed_by_destination_then_mime_then_address() {
        let dest = |value: &str| Kind::of(&request(&[("sec-fetch-dest", value)], "", ""));
        assert_eq!(dest("iframe"), Kind::Document);
        assert_eq!(dest("worker"), Kind::Script);
        assert_eq!(dest("empty"), Kind::Fetch);
        assert_eq!(dest("track"), Kind::Media);
        assert_eq!(dest("manifest"), Kind::Other);
        let mime = |value: &str| Kind::of(&request(&[], value, "https://a.test/x"));
        assert_eq!(mime("application/javascript; charset=utf-8"), Kind::Script);
        assert_eq!(mime("Image/PNG"), Kind::Image);
        assert_eq!(mime("application/x-font-ttf"), Kind::Font);
        assert_eq!(mime("video/webm"), Kind::Media);
        assert_eq!(mime("application/xhtml+xml"), Kind::Document);
        assert_eq!(mime("application/json"), Kind::Other);
        let address = |value: &str| Kind::of(&request(&[], "", value));
        assert_eq!(address("https://a.test/v1.2/clip.MP3?x=1"), Kind::Media);
        assert_eq!(address("https://a.test/a.css"), Kind::Style);
        assert_eq!(address("https://a.test/font.woff2"), Kind::Font);
        assert_eq!(address("https://a.test/dir.js/"), Kind::Other);
        assert_eq!(address("not an address"), Kind::Other);
    }

    #[test]
    fn statuses_rows_and_the_summary_read_the_recorder() {
        let mut pending = request(&[("Sec-Fetch-Dest", "script")], "", "https://a.test/a.js");
        pending.started_ms = 10;
        assert_eq!(Status::of(&pending), Status::Pending);
        let mut done = pending.clone();
        done.duration_ms = Some(30);
        for (code, class, icon, color) in [
            (0, Class::Success, None, None),
            (204, Class::Success, None, None),
            (304, Class::Redirect, None, None),
            (
                404,
                Class::ClientError,
                Some("dialog-warning-symbolic"),
                Some("warning"),
            ),
            (
                503,
                Class::ServerError,
                Some("dialog-error-symbolic"),
                Some("error"),
            ),
        ] {
            done.status = code;
            let status = Status::of(&done);
            assert_eq!(status, Status::Done(code));
            assert_eq!(status.class(), class);
            assert_eq!(status.icon().map(|(name, _)| name), icon);
            assert_eq!(status.color(), color);
        }
        let mut failed = pending.clone();
        failed.error = Some("refused".into());
        assert_eq!(Status::of(&failed), Status::Failed);
        assert_eq!(Status::Failed.color(), Some("error"));
        failed.blocked = true;
        assert_eq!(Status::of(&failed), Status::Blocked);
        assert_eq!(Status::Blocked.color(), None);
        assert_eq!(Status::Blocked.icon().unwrap().1, "dim-label");

        // Sizes: the announced length is what was transferred; a kept
        // body is the decoded size; a discarded one (one NUL) is unknown.
        done.status = 200;
        done.size = 1000;
        done.kept = Some(glib::Bytes::from_owned(vec![b'a'; 1500]));
        let row = Row::of(&done);
        assert_eq!((row.transferred, row.size), (1000, 1500));
        done.kept = Some(glib::Bytes::from_owned(vec![0]));
        assert_eq!(Row::of(&done).size, 1000);
        done.size = 0;
        done.kept = Some(glib::Bytes::from_owned(vec![b'b'; 20]));
        assert_eq!(Row::of(&done).transferred, 20);
        done.request_headers
            .push(("Referer".into(), "https://a.test/dir/page".into()));
        assert_eq!(Row::of(&done).initiator, "page");
        done.request_headers[1].1 = "http://127.0.0.1:8080/".into();
        assert_eq!(Row::of(&done).initiator, "127.0.0.1:8080");

        let rows = [
            Row {
                started_ms: 100,
                duration_ms: Some(30),
                transferred: 1000,
                size: 1500,
                ..Row::default()
            },
            Row {
                started_ms: 120,
                duration_ms: Some(210),
                transferred: 500,
                size: 500,
                ..Row::default()
            },
            Row {
                started_ms: 400,
                status: Status::Pending,
                ..Row::default()
            },
        ];
        // GLib writes sizes in the person's locale.
        assert_eq!(
            summary(&rows, 3),
            format!(
                "3 requests · {} transferred · {} resources · loaded in 230 ms",
                size(1500),
                size(2000)
            )
        );
        let none = size(0);
        assert_eq!(
            summary(&rows[2..], 3),
            format!("1 of 3 requests · {none} transferred · {none} resources")
        );
        assert_eq!(
            summary(&[], 1),
            format!("0 of 1 request · {none} transferred · {none} resources")
        );
        assert_eq!(duration(1234), "1.23 s");
        assert_eq!(
            (grouped(4500), grouped(500), grouped(1_234_567)),
            ("4,500".into(), "500".into(), "1,234,567".into())
        );
        let filter = |text: &str, kind, class| Filter {
            text: text.into(),
            kind,
            class,
        };
        let row = Row {
            url: "https://a.test/API/list".into(),
            method: "POST".into(),
            kind: Kind::Fetch,
            status: Status::Done(201),
            ..Row::default()
        };
        assert!(row.matches(&filter("api", None, None)));
        assert!(row.matches(&filter("post", Some(Kind::Fetch), Some(Class::Success))));
        assert!(row.matches(&filter("201", None, None)));
        assert!(!row.matches(&filter("", Some(Kind::Image), None)));
        assert!(!row.matches(&filter("", None, Some(Class::ClientError))));
        assert!(row.accessible().contains("status 201"));
        assert!(row.line().starts_with("POST\t201\tfetch"));
    }

    /// DEV-05.1, DEV-05.2 and DEV-05.6: the list of an ordinary tab, each
    /// type filter, the status and text filters, and the summary.
    #[gtk4::test]
    fn the_network_panel_lists_types_and_statuses_and_filters_them() {
        let closed = closed();
        let site = site(&closed);
        let f = Fixture::new();
        f.window.window.set_size_request(1400, 960);
        let view = f.active().view().unwrap();
        let page = open(&f, &view);
        assert_eq!(content(&page), "empty");
        f.load(&site.base, "Network done");
        let expected = [
            ("/", Kind::Document),
            ("/s.css", Kind::Style),
            ("/a.js", Kind::Script),
            ("/i.png", Kind::Image),
            ("/f.woff2", Kind::Font),
            ("/frame", Kind::Document),
            ("/m.mp3", Kind::Media),
            ("/doc.xml", Kind::Document),
            ("/t.xsl", Kind::Other),
            ("/x", Kind::Fetch),
            ("/api", Kind::Fetch),
            ("/missing", Kind::Fetch),
            ("/boom", Kind::Fetch),
            ("/gone", Kind::Fetch),
        ];
        assert!(
            wait_until(WAIT, || {
                let rows = listed(&page);
                expected.iter().all(|(want, _)| {
                    rows.iter()
                        .any(|row| path(row) == *want && row.status != Status::Pending)
                })
            }),
            "{:?}",
            listed(&page)
        );
        // The engine's media player and the icon can still add requests:
        // the list must hold still for a moment.
        let mut rows = listed(&page);
        for _ in 0..20 {
            wait_until(Duration::from_millis(700), || false);
            let now = listed(&page);
            if now == rows {
                break;
            }
            rows = now;
        }
        for (want, kind) in expected {
            let row = rows.iter().find(|row| path(row) == want).unwrap();
            assert_eq!(row.kind, kind, "{row:?}");
        }
        let find = |want: &str| rows.iter().find(|row| path(row) == want).unwrap().clone();
        assert_eq!(find("/").initiator, "navigation");
        assert_eq!(
            find("/s.css").initiator,
            site.base.trim_start_matches("http://")
        );
        assert_eq!(find("/missing").status, Status::Done(404));
        assert_eq!(find("/boom").status, Status::Done(500));
        assert_eq!(find("/gone").status, Status::Failed);
        assert_eq!(find("/api").transferred, 13);
        assert_eq!(content(&page), "list");

        // The summary counts what the server sent. The engine's media
        // player opens one request it never reads (status 0).
        let total = rows.len();
        let sent: u64 = rows
            .iter()
            .filter(|row| matches!(row.status, Status::Done(code) if code != 0))
            .map(|row| route(&path(row), &closed).2.len() as u64)
            .sum();
        let expected = format!(
            "{total} requests · {} transferred · {} resources · loaded in ",
            size(sent),
            size(sent)
        );
        assert!(
            wait_until(WAIT, || summary_text(&page).starts_with(&expected)),
            "{} against {expected}",
            summary_text(&page)
        );
        screenshot("network-light");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        screenshot("network-dark");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);

        // Each type filter shows its requests and nothing else.
        let kinds = named::<gtk4::DropDown>(&page, "network-type");
        for (at, kind) in Kind::ALL.iter().enumerate() {
            kinds.set_selected(at as u32 + 1);
            let want = rows.iter().filter(|row| row.kind == *kind).count();
            assert!(want > 0, "no request of type {kind:?}");
            assert!(
                wait_until(WAIT, || listed(&page).len() == want
                    && listed(&page).iter().all(|row| row.kind == *kind)
                    && summary_text(&page).starts_with(&format!("{want} of {total} "))),
                "{kind:?}: {:?} {}",
                paths(&page),
                summary_text(&page)
            );
        }
        kinds.set_selected(0);

        // Status filters.
        let statuses = named::<gtk4::DropDown>(&page, "network-status");
        for (name, want) in [("4xx", "/missing"), ("5xx", "/boom"), ("Failed", "/gone")] {
            let at = CLASSES
                .iter()
                .position(|(_, label)| *label == name)
                .unwrap();
            statuses.set_selected(at as u32 + 1);
            assert!(
                wait_until(WAIT, || paths(&page).contains(&want.to_owned())
                    && listed(&page)
                        .iter()
                        .all(|row| row.status.class() == CLASSES[at].0)),
                "{name}: {:?}",
                paths(&page)
            );
        }
        statuses.set_selected(1);
        assert!(wait_until(WAIT, || paths(&page)
            .contains(&"/api".to_owned())
            && !paths(&page).contains(&"/boom".to_owned())));
        statuses.set_selected(0);

        // The text filter, a filter that hides everything, and its button.
        let filter = named::<gtk4::SearchEntry>(&page, "network-filter");
        filter.set_text("/API");
        assert!(
            wait_until(WAIT, || paths(&page) == ["/api"]),
            "{:?}",
            paths(&page)
        );
        assert_eq!(
            summary_text(&page),
            format!(
                "1 of {total} requests · {} transferred · {} resources · loaded in {}",
                size(13),
                size(13),
                find("/api").time()
            )
        );
        filter.set_text("nothing at all");
        assert!(wait_until(WAIT, || content(&page) == "unmatched"));
        let unmatched = named::<gtk4::Stack>(&page, "network-content")
            .child_by_name("unmatched")
            .and_downcast::<adw::StatusPage>()
            .unwrap();
        assert_eq!(
            unmatched.description().as_deref(),
            Some("Nothing matches “nothing at all”.")
        );
        unmatched
            .child()
            .and_downcast::<gtk4::Button>()
            .unwrap()
            .emit_clicked();
        assert!(filter.text().is_empty());
        assert!(wait_until(WAIT, || listed(&page).len() >= total));

        // Details of the selected request; Copy gives the rows shown.
        let at = listed(&page)
            .iter()
            .position(|row| path(row) == "/api")
            .unwrap();
        named::<gtk4::CheckButton>(&page, "network-details").set_active(true);
        named::<gtk4::ColumnView>(&page, "network-list")
            .model()
            .and_downcast::<gtk4::SingleSelection>()
            .unwrap()
            .set_selected(at as u32);
        assert!(
            wait_until(WAIT, || named::<gtk4::Box>(&page, "network-details-pane")
                .is_visible()
                && read(&page, "network-headers")
                    .contains("Type: fetch (application/json)")
                && read(&page, "network-headers").contains("Sec-Fetch-Dest: empty")
                && read(&page, "network-body-text").contains("\"answer\": 42")),
            "{}\n{}",
            read(&page, "network-headers"),
            read(&page, "network-body-text")
        );
        screenshot("network-details");
        filter.set_text("/missing");
        let copy = named::<gtk4::Button>(&page, "network-copy");
        assert!(wait_until(WAIT, || paths(&page) == ["/missing"]));
        copy.emit_clicked();
        let copied = Rc::new(RefCell::new(String::new()));
        let reply = copied.clone();
        copy.clipboard()
            .read_text_async(gio::Cancellable::NONE, move |text| {
                reply.replace(text.unwrap().unwrap().to_string());
            });
        assert!(wait_until(WAIT, || !copied.borrow().is_empty()));
        assert!(
            copied
                .borrow()
                .starts_with(&format!("GET\t404\tfetch\t{}\t", size(12))),
            "{}",
            copied.borrow()
        );
        close_panels(&view);
    }

    /// The ids and addresses of the requests an automation client reads.
    fn recorded(f: &Fixture) -> Vec<(u64, String)> {
        automate(f, "page.network", json!({}))["requests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|request| {
                (
                    request["id"].as_u64().unwrap(),
                    request["url"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    fn entries(page: &gtk4::Widget) -> Vec<(u64, String)> {
        listed(page)
            .into_iter()
            .map(|row| (row.id, row.url))
            .collect()
    }

    /// DEV-05 and DEV-05.2 on a tab under automation: the panel lists the
    /// entries the client reads; *Clear* and a navigation without
    /// *Preserve log* hide them in the panel only; a request blocked after
    /// a redirect is marked.
    #[gtk4::test]
    fn the_panel_lists_what_automation_reads_and_clears_only_itself() {
        let closed = closed();
        let site = site(&closed);
        let f = Fixture::new();
        f.window.window.set_size_request(1400, 960);
        automate(
            &f,
            "page.navigate",
            json!({ "url": format!("{}/", site.base) }),
        );
        let view = f.active().view().unwrap();
        assert!(view.agent.get().is_some());
        let page = open(&f, &view);
        automate(
            &f,
            "page.wait",
            json!({ "network_idle": true, "timeout_ms": 10000 }),
        );
        // The same entries as `bitter-cli agent network`.
        assert!(
            wait_until(WAIT, || {
                let recorded = recorded(&f);
                recorded.len() >= 10 && entries(&page) == recorded
            }),
            "{:?} against {:?}",
            entries(&page),
            recorded(&f)
        );
        let before = recorded(&f);

        // *Clear* empties the panel and leaves the recorder.
        named::<gtk4::Button>(&page, "network-clear").emit_clicked();
        assert!(listed(&page).is_empty());
        assert_eq!(content(&page), "empty");
        assert_eq!(recorded(&f), before);

        // A navigation without *Preserve log*: the panel shows the new
        // page only, the client still reads both.
        assert!(!preserve(&view).is_active());
        automate(
            &f,
            "page.navigate",
            json!({ "url": format!("{}/other", site.base) }),
        );
        assert!(
            wait_until(WAIT, || paths(&page).contains(&"/o.png".to_owned())),
            "{:?}",
            paths(&page)
        );
        assert!(paths(&page).iter().all(|path| path != "/api"));
        let after = recorded(&f);
        assert!(after.starts_with(&before), "{after:?}");

        // With *Preserve log*, the next page adds to the list.
        preserve(&view).set_active(true);
        automate(
            &f,
            "page.navigate",
            json!({ "url": format!("{}/third", site.base) }),
        );
        assert!(
            wait_until(WAIT, || {
                let paths = paths(&page);
                paths.contains(&"/other".to_owned()) && paths.contains(&"/third".to_owned())
            }),
            "{:?}",
            paths(&page)
        );

        // A request the browser blocks after a redirect.
        automate(&f, "network.block", json!({ "patterns": ["*/blocked.js"] }));
        view.web.evaluate_javascript(
            "fetch('/redir').catch(() => {})",
            None,
            None,
            gio::Cancellable::NONE,
            |_| {},
        );
        assert!(
            wait_until(WAIT, || listed(&page)
                .iter()
                .any(|row| path(row) == "/redir" && row.status == Status::Blocked)),
            "{:?}",
            listed(&page)
        );
        let statuses = named::<gtk4::DropDown>(&page, "network-status");
        let at = CLASSES
            .iter()
            .position(|(class, _)| *class == Class::Blocked)
            .unwrap();
        statuses.set_selected(at as u32 + 1);
        assert!(
            wait_until(WAIT, || paths(&page) == ["/redir"]),
            "{:?}",
            paths(&page)
        );
        screenshot("network-blocked");
        close_panels(&view);
        // The client still records.
        assert!(view.recording.get());
    }

    /// DEV-05.2 on an ordinary tab: *Preserve log* keeps the requests of
    /// the page before a navigation. Closing the panel stops the reports
    /// of the document on screen, and opening it again resumes them
    /// (ADR 0002, finding 3).
    #[gtk4::test]
    fn preserve_log_keeps_requests_and_a_closed_panel_stops_the_page_reports() {
        let closed = closed();
        let site = site(&closed);
        let f = Fixture::new();
        f.window.window.set_size_request(1400, 960);
        f.load(&format!("{}/other", site.base), "/other");
        let view = f.active().view().unwrap();
        let page = open(&f, &view);
        view.web.reload();
        assert!(
            wait_until(WAIT, || paths(&page).contains(&"/o.png".to_owned())),
            "{:?}",
            paths(&page)
        );
        // Without *Preserve log* the next page replaces the list.
        f.load(&format!("{}/third", site.base), "/third");
        assert!(
            wait_until(WAIT, || {
                let paths = paths(&page);
                paths.contains(&"/third".to_owned()) && !paths.contains(&"/other".to_owned())
            }),
            "{:?}",
            paths(&page)
        );
        preserve(&view).set_active(true);
        f.load(&format!("{}/other", site.base), "/other");
        assert!(
            wait_until(WAIT, || {
                let paths = paths(&page);
                paths.contains(&"/third".to_owned()) && paths.contains(&"/other".to_owned())
            }),
            "{:?}",
            paths(&page)
        );

        // Native panel switches preserve the recorder and the visible rows.
        f.browser.command("show_console");
        f.browser.command("show_network");
        assert!(preserve(&view).is_active());
        assert!(view.recording.get());
        view.web
            .evaluate_javascript("fetch('/api')", None, None, gio::Cancellable::NONE, |_| {});
        assert!(wait_until(WAIT, || {
            let seen = paths(&page);
            ["/third", "/other", "/api"]
                .iter()
                .all(|path| seen.iter().any(|seen| seen == path))
        }));
        // Closed: the document on screen reports nothing, even to a
        // recorder that listens.
        let log = view.diagnostics.get().unwrap().0.clone();
        close_panels(&view);
        wait_until(Duration::from_millis(300), || false);
        view.recording.set(true);
        let post = "console.info('quiet'); fetch('/api', { method: 'POST', body: 'quiet' })";
        view.web
            .evaluate_javascript(post, None, None, gio::Cancellable::NONE, |_| {});
        wait_until(Duration::from_secs(1), || false);
        assert!(log.console.list(false).0.is_empty());
        assert!(log.sent.borrow().is_empty());
        view.recording.set(false);
        // Open again: the same document reports again.
        open(&f, &view);
        let post = "console.info('heard'); fetch('/api', { method: 'POST', body: 'heard' })";
        view.web
            .evaluate_javascript(post, None, None, gio::Cancellable::NONE, |_| {});
        assert!(wait_until(WAIT, || log
            .console
            .list(false)
            .0
            .iter()
            .any(|message| message.text == "heard")));
        assert!(wait_until(WAIT, || log
            .sent
            .borrow()
            .iter()
            .any(|(_, _, body)| body == "heard")));
        assert!(!log.console.list(false).0.iter().any(|m| m.text == "quiet"));
        close_panels(&view);
    }

    /// The page of the details fixtures: a query, a form post with an
    /// authorization header, a picture, a binary body, a large JSON body,
    /// one over the panel's limit, a redirect, a 404 and code to color.
    const DETAILS: &str = r#"<!doctype html><title>Details</title>
<img src=/pic.png alt=picture>
<script>
Promise.allSettled([
  fetch("/api?q=a+b&n=%C3%A9"),
  fetch("/form", { method: "POST", body: "user=me&note=x%26y",
    headers: { "Authorization": "Bearer t0ken", "Content-Type": "application/x-www-form-urlencoded" } }),
  fetch("/bin"), fetch("/large.json"), fetch("/huge"), fetch("/hop"), fetch("/missing"),
  fetch("/app.js"),
]).then(() => { document.title = "Details done"; });
</script>"#;

    /// A PNG of 3 × 2 white pixels.
    fn png() -> Vec<u8> {
        let pixels = glib::Bytes::from_owned(vec![255u8; 3 * 2 * 4]);
        gdk::MemoryTexture::new(3, 2, gdk::MemoryFormat::R8g8b8a8, &pixels, 12)
            .save_to_png_bytes()
            .to_vec()
    }

    /// The JSON body of `/large.json`: about 1.2 MB.
    fn large_json() -> String {
        let items: Vec<Value> = (0..20_000)
            .map(|n| json!({ "n": n, "name": format!("item {n}"), "tags": ["a", "b"] }))
            .collect();
        serde_json::to_string(&items).unwrap()
    }

    fn details_site() -> Server {
        let (png, large) = (png(), large_json());
        Server::start(move |head| {
            let target = head.split(' ').nth(1).unwrap_or("/");
            let path = target.split('?').next().unwrap_or("/");
            let answer = |status: u16, kind: &str, body: &[u8]| {
                let mut out = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
                     Cache-Control: no-store\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                out.extend_from_slice(body);
                out
            };
            match path {
                "/" => answer(200, "text/html", DETAILS.as_bytes()),
                "/api" => answer(200, "application/json", br#"{"answer":42,"list":["a","b"]}"#),
                "/api2" => answer(200, "application/json", br#"{"hop":true}"#),
                "/form" => answer(200, "text/plain", b"ok"),
                "/pic.png" => answer(200, "image/png", &png),
                "/bin" => answer(200, "application/octet-stream", &(0..=255u8).collect::<Vec<_>>()),
                "/large.json" => answer(200, "application/json", large.as_bytes()),
                "/huge" => answer(200, "text/plain", &vec![b'h'; 3 * 1024 * 1024]),
                "/app.js" => answer(200, "text/javascript", b"const a = 'x'; // note\n"),
                "/hop" => b"HTTP/1.1 302 Found\r\nLocation: /api2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                "/blocked.js" => answer(200, "text/javascript", b"window.ran = 1;"),
                "/redir" => b"HTTP/1.1 302 Found\r\nLocation: /blocked.js\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                "/slow" => answer(200, "text/html", b"<!doctype html><title>Slow</title>"),
                "/worker" => answer(200, "text/html", WORKER_PAGE.as_bytes()),
                "/sw.js" => answer(200, "text/javascript", WORKER.as_bytes()),
                _ => answer(404, "text/plain", b"nothing here"),
            }
        })
    }

    /// Selects `want` and waits until its details show `ready` in the
    /// text view `view`.
    fn details_of(page: &gtk4::Widget, want: &str, view: &str, ready: &str) {
        select(page, want);
        assert!(
            wait_until(WAIT, || read(page, view).contains(ready)
                && (view != "network-body-text" || body_shown(page) == "text")),
            "{want}: {view}: {} ({})",
            read(page, view),
            body_message(page)
        );
    }

    fn body_shown(page: &gtk4::Widget) -> String {
        named::<gtk4::Stack>(page, "network-body")
            .visible_child_name()
            .unwrap_or_default()
            .to_string()
    }

    fn body_message(page: &gtk4::Widget) -> String {
        named::<gtk4::Label>(page, "network-body-message")
            .text()
            .to_string()
    }

    /// DEV-05.3, DEV-05.4 and DEV-05.7: the details of each kind of
    /// request (headers, query and form, bodies with colors, a picture, a
    /// binary body, a large one and one over the limit, a redirect, a
    /// 404, timing), and *Copy as cURL* and HAR.
    #[gtk4::test]
    fn details_show_headers_parameters_bodies_and_timing() {
        let f = Fixture::new();
        let site = details_site();
        f.window.window.set_size_request(1400, 960);
        let view = f.active().view().unwrap();
        let page = open(&f, &view);
        f.load(&format!("{}/", site.base), "Details done");
        let wanted = [
            "/",
            "/pic.png",
            "/api",
            "/form",
            "/bin",
            "/large.json",
            "/huge",
            "/hop",
            "/missing",
            "/app.js",
        ];
        assert!(
            wait_until(WAIT, || {
                let rows = listed(&page);
                wanted.iter().all(|want| {
                    rows.iter()
                        .any(|row| path(row) == *want && row.status != Status::Pending)
                })
            }),
            "{:?}",
            listed(&page)
        );
        named::<gtk4::CheckButton>(&page, "network-details").set_active(true);
        let pages = named::<gtk4::Stack>(&page, "network-details-pages");

        // Headers and query of a fetch, and its JSON body formatted, with
        // the accent on keys and the success color on text.
        details_of(&page, "/api", "network-headers", "Sec-Fetch-Dest: empty");
        let headers = read(&page, "network-headers");
        assert!(headers.starts_with("General\nAddress: "), "{headers}");
        assert!(headers.contains("Method: GET\nStatus: 200\n"), "{headers}");
        assert!(headers.contains("\nResponse headers\n"), "{headers}");
        assert!(
            headers.contains("Content-Type: application/json"),
            "{headers}"
        );
        assert_eq!(
            tags_at(&page, "network-headers", "Request headers"),
            ["heading"]
        );
        assert!(read(&page, "network-payload").starts_with("Query string\nq: a b\nn: é\n"));
        details_of(&page, "/api", "network-body-text", "\"answer\": 42");
        assert_eq!(body_shown(&page), "text");
        assert_eq!(
            named::<gtk4::Label>(&page, "network-body-note").text(),
            "JSON shown formatted."
        );
        assert_eq!(tags_at(&page, "network-body-text", "\"answer\""), ["name"]);
        assert_eq!(tags_at(&page, "network-body-text", "\"a\""), ["text"]);
        let colors = |page: &gtk4::Widget| {
            let table = named::<gtk4::TextView>(page, "network-body-text")
                .buffer()
                .tag_table();
            ["name", "text"].map(|tag| table.lookup(tag).unwrap().foreground_rgba().unwrap())
        };
        let probes = |page: &gtk4::Widget| {
            ["accent", "success"]
                .map(|class| named::<gtk4::Label>(page, &format!("network-probe-{class}")).color())
        };
        assert_eq!(colors(&page), probes(&page));
        pages.set_visible_child_name("response");
        let split = named::<gtk4::Paned>(&page, "network-split");
        assert!(
            wait_until(WAIT, || {
                let list = split.start_child().unwrap();
                let details = split.end_child().unwrap();
                list.width() >= 300
                    && details.width() >= 300
                    && list.height() > 0
                    && details.height() > 0
            }),
            "the request list and response must both be visible"
        );
        screenshot("network-details-json-light");
        // The colors follow the dark style.
        let light = colors(&page);
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        assert!(
            wait_until(WAIT, || colors(&page) != light
                && colors(&page) == probes(&page)),
            "{:?} {:?}",
            colors(&page),
            probes(&page)
        );
        screenshot("network-details-json-dark");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);

        // Timing: the phases the page measured.
        details_of(&page, "/api", "network-timing", "Waiting for the server: ");
        assert!(read(&page, "network-timing").starts_with("Request\nStarted: "));

        // A form post: its fields, the secret header redacted.
        details_of(
            &page,
            "/form",
            "network-payload",
            "Form data\nuser: me\nnote: x&y\n",
        );
        assert!(read(&page, "network-headers").contains("Authorization: [redacted]"));

        // Copy as cURL, without and with the authorization.
        let curl = copy_with(&page, "copy-curl");
        assert!(
            curl.starts_with(&format!("curl '{}/form'", site.base)),
            "{curl}"
        );
        assert!(curl.contains("--data-raw 'user=me&note=x%26y'"), "{curl}");
        assert!(
            !curl.contains("t0ken") && !curl.contains("Authorization"),
            "{curl}"
        );
        let secret = copy_with(&page, "copy-curl-secrets");
        // The message does not print the command: it holds a credential.
        assert!(
            secret.contains("-H 'Authorization: Bearer t0ken'"),
            "the copied command lacks the authorization header"
        );
        assert_eq!(
            copy_with(&page, "copy-address"),
            format!("{}/form", site.base)
        );
        assert!(
            f.browser
                .toasts
                .borrow()
                .iter()
                .any(|toast| toast == "Copied as cURL"),
            "{:?}",
            f.browser.toasts.borrow()
        );
        // The menu says which copy leaves the secrets out.
        assert_eq!(
            menu(&page),
            [
                "Copy as cURL Without Cookies or Authorization",
                "Copy as cURL With Cookies and Authorization",
                "Copy Address",
                "Block Request Address",
            ]
        );

        // A picture is shown, with its size.
        select(&page, "/pic.png");
        assert!(
            wait_until(WAIT, || body_shown(&page) == "image"),
            "{}",
            body_message(&page)
        );
        let picture = named::<gtk4::Picture>(&page, "network-body-picture")
            .paintable()
            .unwrap();
        assert_eq!(
            (picture.intrinsic_width(), picture.intrinsic_height()),
            (3, 2)
        );
        assert!(
            named::<gtk4::Label>(&page, "network-body-caption")
                .text()
                .starts_with("3 × 2 pixels, "),
        );
        pages.set_visible_child_name("response");
        screenshot("network-details-image");

        // A binary body, a large one and one over the limit.
        select(&page, "/bin");
        assert!(
            wait_until(WAIT, || body_message(&page)
                .contains("not text (application/octet-stream)")),
            "{}",
            body_message(&page)
        );
        select(&page, "/huge");
        assert!(
            wait_until(WAIT, || body_message(&page)
                .contains("bitter-cli agent body")),
            "{}",
            body_message(&page)
        );
        let started = std::time::Instant::now();
        details_of(
            &page,
            "/large.json",
            "network-body-text",
            "\"name\": \"item 19999\"",
        );
        eprintln!(
            "A body of {} shown in {:?}",
            size(large_json().len() as u64),
            started.elapsed()
        );
        assert!(
            named::<gtk4::Label>(&page, "network-body-note")
                .text()
                .contains("Colors stop after the first")
        );

        // A redirect: the entry keeps the first address and says where it
        // ended; a 404 shows its body; JavaScript has colors.
        let hop = listed(&page)
            .into_iter()
            .find(|row| path(row) == "/hop")
            .unwrap();
        assert_eq!(hop.status, Status::Done(200));
        assert_eq!(hop.redirect, Some((302, format!("{}/api2", site.base))));
        details_of(
            &page,
            "/hop",
            "network-headers",
            &format!("Redirected: 302 to {}/api2", site.base),
        );
        details_of(&page, "/hop", "network-body-text", "\"hop\": true");
        details_of(&page, "/missing", "network-body-text", "nothing here");
        assert!(read(&page, "network-headers").contains("Status: 404"));
        details_of(&page, "/app.js", "network-body-text", "const a");
        assert_eq!(tags_at(&page, "network-body-text", "const"), ["name"]);
        assert_eq!(tags_at(&page, "network-body-text", "'x'"), ["text"]);
        assert_eq!(tags_at(&page, "network-body-text", "// note"), ["comment"]);

        // HAR: the panel's requests, secrets left out, with the body the
        // page sent and the redirect.
        let har: Value = serde_json::from_str(&copy_with(&page, "copy-har")).unwrap();
        let entries = har["log"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), listed(&page).len());
        let entry = |want: &str| {
            entries
                .iter()
                .find(|entry| entry["request"]["url"] == format!("{}{want}", site.base))
                .unwrap_or_else(|| panic!("no HAR entry of {want}"))
        };
        assert_eq!(
            entry("/form")["request"]["postData"]["text"],
            "user=me&note=x%26y"
        );
        assert!(
            entry("/form")["request"]["headers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|header| header["name"] == "Authorization" && header["value"] == "[redacted]")
        );
        assert_eq!(
            entry("/hop")["response"]["redirectURL"],
            format!("{}/api2", site.base)
        );
        // Hidden detail widgets also retain response data between selections.
        named::<gtk4::CheckButton>(&page, "network-details").set_active(false);
        super::super::clear_panel_data(&view);
        assert!(listed(&page).is_empty());
        assert!(read(&page, "network-body-text").is_empty());
        assert!(
            named::<gtk4::Picture>(&page, "network-body-picture")
                .paintable()
                .is_none()
        );
        assert!(
            named::<gtk4::Label>(&page, "network-body-caption")
                .text()
                .is_empty()
        );
        assert!(!read(&page, "network-headers").contains("/app.js"));
        close_panels(&view);
    }

    /// The colors of names and quoted text in the details are readable on
    /// the text view's background in the light and the dark style.
    #[gtk4::test]
    fn syntax_colors_are_readable_in_light_and_dark() {
        let _guard = crate::test_support::gtk_lock();
        if crate::test_support::skipped_on_wayland("contrast is measured on X11") {
            return;
        }
        let view = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        view.add_css_class("view");
        let labels = ["accent", "success"].map(|class| {
            let label = gtk4::Label::new(Some("\"name\": \"text\""));
            label.add_css_class("monospace");
            label.add_css_class(class);
            view.append(&label);
            label
        });
        let window = crate::contrast::in_window(&view);
        crate::contrast::assert_readable("network syntax colors", &view, &labels);
        window.destroy();
    }

    /// Runs `body` as an async function in the page and returns what it
    /// returns, as text.
    fn js(view: &TabView, body: &str) -> String {
        let outcome = Rc::new(RefCell::new(None));
        let slot = outcome.clone();
        view.web.call_async_javascript_function(
            body,
            None,
            None,
            None,
            gio::Cancellable::NONE,
            move |result| {
                slot.replace(Some(match result {
                    Ok(value) => value.to_str().to_string(),
                    Err(error) => format!("error: {}", error.message()),
                }));
            },
        );
        assert!(wait_until(WAIT, || outcome.borrow().is_some()), "{body}");
        outcome.take().unwrap()
    }

    /// DEV-05.5 and DEV-05.7: throttling, offline mode and a blocked
    /// address set from the panel are the window's, as automation's are;
    /// the panel shows limits automation set; nothing starts recording or
    /// automation.
    #[gtk4::test]
    fn the_panel_sets_the_window_network_conditions() {
        let f = Fixture::new();
        let site = details_site();
        f.window.window.set_size_request(1400, 960);
        let view = f.active().view().unwrap();
        let page = open(&f, &view);
        f.load(&format!("{}/slow", site.base), "Slow");

        // A throttling profile slows every connection down.
        let throttling = named::<gtk4::DropDown>(&page, "network-throttling");
        let slow = PROFILES
            .iter()
            .position(|(name, _, _)| *name == "Slow 3G")
            .unwrap();
        throttling.set_selected(slow as u32 + 1);
        assert_eq!(f.browser.throttling(), (400, 400));
        f.load(&format!("{}/slow", site.base), "Slow");
        let slowed = |page: &gtk4::Widget| {
            listed(page)
                .into_iter()
                .find(|row| path(row) == "/slow")
                .and_then(|row| row.duration_ms)
        };
        assert!(
            wait_until(WAIT, || slowed(&page).is_some()),
            "{:?}",
            listed(&page)
        );
        // The engine reports the start a moment after the connection
        // began to wait: 399 ms for 400 on an idle machine, down to 326 ms
        // on a busy one (2026-12-16). Unthrottled, the loopback answer
        // takes a few milliseconds, so half the delay proves the profile.
        assert!(slowed(&page).unwrap() >= 200, "{:?}", slowed(&page));
        screenshot("network-throttled");
        // Limits set elsewhere, as by automation, show as custom.
        f.browser.set_throttling(123, 0).unwrap();
        assert!(
            wait_until(WAIT, || throttling.selected() as usize
                == PROFILES.len() + 1),
            "{}",
            throttling.selected()
        );
        let names = throttling
            .model()
            .and_downcast::<gtk4::StringList>()
            .unwrap();
        assert_eq!(
            names.string(PROFILES.len() as u32 + 1).as_deref(),
            Some("Custom: 123 ms, 0 kbit/s")
        );
        throttling.set_selected(0);
        assert_eq!(f.browser.throttling(), (0, 0));
        assert!(wait_until(WAIT, || names.n_items() as usize == PROFILES.len() + 1));

        // Offline: requests fail and the page is told.
        let offline = named::<gtk4::CheckButton>(&page, "network-offline");
        let said = |toast: &str| {
            f.browser
                .toasts
                .borrow()
                .iter()
                .filter(|shown| *shown == toast)
                .count()
        };
        offline.set_active(true);
        // The filter is compiled when the toast says so.
        assert!(wait_until(WAIT, || said(
            "Every tab of this window is offline"
        ) == 1));
        assert!(f.browser.is_offline());
        assert_eq!(
            js(
                &view,
                "return await fetch('/api').then(() => 'ok', () => 'failed')"
            ),
            "failed"
        );
        assert_eq!(js(&view, "return String(navigator.onLine)"), "false");
        offline.set_active(false);
        assert!(wait_until(WAIT, || said(
            "Tabs of this window reach the network again"
        ) == 1));
        assert_eq!(
            js(
                &view,
                "return await fetch('/api').then(() => 'ok', () => 'failed')"
            ),
            "ok"
        );

        // Blocking a request's address from its menu.
        assert_eq!(
            js(
                &view,
                "return await fetch('/blocked.js').then((r) => String(r.status))"
            ),
            "200"
        );
        assert!(wait_until(WAIT, || paths(&page).contains(&"/blocked.js".to_owned())));
        select(&page, "/blocked.js");
        assert_eq!(menu(&page).last().unwrap(), "Block Request Address");
        assert!(page.activate_action("network.block", None).is_ok());
        let address = format!("{}/blocked.js", site.base);
        assert!(wait_until(WAIT, || said(
            "Requests to blocked.js are blocked"
        ) == 1));
        assert_eq!(f.browser.blocked_patterns(), std::slice::from_ref(&address));
        let unblock = named::<gtk4::Button>(&page, "network-unblock");
        assert!(wait_until(WAIT, || unblock.is_visible()
            && unblock.label().as_deref() == Some("1 blocked")));
        assert_eq!(menu(&page).last().unwrap(), "Unblock Request Address");
        // The engine reports a blocked request only after a redirect.
        assert_eq!(
            js(
                &view,
                "return await fetch('/redir').then(() => 'ok', () => 'failed')"
            ),
            "failed"
        );
        assert!(
            wait_until(WAIT, || listed(&page)
                .iter()
                .any(|row| path(row) == "/redir" && row.status == Status::Blocked)),
            "{:?}",
            listed(&page)
        );
        screenshot("network-conditions");
        unblock.emit_clicked();
        assert!(wait_until(WAIT, || said("No address is blocked") == 1
            && !unblock.is_visible()));
        assert!(f.browser.blocked_patterns().is_empty());
        assert_eq!(
            js(
                &view,
                "return await fetch('/redir').then((r) => String(r.status))"
            ),
            "200"
        );
        // None of this put the tab under automation.
        assert!(view.agent.get().is_none());
        close_panels(&view);
        assert!(!view.recording.get());
    }

    /// A page that registers a service worker, which answers `/from-sw`.
    const WORKER_PAGE: &str = r#"<!doctype html><title>Worker</title><script>
navigator.serviceWorker.register("/sw.js")
  .then(() => navigator.serviceWorker.ready)
  .then(() => { document.title = "Worker ready"; })
  .catch((error) => { document.title = "No worker: " + error; });
</script>"#;
    const WORKER: &str = r#"self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (event) => {
  const path = new URL(event.request.url).pathname;
  if (path === "/from-sw") {
    event.respondWith(new Response("from the worker", { headers: { "Content-Type": "text/plain" } }));
  } else if (path === "/through-sw") {
    // The worker fetches another address itself.
    event.respondWith(fetch("/api2"));
  }
});"#;

    /// DEV-05.7: what the engine reports of a service worker. Its script
    /// is listed; a request of the page the worker answers is listed as
    /// an ordinary request, with the worker's answer; the worker's own
    /// requests are not reported (WebKitGTK 2.54, 2026-12-16).
    #[gtk4::test]
    fn a_service_worker_and_what_the_engine_reports() {
        let f = Fixture::new();
        let site = details_site();
        f.window.window.set_size_request(1400, 960);
        let view = f.active().view().unwrap();
        let page = open(&f, &view);
        f.load(&format!("{}/worker", site.base), "Worker ready");
        assert_eq!(
            js(
                &view,
                "return await fetch('/from-sw').then((r) => r.text())"
            ),
            "from the worker"
        );
        // The worker answers with what it fetched itself.
        assert_eq!(
            js(
                &view,
                "return await fetch('/through-sw').then((r) => r.text())"
            ),
            r#"{"hop":true}"#
        );
        let row = |want: &str| listed(&page).into_iter().find(|row| path(row) == want);
        assert!(
            wait_until(WAIT, || row("/through-sw")
                .is_some_and(|row| row.status != Status::Pending)),
            "{:?}",
            paths(&page)
        );
        let script = row("/sw.js").expect("the worker's script");
        assert_eq!(
            (script.kind, script.status),
            (Kind::Script, Status::Done(200))
        );
        let answered = row("/from-sw").unwrap();
        assert_eq!(
            (answered.kind, answered.status),
            (Kind::Fetch, Status::Done(200))
        );
        assert_eq!(row("/through-sw").unwrap().mime, "application/json");
        assert!(row("/api2").is_none(), "{:?}", paths(&page));
        named::<gtk4::CheckButton>(&page, "network-details").set_active(true);
        details_of(&page, "/from-sw", "network-body-text", "from the worker");
        close_panels(&view);
    }
}
