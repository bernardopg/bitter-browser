//! The Network panel of Bitter DevTools (DEV-05.1, DEV-05.2 and DEV-05.6):
//! a tab's requests in a virtualized list, filters by type, status and
//! text, and a summary line.
//!
//! The panel reads the tab's recorder (ADR 0002) and never changes it.
//! *Clear*, and a navigation while *Preserve log* is off, hide what was
//! recorded so far from this panel only, so an automation client that
//! reads the same recorder still sees it.
use super::*;
use crate::webview::agent_log::Request;
use gtk4::glib::BoxedAnyObject;
use std::f64::consts::PI;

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
        let path = url::Url::parse(&request.url)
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
            Self::Pending => "Pending".into(),
            Self::Done(0) => "—".into(),
            Self::Done(code) => code.to_string(),
            Self::Failed => "Failed".into(),
            Self::Blocked => "Blocked".into(),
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
        }
    }

    /// When it ended, in milliseconds from the start of the recorder.
    fn end(&self) -> Option<u64> {
        self.duration_ms.map(|duration| self.started_ms + duration)
    }

    fn time(&self) -> String {
        match (self.duration_ms, self.status) {
            (Some(ms), _) => duration(ms),
            (None, Status::Pending) => "Pending".into(),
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
            Status::Done(0) => "done".to_owned(),
            Status::Done(code) => format!("status {code}"),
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
    let noun = if total == 1 { "request" } else { "requests" };
    let requests = if shown.len() == total {
        format!("{} {noun}", grouped(total))
    } else {
        format!("{} of {} {noun}", grouped(shown.len()), grouped(total))
    };
    let mut parts = vec![
        requests,
        format!(
            "{} transferred",
            size(shown.iter().map(|row| row.transferred).sum())
        ),
        format!("{} resources", size(shown.iter().map(|row| row.size).sum())),
    ];
    if let (Some(start), Some(end)) = (
        shown.iter().map(|row| row.started_ms).min(),
        shown.iter().filter_map(Row::end).max(),
    ) {
        parts.push(format!("loaded in {}", duration(end.saturating_sub(start))));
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

struct Network {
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
    details_view: gtk4::ScrolledWindow,
    details_text: gtk4::TextView,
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
        watch(&weak, object, fill);
    });
    let column = gtk4::ColumnViewColumn::new(Some(title), Some(factory));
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

    /// Brings the list up to date with the recorder.
    fn refresh(&self) {
        let (rows, total, lost) = self.rows();
        self.summary.set_text(&summary(&rows, total));
        self.dropped.set_visible(lost > 0);
        if lost > 0 {
            let lost = usize::try_from(lost).unwrap_or(usize::MAX);
            self.dropped_text.set_text(&format!(
                "{} older {} dropped. The panel keeps the newest {}.",
                grouped(lost),
                if lost == 1 { "request" } else { "requests" },
                crate::webview::agent_log::CAPACITY
            ));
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
                    format!("Nothing matches “{text}”.")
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

    /// *Details*: the headers and body of the selected request.
    fn show_details(&self) {
        let on = self.details.is_active();
        self.details_view.set_visible(on);
        if !on {
            return;
        }
        let Some(request) = self.selected() else {
            show(
                &self.details_text,
                "Select a request to see its headers and body.",
            );
            return;
        };
        let request = request.borrow();
        let row = Row::of(&request);
        let mut out = format!(
            "{} {}\n{} · {} · {} · {}\n",
            row.method,
            row.url,
            row.status.text(),
            if row.mime.is_empty() {
                row.kind.label()
            } else {
                &row.mime
            },
            size(row.size),
            row.time()
        );
        if let Some(error) = &row.error {
            let _ = writeln!(out, "{error}");
        }
        for (section, pairs) in [
            ("Request", &request.request_headers),
            ("Response", &request.response_headers),
        ] {
            let _ = writeln!(out, "\n{section}");
            for (name, value) in headers(pairs) {
                let _ = writeln!(out, "    {name}: {value}");
            }
        }
        if let Some(bytes) = &request.kept {
            let preview = std::str::from_utf8(bytes).map_or_else(|_| "[binary]".to_string(), clip);
            let _ = writeln!(out, "\nBody\n{preview}");
        }
        show(&self.details_text, &out);
    }

    /// The requests after the mark as HAR, for *Copy HAR*.
    fn har(&self) -> String {
        let rows: Vec<Value> = self
            .requests()
            .0
            .iter()
            .map(|entry| {
                let r = entry.borrow();
                json!({"id":r.id,"url":r.url,"method":r.method,"status":r.status,"mime":r.mime,"size":r.size,
                "started_ms":r.started_ms,"duration_ms":r.duration_ms,"error":r.error,
                "request_headers":headers(&r.request_headers),"response_headers":headers(&r.response_headers)})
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

/// The Network panel of a tab.
pub(super) fn panel(
    view: &Rc<TabView>,
    log: &Rc<AgentLog>,
    preserve: &gtk4::CheckButton,
) -> gtk4::Box {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let row = toolbar();
    let filter = gtk4::SearchEntry::builder()
        .placeholder_text("Filter by address, method or status")
        .hexpand(true)
        .build();
    filter.set_widget_name("network-filter");
    filter.update_property(&[gtk4::accessible::Property::Label("Filter requests")]);
    row.append(&filter);
    let mut types = vec!["All types"];
    types.extend(Kind::ALL.iter().map(|kind| kind.title()));
    let kinds = gtk4::DropDown::from_strings(&types);
    kinds.set_widget_name("network-type");
    kinds.set_tooltip_text(Some("Show requests of one type"));
    kinds.update_property(&[gtk4::accessible::Property::Label("Type")]);
    row.append(&kinds);
    let mut names = vec!["All statuses"];
    names.extend(CLASSES.iter().map(|(_, name)| *name));
    let statuses = gtk4::DropDown::from_strings(&names);
    statuses.set_widget_name("network-status");
    statuses.set_tooltip_text(Some("Show requests of one status"));
    statuses.update_property(&[gtk4::accessible::Property::Label("Status")]);
    row.append(&statuses);
    let details = gtk4::CheckButton::with_label("Details");
    details.set_widget_name("network-details");
    row.append(&details);
    let copy = icon_button("edit-copy-symbolic", "Copy");
    copy.set_widget_name("network-copy");
    row.append(&copy);
    let har = gtk4::Button::with_label("Copy HAR");
    har.add_css_class("flat");
    har.set_widget_name("network-har");
    row.append(&har);
    let clear = icon_button("edit-clear-all-symbolic", "Clear");
    clear.set_widget_name("network-clear");
    row.append(&clear);
    page.append(&scrolling(&row));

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
    list.update_property(&[gtk4::accessible::Property::Label("Requests")]);
    let scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&list)
        .build();
    let (details_view, details_text) = output();
    details_view.set_visible(false);
    let split = gtk4::Paned::builder()
        .orientation(gtk4::Orientation::Vertical)
        .start_child(&scroll)
        .end_child(&details_view)
        .resize_start_child(true)
        .shrink_end_child(false)
        .vexpand(true)
        .build();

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
        details_view,
        details_text,
        cells: RefCell::default(),
        bars: RefCell::default(),
        scale: Rc::new(Cell::new((0, 0))),
    });

    // The columns.
    let name = text_column(&network, "Name", &["monospace"], false, |row| {
        (
            row.url.clone(),
            match &row.error {
                Some(error) => format!("{}\n{error}", row.url),
                None => row.url.clone(),
            },
        )
    });
    name.set_expand(true);
    list.append_column(&name);
    list.append_column(&text_column(
        &network,
        "Method",
        &["monospace"],
        false,
        |row| (row.method.clone(), String::new()),
    ));
    list.append_column(&column(&network, "Status", || {
        let cell = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let icon = gtk4::Image::new();
        icon.set_pixel_size(16);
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
                    Status::Done(0) => Some("No HTTP status: the address is not an HTTP one."),
                    _ => None,
                });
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
        |row| {
            (
                size(row.size),
                format!(
                    "{} transferred, {} resource",
                    size(row.transferred),
                    size(row.size)
                ),
            )
        },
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
            .content_width(120)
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
    waterfall.set_fixed_width(160);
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
    details.connect_toggled(move |_| again());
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
    let weak = Rc::downgrade(&network);
    har.connect_clicked(move |button| {
        if let Some(network) = weak.upgrade() {
            button.clipboard().set_text(&network.har());
        }
    });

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

    // The list follows the recorder while it is on screen. The timer
    // holds the panel's state and ends with the page.
    let weak = page.downgrade();
    glib::timeout_add_local(Duration::from_millis(300), move || {
        let Some(page) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if page.is_mapped() {
            network.refresh();
        }
        glib::ControlFlow::Continue
    });
    page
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
        let details = below(&page, &|widget| widget.is::<gtk4::Paned>())
            .and_downcast::<gtk4::Paned>()
            .unwrap()
            .end_child()
            .unwrap();
        let text = below(&details, &|widget| widget.is::<gtk4::TextView>())
            .and_downcast::<gtk4::TextView>()
            .unwrap();
        let read = || {
            let buffer = text.buffer();
            buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), false)
                .to_string()
        };
        assert!(
            wait_until(WAIT, || details.is_visible()
                && read().contains("application/json")
                && read().contains("Sec-Fetch-Dest: empty")
                && read().contains("answer")),
            "{}",
            read()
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
}
