//! The Console panel of Bitter DevTools (DEV-04): the page's console
//! messages in a virtualized list, filters by level and text, *Clear*,
//! copy and save, and the input line that runs JavaScript in the page's
//! main world, with objects as an expandable tree.
//!
//! The panel reads the tab's recorder (`AgentLog::console`, ADR 0002) and
//! never changes it: an automation client reads the same recorder. The
//! panel keeps its place in the recorder by the numbers of its messages.
//! *Clear*, and a navigation without *Preserve log*, move the panel's mark
//! past what it holds, and the lines of the input line stay in the panel.
use super::panel_list::{RowList, copy_text, save_text, thousands, time_of_day};
use super::*;
use crate::webview::agent_log::{
    AgentLog, CAPACITY, ConsoleKind, ConsoleMessage, ConsoleStyle, clip,
};

/// The function that describes the input line's values and lists the
/// properties of its objects, in the page's main world.
const TREE: &str = include_str!("console_tree.js");

/// Levels, as bits of the level filter.
const ERRORS: u8 = 1;
const WARNINGS: u8 = 2;
const INFO: u8 = 4;
const LOGS: u8 = 8;
const DEBUG: u8 = 16;
const ALL_LEVELS: u8 = ERRORS | WARNINGS | INFO | LOGS | DEBUG;

/// The level filter's choices, in its menu's order.
const LEVELS: [(u8, &str); 5] = [
    (ERRORS, "Errors"),
    (WARNINGS, "Warnings"),
    (INFO, "Info"),
    (LOGS, "Logs"),
    (DEBUG, "Debug"),
];

/// The level of the input line's command and of its result.
const COMMAND: &str = "›";
const RESULT: &str = "‹";
/// The level of a property of an object, below the object's line.
const PROPERTY: &str = "property";
/// How far a property's line is indented per level of the tree, in pixels.
const INDENT: i32 = 16;
/// The most commands the input line's history keeps.
const HISTORY: usize = 100;

/// The filter bit of a level; 0 for the input line's lines, which every
/// level filter shows.
fn level_bit(level: &str) -> u8 {
    match level {
        "error" => ERRORS,
        "warn" | "warning" => WARNINGS,
        "info" => INFO,
        "debug" => DEBUG,
        COMMAND | RESULT | PROPERTY => 0,
        _ => LOGS,
    }
}

/// The level in words, for the tooltip and the accessible name.
pub(super) fn level_word(level: &str) -> &'static str {
    crate::i18n::tr(match level {
        "error" => "Error",
        "warn" | "warning" => "Warning",
        "info" => "Info",
        "debug" => "Debug",
        COMMAND => "Command",
        RESULT => "Result",
        PROPERTY => "Property",
        _ => "Log",
    })
}

/// The icon of a level and its style class (brand book, "Console
/// levels"); `log` and `debug` have none.
fn level_icon(level: &str) -> Option<(&'static str, &'static str)> {
    match level {
        "error" => Some(("dialog-error-symbolic", "error")),
        "warn" | "warning" => Some(("dialog-warning-symbolic", "warning")),
        "info" => Some(("dialog-information-symbolic", "accent")),
        COMMAND => Some(("go-next-symbolic", "dim-label")),
        RESULT => Some(("go-previous-symbolic", "dim-label")),
        _ => None,
    }
}

/// One row of the list: a message, or several equal messages in a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Line {
    pub level: String,
    pub text: String,
    pub source: String,
    /// How many equal messages in a row the line stands for.
    pub count: u64,
    /// When the newest of them was logged, in microseconds since 1970.
    pub time: i64,
    /// The numbers of the first and last of them in the recorder. A line
    /// of the input line has the number of the message that follows it.
    pub first: u64,
    pub last: u64,
    /// Whether the line shows its whole text, or the properties of its
    /// object below it.
    pub expanded: bool,
    /// How deep in an object's tree the line is: 0 for a message.
    pub depth: u8,
    /// The number of the line's object in the page (`console_tree.js`),
    /// when the line is an object whose properties can be listed.
    pub handle: Option<u64>,
    /// What tells the lines of the input line apart; 0 for a message.
    pub key: u64,
    pub kind: ConsoleKind,
    /// The numbers of the page's groups the line is in, outermost first.
    pub groups: Vec<u64>,
    /// How the page wants parts of the text to look.
    pub styles: Vec<ConsoleStyle>,
}

impl Line {
    fn new(number: u64, message: ConsoleMessage, time: i64) -> Self {
        Self {
            level: message.level,
            text: message.text,
            source: message.source,
            count: 1,
            time,
            first: number,
            last: number,
            // A table shows its rows, and a group what is in it, at once.
            expanded: matches!(
                message.kind,
                ConsoleKind::Table
                    | ConsoleKind::Group {
                        collapsed: false,
                        ..
                    }
            ),
            depth: 0,
            handle: None,
            key: 0,
            kind: message.kind,
            groups: message.groups,
            styles: message.styles,
        }
    }

    /// The number of the group the line is the title of.
    fn group(&self) -> Option<u64> {
        match self.kind {
            ConsoleKind::Group { id, .. } => Some(id),
            _ => None,
        }
    }

    /// Whether the line can show more: an object's properties, the
    /// messages of a group, or the rest of a text over several lines, such as an error's stack.
    pub fn expandable(&self) -> bool {
        self.handle.is_some() || self.group().is_some() || self.text.contains('\n')
    }

    /// Counts `message` in this line when it repeats the line's message
    /// right after it.
    fn absorb(&mut self, number: u64, message: &ConsoleMessage, time: i64) -> bool {
        if self.last + 1 != number
            || self.level != message.level
            || self.text != message.text
            || self.source != message.source
            || self.kind != message.kind
            || self.groups != message.groups
            || self.styles != message.styles
        {
            return false;
        }
        self.count += 1;
        self.last = number;
        self.time = time;
        true
    }

    /// The line as *Copy All* and *Save as Text* write it.
    pub fn written(&self) -> String {
        let mut out = format!(
            "{} [{}] {}{}{}",
            time_of_day(self.time),
            self.level,
            "  ".repeat(self.groups.len() + usize::from(self.depth)),
            // The columns of a table line up below each other.
            if self.kind == ConsoleKind::Table {
                "\n"
            } else {
                ""
            },
            self.text
        );
        if !self.source.is_empty() {
            out.push_str(&format!("  ({})", self.source));
        }
        if self.count > 1 {
            out.push_str(&format!("  ×{}", self.count));
        }
        out
    }
}

/// What the filter compares with: the level bits and the text, lower
/// case.
#[derive(Default)]
struct Filter {
    levels: Cell<u8>,
    text: RefCell<String>,
    /// The groups that are closed. A search looks into them too.
    closed: RefCell<HashSet<u64>>,
}

impl Filter {
    fn matches(&self, line: &Line) -> bool {
        let bit = level_bit(&line.level);
        if bit != 0 && self.levels.get() & bit == 0 {
            return false;
        }
        let text = self.text.borrow();
        if text.is_empty() {
            let closed = self.closed.borrow();
            return closed.is_empty() || !line.groups.iter().any(|group| closed.contains(group));
        }
        [&line.level, &line.text, &line.source]
            .iter()
            .any(|field| field.to_lowercase().contains(text.as_str()))
    }
}

/// The Console panel of one tab.
pub(super) struct Console {
    log: Rc<AgentLog>,
    pub list: RowList<Line>,
    filter: Rc<Filter>,
    /// The number of the first message the panel shows: *Clear* and a
    /// navigation without *Preserve log* move it.
    mark: Cell<u64>,
    /// The number of the next message to read from the recorder.
    next: Cell<u64>,
    /// The number of the oldest message the recorder held when last read.
    oldest: Cell<u64>,
    notice: gtk4::Box,
    notice_label: gtk4::Label,
    content: gtk4::Stack,
    unmatched: adw::StatusPage,
    /// The tab's page, where the input line runs its commands.
    web: glib::WeakRef<webkit6::WebView>,
    /// The key of the next line of the input line.
    keys: Cell<u64>,
    /// Whether the page holds objects the input line described.
    objects: Cell<bool>,
    /// Draws the page's colors again when the theme changes.
    theme: RefCell<Option<glib::SignalHandlerId>>,
}

impl Console {
    /// Reads the messages the recorder got since the last call.
    pub fn refresh(&self) {
        let recorder = &self.log.console;
        let from = self.next.get().max(self.mark.get());
        let (oldest, messages) = recorder.since(from);
        self.next.set(recorder.pushed());
        self.oldest.set(oldest);
        let follow = self.list.at_end();
        if !messages.is_empty() {
            let count = self.list.store.n_items();
            let mut tail = count.checked_sub(1).and_then(|last| self.list.get(last));
            let mut tail_grew = false;
            let mut added: Vec<Line> = Vec::new();
            for (number, message, time) in messages {
                let grouped = if let Some(line) = added.last_mut() {
                    line.absorb(number, &message, time)
                } else if let Some(line) = tail.as_mut() {
                    let grew = line.absorb(number, &message, time);
                    tail_grew |= grew;
                    grew
                } else {
                    false
                };
                if !grouped {
                    if let ConsoleKind::Group {
                        id,
                        collapsed: true,
                    } = message.kind
                    {
                        self.filter.closed.borrow_mut().insert(id);
                    }
                    added.push(Line::new(number, message, time));
                }
            }
            if tail_grew && let Some(line) = tail {
                self.list.replace(count - 1, line);
            }
            self.list.append(added);
            if follow {
                self.list.scroll_to_end();
            }
        }
        // Old lines go after the new ones came and the list moved to
        // them: the rows on screen then keep their lines, and the list
        // fills its rows once, not twice, when a flood replaces them all.
        self.trim(oldest);
        self.show_state();
    }

    /// Removes the lines of messages the recorder no longer holds.
    fn trim(&self, oldest: u64) {
        let mut gone = 0;
        let mut opened = false;
        while let Some(line) = self.list.get(gone).filter(|line| line.last < oldest) {
            // Without its title, nothing could open a closed group.
            if let Some(group) = line.group() {
                opened |= self.filter.closed.borrow_mut().remove(&group);
            }
            gone += 1;
        }
        if gone > 0 {
            self.list.store.splice(0, gone, &[] as &[glib::Object]);
        }
        if opened {
            self.list.refilter();
        }
        if let Some(mut line) = self.list.get(0)
            && line.first < oldest
        {
            line.count = line.last - oldest + 1;
            line.first = oldest;
            self.list.replace(0, line);
        }
    }

    /// Empties the panel, not the recorder: messages logged so far are no
    /// longer shown, and an automation client still reads them. The page
    /// forgets the objects the input line described.
    pub fn clear(&self) {
        let pushed = self.log.console.pushed();
        self.mark.set(pushed);
        self.next.set(pushed);
        self.filter.closed.borrow_mut().clear();
        self.list.store.remove_all();
        self.release();
        self.show_state();
    }

    /// Tells the page to forget the objects the input line described.
    fn release(&self) {
        if self.objects.replace(false)
            && let Some(web) = self.web.upgrade()
        {
            web.call_async_javascript_function(
                &format!("return ({TREE})(\"release\");"),
                None,
                None,
                None,
                gio::Cancellable::NONE,
                |_| {},
            );
        }
    }

    fn new_key(&self) -> u64 {
        let key = self.keys.get();
        self.keys.set(key + 1);
        key
    }

    /// A line of the input line, numbered as the message that follows it.
    fn input_line(&self, level: &str, text: &str, handle: Option<u64>) -> Line {
        let number = self.next.get();
        Line {
            level: level.into(),
            text: clip(text),
            source: String::new(),
            count: 1,
            time: glib::real_time(),
            first: number,
            last: number,
            expanded: false,
            depth: 0,
            handle,
            key: self.new_key(),
            kind: ConsoleKind::Message,
            groups: Vec::new(),
            styles: Vec::new(),
        }
    }

    /// Adds a line of the input line: in the panel only.
    fn add_input(&self, level: &str, text: &str, handle: Option<u64>) {
        // What the command logged comes before its result.
        self.refresh();
        if handle.is_some() {
            self.objects.set(true);
        }
        self.list.append(vec![self.input_line(level, text, handle)]);
        self.list.scroll_to_end();
        self.show_state();
    }

    /// Shows or hides more of the line at `index` of the list: the whole
    /// text, the messages of its group, or the properties of its object, which the page lists when
    /// the line opens.
    pub fn toggle(self: &Rc<Self>, index: u32) {
        let Some(mut line) = self.list.get(index) else {
            return;
        };
        line.expanded = !line.expanded;
        self.list.replace(index, line.clone());
        if let Some(group) = line.group() {
            let mut closed = self.filter.closed.borrow_mut();
            if line.expanded {
                closed.remove(&group);
            } else {
                closed.insert(group);
            }
            drop(closed);
            self.list.refilter();
            return;
        }
        let Some(handle) = line.handle else {
            return;
        };
        if !line.expanded {
            let mut end = index + 1;
            while self
                .list
                .get(end)
                .is_some_and(|child| child.depth > line.depth)
            {
                end += 1;
            }
            self.list
                .store
                .splice(index + 1, end - index - 1, &[] as &[glib::Object]);
            self.show_state();
            return;
        }
        let Some(web) = self.web.upgrade() else {
            return;
        };
        let panel = Rc::downgrade(self);
        web.call_async_javascript_function(
            &format!("return ({TREE})(\"expand\", {handle});"),
            None,
            None,
            None,
            gio::Cancellable::NONE,
            move |result| {
                if let Some(console) = panel.upgrade() {
                    let answer = result
                        .ok()
                        .and_then(|value| serde_json::from_str(value.to_str().as_str()).ok());
                    console.add_properties(line.key, answer);
                }
            },
        );
    }

    /// Puts the properties the page listed below the line with `key`,
    /// when it is still open.
    fn add_properties(&self, key: u64, answer: Option<serde_json::Value>) {
        let Some((index, parent)) = (0..self.list.store.n_items())
            .find_map(|index| Some((index, self.list.get(index)?)).filter(|(_, l)| l.key == key))
        else {
            return;
        };
        if !parent.expanded
            || self
                .list
                .get(index + 1)
                .is_some_and(|child| child.depth > parent.depth)
        {
            return;
        }
        let property = |text: String, handle: Option<u64>| Line {
            level: PROPERTY.into(),
            text: clip(&text),
            source: String::new(),
            count: 1,
            time: parent.time,
            first: parent.first,
            last: parent.last,
            expanded: false,
            depth: parent.depth.saturating_add(1),
            handle,
            key: self.new_key(),
            kind: ConsoleKind::Message,
            groups: Vec::new(),
            styles: Vec::new(),
        };
        let mut lines = Vec::new();
        match answer
            .as_ref()
            .and_then(|answer| answer["children"].as_array())
        {
            Some(children) => {
                for child in children {
                    let name = child["name"].as_str().unwrap_or("");
                    let text = child["text"].as_str().unwrap_or("");
                    lines.push(property(format!("{name}: {text}"), child["id"].as_u64()));
                }
                let more = answer.as_ref().and_then(|answer| answer["more"].as_u64());
                if let Some(more) = more.filter(|more| *more > 0) {
                    lines.push(property(
                        format!(
                            "… {}",
                            crate::i18n::tr("{count} more").replace("{count}", &thousands(more))
                        ),
                        None,
                    ));
                }
                if lines.is_empty() {
                    lines.push(property(crate::i18n::tr("No properties").into(), None));
                }
            }
            None => lines.push(property(
                crate::i18n::tr("The page no longer holds this object.").into(),
                None,
            )),
        }
        self.list.insert(index + 1, lines);
        self.show_state();
    }

    /// The lines the filter shows, as *Copy All* and *Save as Text* write
    /// them.
    pub fn written(&self) -> String {
        let mut out = String::new();
        for line in self.list.visible() {
            out.push_str(&line.written());
            out.push('\n');
        }
        out
    }

    /// How many messages after the mark the recorder dropped before the
    /// panel read them.
    pub fn dropped(&self) -> u64 {
        self.oldest
            .get()
            .saturating_sub(self.mark.get())
            .min(self.log.console.dropped())
    }

    /// Shows the list, the empty state or the state of a filter that hides
    /// every row, and the note about dropped messages.
    fn show_state(&self) {
        let dropped = self.dropped();
        self.notice.set_visible(dropped > 0);
        if dropped > 0 {
            self.notice_label.set_label(
                &crate::i18n::tr(if dropped == 1 {
                    "{count} older message dropped. The panel keeps the newest {limit}."
                } else {
                    "{count} older messages dropped. The panel keeps the newest {limit}."
                })
                .replace("{count}", &thousands(dropped))
                .replace("{limit}", &thousands(CAPACITY as u64)),
            );
        }
        let state = if self.list.store.n_items() == 0 {
            "empty"
        } else if self.list.filtered.n_items() == 0 {
            let text = self.filter.text.borrow();
            self.unmatched
                .set_description(Some(&glib::markup_escape_text(&if text.is_empty() {
                    crate::i18n::tr("No message has one of the chosen levels.").to_owned()
                } else {
                    crate::i18n::tr("Nothing matches “{text}”.").replace("{text}", &text)
                })));
            "unmatched"
        } else {
            "list"
        };
        self.content.set_visible_child_name(state);
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        if let Some(theme) = self.theme.take() {
            adw::StyleManager::default().disconnect(theme);
        }
        self.release();
    }
}

/// Where a message comes from, as a row has room for it: the file's name
/// with the line and column of `address:line:column`.
fn short_source(source: &str) -> String {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let mut address = source;
    let mut numbers = 0;
    while numbers < 2
        && let Some((rest, number)) = address.rsplit_once(':')
        && digits(number)
        // A port ends the host, not the file.
        && rest.split("://").nth(1).is_some_and(|rest| rest.contains('/'))
    {
        address = rest;
        numbers += 1;
    }
    let name = super::panels::file_name(address);
    let name = name.split('?').next().unwrap_or_default();
    format!("{name}{}", &source[address.len()..])
}

/// The widgets of a row, made once and filled for each line it shows: the
/// level's icon, the expander, the message, the repeat count and the
/// source. A click on the source opens Debug of `view`.
fn row_setup(item: &gtk4::ListItem, view: &Weak<TabView>) {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    row.add_css_class("devtools-row");
    let icon = gtk4::Image::builder()
        .pixel_size(12)
        .width_request(12)
        .valign(gtk4::Align::Start)
        .margin_top(3)
        .build();
    let expander = gtk4::Button::builder()
        .icon_name("pan-end-symbolic")
        .valign(gtk4::Align::Start)
        .margin_top(1)
        .build();
    expander.add_css_class("flat");
    expander.add_css_class("devtools-expander");
    // The expander toggles the row as Enter on it does.
    let shown = item.downgrade();
    expander.connect_clicked(move |button| {
        if let Some(item) = shown.upgrade()
            && let Some(list) = button
                .ancestor(gtk4::ListView::static_type())
                .and_downcast::<gtk4::ListView>()
        {
            list.emit_by_name::<()>("activate", &[&item.position()]);
        }
    });
    let message = gtk4::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .valign(gtk4::Align::Start)
        .selectable(false)
        .build();
    message.add_css_class("monospace");
    message.add_css_class("devtools-message");
    let count = gtk4::Label::builder().valign(gtk4::Align::Start).build();
    count.add_css_class("devtools-count");
    count.add_css_class("numeric");
    let source_text = gtk4::Label::builder()
        .xalign(1.0)
        .ellipsize(gtk4::pango::EllipsizeMode::Middle)
        .max_width_chars(28)
        .build();
    source_text.add_css_class("caption");
    let source = gtk4::Button::builder()
        .child(&source_text)
        .valign(gtk4::Align::Start)
        .build();
    source.add_css_class("flat");
    source.add_css_class("devtools-source");
    let tab = view.clone();
    let shown = item.downgrade();
    source.connect_clicked(move |_| {
        if let Some(view) = tab.upgrade()
            && let Some(panels) = view.panels.borrow().as_ref()
        {
            let line = shown.upgrade().and_then(|item| item.item());
            let source = line.map(|line| super::panel_list::row::<Line>(&line).source);
            super::panels::debug::open(&panels.stack, &source.unwrap_or_default());
        }
    });
    for widget in [
        icon.upcast_ref::<gtk4::Widget>(),
        expander.upcast_ref(),
        message.upcast_ref(),
        count.upcast_ref(),
        source.upcast_ref(),
    ] {
        row.append(widget);
    }
    item.set_child(Some(&row));
}

/// Fills a row with `line`.
fn row_bind(item: &gtk4::ListItem, line: &Line) {
    let Some(row) = item.child() else { return };
    let mut parts = Vec::new();
    let mut child = row.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        parts.push(widget);
    }
    let [icon, expander, message, count, source] = parts.as_slice() else {
        return;
    };
    let (Some(icon), Some(expander), Some(message), Some(count), Some(source)) = (
        icon.downcast_ref::<gtk4::Image>(),
        expander.downcast_ref::<gtk4::Button>(),
        message.downcast_ref::<gtk4::Label>(),
        count.downcast_ref::<gtk4::Label>(),
        source.downcast_ref::<gtk4::Button>(),
    ) else {
        return;
    };
    let Some(source_text) = source.child().and_downcast::<gtk4::Label>() else {
        return;
    };
    row.set_margin_start(INDENT * (i32::from(line.depth) + line.groups.len() as i32));
    let (name, class) = level_icon(&line.level).unzip();
    let colored = class.filter(|class| *class == "error" || *class == "warning");
    // Only what changes: a change of style class restyles the row.
    for (widget, wanted) in [
        (icon.upcast_ref::<gtk4::Widget>(), class),
        (message.upcast_ref(), colored),
    ] {
        for class in ["error", "warning", "accent", "dim-label"] {
            let has = widget.has_css_class(class);
            if wanted == Some(class) && !has {
                widget.add_css_class(class);
            } else if wanted != Some(class) && has {
                widget.remove_css_class(class);
            }
        }
    }
    if icon.icon_name().as_deref() != name {
        icon.set_icon_name(name);
    }
    // A property has no level: its slot goes, and the tree's indent shows
    // where it belongs. The expander takes the slot of a level without an
    // icon, so that what is in a group starts right of the group's title.
    let expandable = line.expandable();
    icon.set_visible(line.depth == 0 && (name.is_some() || !expandable));
    // A line of a tree keeps the expander's place when it has nothing to
    // show, so that the names of one object line up.
    expander.set_visible(expandable || line.depth > 0);
    expander.set_opacity(if expandable { 1.0 } else { 0.0 });
    expander.set_sensitive(expandable);
    expander.set_can_target(expandable);
    expander.set_can_focus(expandable);
    expander.update_state(&[gtk4::accessible::State::Hidden(!expandable)]);
    let (expander_icon, action) = if line.expanded {
        ("pan-down-symbolic", crate::i18n::tr("Collapse"))
    } else {
        ("pan-end-symbolic", crate::i18n::tr("Expand"))
    };
    if expander.icon_name().as_deref() != Some(expander_icon) {
        expander.set_icon_name(expander_icon);
    }
    expander.set_tooltip_text(Some(action));
    expander.update_property(&[gtk4::accessible::Property::Label(action)]);
    expander.update_state(&[gtk4::accessible::State::Expanded(Some(line.expanded))]);
    let word = level_word(&line.level);
    let first_line = line.text.lines().next().unwrap_or("");
    // An object's line keeps one line: its properties are the rows below.
    if line.expanded && line.handle.is_none() {
        message.set_label(&line.text);
        // A row of a table stays on one line, so that its columns line up.
        let table = line.kind == ConsoleKind::Table;
        message.set_wrap(!table);
        message.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        message.set_ellipsize(if table {
            gtk4::pango::EllipsizeMode::End
        } else {
            gtk4::pango::EllipsizeMode::None
        });
    } else {
        message.set_label(first_line);
        message.set_wrap(false);
        message.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    }
    message.set_attributes(attributes(line, adw::StyleManager::default().is_dark()).as_ref());
    message.set_tooltip_text(Some(&format!(
        "{} · {word}: {}",
        time_of_day(line.time),
        line.text
    )));
    count.set_visible(line.count > 1);
    count.set_label(&thousands(line.count));
    source.set_visible(!line.source.is_empty());
    source_text.set_label(&short_source(&line.source));
    source.set_tooltip_text(Some(&source_tip(&line.source)));
    source.update_property(&[gtk4::accessible::Property::Label(&source_tip(&line.source))]);
    let mut name = format!("{word}: {first_line}");
    if line.count > 1 {
        name.push_str(&format!(
            ", {}",
            crate::i18n::tr("{count} times").replace("{count}", &line.count.to_string())
        ));
    }
    if !line.source.is_empty() {
        name.push_str(&format!(", {}", line.source));
    }
    if line.expandable() {
        name.push_str(", ");
        name.push_str(crate::i18n::tr(if line.expanded {
            "expanded"
        } else {
            "collapsed"
        }));
    }
    item.set_accessible_label(&name);
}

/// The least contrast a page's color must have with what is behind it:
/// WCAG's for large text and parts of controls. The text keeps the panel's
/// color below that.
const LEAST_CONTRAST: f64 = 3.0;

/// The WCAG contrast of two opaque colors.
fn contrast(one: &gtk4::gdk::RGBA, other: &gtk4::gdk::RGBA) -> f64 {
    let luminance = |color: &gtk4::gdk::RGBA| {
        let part = |value: f32| {
            let value = f64::from(value);
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(color.red()) + 0.7152 * part(color.green()) + 0.0722 * part(color.blue())
    };
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// How a line's text looks beyond its level: what the page asked for with
/// `%c`, the title of a group and the column names of a table in bold.
fn attributes(line: &Line, dark: bool) -> Option<gtk4::pango::AttrList> {
    use gtk4::pango;
    let list = pango::AttrList::new();
    let mut any = false;
    let mut add = |mut attribute: pango::Attribute, from: usize, to: usize| {
        attribute.set_start_index(from as u32);
        attribute.set_end_index(to as u32);
        list.insert(attribute);
        any = true;
    };
    let bold = || pango::AttrInt::new_weight(pango::Weight::Bold).upcast();
    match line.kind {
        ConsoleKind::Message => {}
        ConsoleKind::Table => add(bold(), 0, line.text.find('\n').unwrap_or(line.text.len())),
        ConsoleKind::Group { .. } => add(bold(), 0, line.text.len()),
    }
    // Pango counts bytes, scripts UTF-16 units.
    let byte = |unit: usize| {
        let mut units = 0;
        line.text
            .char_indices()
            .find(|(_, letter)| {
                let here = units >= unit;
                units += letter.len_utf16();
                here
            })
            .map_or(line.text.len(), |(at, _)| at)
    };
    let opaque = |css: &str| {
        gtk4::gdk::RGBA::parse(css)
            .ok()
            .filter(|color| color.alpha() > 0.99)
    };
    let channel = |value: f32| (value * 65535.0) as u16;
    for style in &line.styles {
        let (from, to) = (byte(style.from), byte(style.to));
        if from >= to {
            continue;
        }
        let shade = if dark { 0.114 } else { 1.0 };
        let list_color = gtk4::gdk::RGBA::new(shade, shade, shade, 1.0);
        let text_shade = if dark { 1.0 } else { 0.0 };
        let text_color = gtk4::gdk::RGBA::new(text_shade, text_shade, text_shade, 1.0);
        let color = opaque(&style.color);
        let background = opaque(&style.background);
        // A pair the page chose counts as a pair; a color alone is read on
        // the list, and a background alone behind the list's text.
        let readable = contrast(
            &color.unwrap_or(text_color),
            &background.unwrap_or(list_color),
        ) >= LEAST_CONTRAST;
        if readable {
            if let Some(color) = color {
                let [r, g, b] = [color.red(), color.green(), color.blue()].map(channel);
                add(pango::AttrColor::new_foreground(r, g, b).upcast(), from, to);
            }
            if let Some(color) = background {
                let [r, g, b] = [color.red(), color.green(), color.blue()].map(channel);
                add(pango::AttrColor::new_background(r, g, b).upcast(), from, to);
            }
        }
        if style.bold {
            add(bold(), from, to);
        }
        if style.italic {
            add(
                pango::AttrInt::new_style(pango::Style::Italic).upcast(),
                from,
                to,
            );
        }
        if style.underline {
            add(
                pango::AttrInt::new_underline(pango::Underline::Single).upcast(),
                from,
                to,
            );
        }
        if style.strikethrough {
            add(pango::AttrInt::new_strikethrough(true).upcast(), from, to);
        }
    }
    any.then_some(list)
}

/// The tooltip of a source: what a click does, and what it cannot do.
fn source_tip(source: &str) -> String {
    format!(
        "{source}\n{}",
        crate::i18n::tr("Show matching messages in Debug")
    )
}

/// The menu of the level filter: one check button per level.
fn level_menu(filter: &Rc<Filter>, changed: impl Fn() + 'static) -> gtk4::MenuButton {
    let menu = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    let button = gtk4::MenuButton::builder()
        .label(crate::i18n::tr("All Levels"))
        .tooltip_text(crate::i18n::tr("Show messages of these levels"))
        .build();
    button.add_css_class("flat");
    let changed = Rc::new(changed);
    for (bit, label) in LEVELS {
        let check = gtk4::CheckButton::builder()
            .label(crate::i18n::tr(label))
            .active(filter.levels.get() & bit != 0)
            .build();
        let (filter, changed, shown) = (filter.clone(), changed.clone(), button.downgrade());
        check.connect_toggled(move |check| {
            let levels = if check.is_active() {
                filter.levels.get() | bit
            } else {
                filter.levels.get() & !bit
            };
            filter.levels.set(levels);
            if let Some(button) = shown.upgrade() {
                button.set_label(match levels {
                    ALL_LEVELS => crate::i18n::tr("All Levels"),
                    0 => crate::i18n::tr("No Levels"),
                    _ => crate::i18n::tr("Some Levels"),
                });
            }
            changed();
        });
        menu.append(&check);
    }
    let popover = gtk4::Popover::builder().child(&menu).build();
    button.set_popover(Some(&popover));
    button
}

/// The Console page of a tab's panels, and the panel. The panel lives as
/// long as the caller keeps it; the page only holds it weakly.
pub(super) fn console_panel(view: &Rc<TabView>, log: &Rc<AgentLog>) -> (gtk4::Box, Rc<Console>) {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let filter = Rc::new(Filter::default());
    filter.levels.set(ALL_LEVELS);
    let matching = filter.clone();
    let tab = Rc::downgrade(view);
    let list = RowList::new(
        "Console messages",
        move |item| row_setup(item, &tab),
        row_bind,
        move |line| matching.matches(line),
        |line: &Line| line.text.clone(),
        "Copy Message",
    );
    let row = super::panels::toolbar();
    let search = gtk4::SearchEntry::builder()
        .placeholder_text(crate::i18n::tr("Filter by message or source"))
        .hexpand(true)
        .build();
    crate::a11y::name(&search, crate::i18n::tr("Filter by message or source"));
    row.append(&search);

    let notice = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    notice.set_margin_start(12);
    notice.set_margin_end(12);
    notice.set_margin_top(4);
    notice.set_margin_bottom(4);
    let info = gtk4::Image::from_icon_name("dialog-information-symbolic");
    info.add_css_class("dim-label");
    notice.append(&info);
    let notice_label = gtk4::Label::builder().xalign(0.0).wrap(true).build();
    notice_label.add_css_class("caption");
    notice.append(&notice_label);
    notice.set_visible(false);

    let content = gtk4::Stack::new();
    content.set_widget_name("console-content");
    content.add_named(&list.scroll, Some("list"));
    let empty = super::panels::empty_state(
        "text-x-generic-symbolic",
        "No messages",
        "Messages this page logs from now on appear here. Reload the page to see what it logs while loading.",
    );
    let web = view.web.downgrade();
    super::panels::empty_action(&empty, "Reload").connect_clicked(move |_| {
        if let Some(web) = web.upgrade() {
            web.reload();
        }
    });
    content.add_named(&empty, Some("empty"));
    let unmatched = super::panels::empty_state("edit-find-symbolic", "No matches", "");
    content.add_named(&unmatched, Some("unmatched"));
    content.set_visible_child_name("empty");

    let pushed = log.console.pushed();
    let console = Rc::new(Console {
        log: log.clone(),
        list,
        filter: filter.clone(),
        // What the recorder holds already is shown: a tab under
        // automation records before its panel opens.
        mark: Cell::new(0),
        next: Cell::new(0),
        oldest: Cell::new(pushed),
        notice: notice.clone(),
        notice_label,
        content: content.clone(),
        unmatched: unmatched.clone(),
        web: view.web.downgrade(),
        keys: Cell::new(1),
        objects: Cell::new(false),
        theme: RefCell::default(),
    });
    let weak = Rc::downgrade(&console);
    let theme = adw::StyleManager::default().connect_dark_notify(move |_| {
        if let Some(console) = weak.upgrade() {
            for index in 0..console.list.store.n_items() {
                if let Some(line) = console.list.get(index)
                    && !line.styles.is_empty()
                {
                    console.list.replace(index, line);
                }
            }
        }
    });
    console.theme.replace(Some(theme));

    // The filter.
    let weak = Rc::downgrade(&console);
    let refilter = move || {
        if let Some(console) = weak.upgrade() {
            console.list.refilter();
            console.show_state();
        }
    };
    let text_changed = refilter.clone();
    let words = filter.clone();
    search.connect_search_changed(move |search| {
        words.text.replace(search.text().to_lowercase());
        text_changed();
    });
    let levels = level_menu(&filter, refilter.clone());
    row.append(&levels);
    let clearing = search.downgrade();
    let menu = levels.downgrade();
    super::panels::empty_action(&unmatched, "Clear Filter").connect_clicked(move |_| {
        if let Some(search) = clearing.upgrade() {
            search.set_text("");
        }
        if let Some(menu) = menu.upgrade() {
            reset_levels(&menu);
        }
    });

    // Copy all, save, clear.
    let copy = super::panels::icon_button("edit-copy-symbolic", "Copy All");
    copy.set_widget_name("console-copy-all");
    let weak = Rc::downgrade(&console);
    copy.connect_clicked(move |button| {
        if let Some(console) = weak.upgrade() {
            copy_text(button, &console.written());
        }
    });
    row.append(&copy);
    let save = super::panels::icon_button("document-save-symbolic", "Save as Text…");
    save.set_widget_name("console-save");
    let weak = Rc::downgrade(&console);
    save.connect_clicked(move |button| {
        if let Some(console) = weak.upgrade() {
            save_text(
                button,
                "console.txt",
                console.written(),
                |result| match result {
                    Ok(_path) => tracing::info!("Console saved"),
                    Err(_error) => tracing::warn!("Could not save the console"),
                },
            );
        }
    });
    row.append(&save);
    let clear = super::panels::icon_button("edit-clear-all-symbolic", "Clear");
    clear.set_widget_name("console-clear");
    let weak = Rc::downgrade(&console);
    clear.connect_clicked(move |_| {
        if let Some(console) = weak.upgrade() {
            console.clear();
        }
    });
    row.append(&clear);

    // A line shows its whole text, or its object's properties, when
    // activated (Enter, double click, its expander).
    let weak = Rc::downgrade(&console);
    console.list.view.connect_activate(move |_, position| {
        if let Some(console) = weak.upgrade()
            && let Some((index, line)) = console.list.shown(position)
            && line.expandable()
        {
            console.toggle(index);
            console.list.selection.set_selected(position);
        }
    });

    page.append(&super::panels::scrolling(&row));
    page.append(&notice);
    page.append(&content);
    page.append(&input_line(&console));

    // The panel reads the recorder while it is on screen.
    let weak = page.downgrade();
    let reading = Rc::downgrade(&console);
    glib::timeout_add_local(Duration::from_millis(300), move || {
        let (Some(page), Some(console)) = (weak.upgrade(), reading.upgrade()) else {
            return glib::ControlFlow::Break;
        };
        if page.is_mapped() {
            console.refresh();
        }
        glib::ControlFlow::Continue
    });
    console.refresh();
    (page, console)
}

/// Turns every level of the level filter on.
fn reset_levels(menu: &gtk4::MenuButton) {
    let mut child = menu
        .popover()
        .and_then(|popover| popover.child())
        .and_then(|list| list.first_child());
    while let Some(widget) = child {
        if let Some(check) = widget.downcast_ref::<gtk4::CheckButton>() {
            check.set_active(true);
        }
        child = widget.next_sibling();
    }
}

/// The commands the input line ran, newest last, and where Up and Down
/// are in them.
#[derive(Default)]
struct History {
    items: VecDeque<String>,
    /// How many commands back the input line shows: 0 for the text the
    /// person was writing.
    back: usize,
    /// The text the person was writing before going back.
    draft: String,
}

impl History {
    /// Remembers a command that ran, and goes back to an empty draft.
    fn push(&mut self, code: &str) {
        if self.items.back().map(String::as_str) != Some(code) {
            if self.items.len() >= HISTORY {
                self.items.pop_front();
            }
            self.items.push_back(code.to_owned());
        }
        self.back = 0;
        self.draft.clear();
    }

    /// The text to show one command older or newer than the one shown,
    /// which is `current`; `None` past either end.
    fn step(&mut self, older: bool, current: &str) -> Option<String> {
        if older {
            if self.back >= self.items.len() {
                return None;
            }
            if self.back == 0 {
                self.draft = current.to_owned();
            }
            self.back += 1;
        } else {
            if self.back == 0 {
                return None;
            }
            self.back -= 1;
        }
        Some(if self.back == 0 {
            self.draft.clone()
        } else {
            self.items[self.items.len() - self.back].clone()
        })
    }
}

/// The input line: Enter runs its text in the page's main world,
/// Shift+Enter starts a new line, and Up in its first line and Down in its
/// last go through the commands it ran. Its commands and results go into
/// the panel, never into the recorder an automation client reads.
fn input_line(console: &Rc<Console>) -> gtk4::Box {
    let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    line.add_css_class("devtools-prompt");
    line.set_margin_start(6);
    line.set_margin_end(6);
    line.set_margin_top(6);
    line.set_margin_bottom(6);
    let prompt = gtk4::Image::builder()
        .icon_name("go-next-symbolic")
        .pixel_size(16)
        .valign(gtk4::Align::Start)
        .margin_top(2)
        .build();
    prompt.add_css_class("accent");
    line.append(&prompt);
    let input = gtk4::TextView::builder()
        .monospace(true)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .accepts_tab(false)
        .hexpand(true)
        .tooltip_text(crate::i18n::tr(
            "Enter runs the JavaScript in this tab. Shift+Enter starts a new line. \
             Up and Down go through earlier commands.",
        ))
        .build();
    input.set_widget_name("console-input");
    input.add_css_class("monospace");
    input.add_css_class("devtools-input");
    input.update_property(&[gtk4::accessible::Property::Label("JavaScript")]);
    // Up to about eight lines, then it scrolls to the cursor. A scroll bar
    // would make even one line as tall as the bar.
    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::External)
        .propagate_natural_height(true)
        .max_content_height(160)
        .hexpand(true)
        .child(&input)
        .build();
    line.append(&scroll);

    let history = Rc::new(RefCell::new(History::default()));
    let keys = gtk4::EventControllerKey::new();
    // Before the text view puts a new line in for Enter.
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let panel = Rc::downgrade(console);
    keys.connect_key_pressed(move |controller, key, _, state| {
        let Some(input) = controller.widget().and_downcast::<gtk4::TextView>() else {
            return glib::Propagation::Proceed;
        };
        let buffer = input.buffer();
        let text = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string();
        match key {
            gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter | gtk4::gdk::Key::ISO_Enter
                if !state.contains(gtk4::gdk::ModifierType::SHIFT_MASK) =>
            {
                if !text.trim().is_empty() {
                    history.borrow_mut().push(&text);
                    buffer.set_text("");
                    if let Some(console) = panel.upgrade() {
                        run(&console, text);
                    }
                }
                glib::Propagation::Stop
            }
            gtk4::gdk::Key::Up | gtk4::gdk::Key::Down => {
                let older = key == gtk4::gdk::Key::Up;
                let row = buffer.iter_at_mark(&buffer.get_insert()).line();
                let edge = if older { 0 } else { buffer.line_count() - 1 };
                if row != edge {
                    return glib::Propagation::Proceed;
                }
                if let Some(shown) = history.borrow_mut().step(older, &text) {
                    buffer.set_text(&shown);
                    buffer.place_cursor(&buffer.end_iter());
                }
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    input.add_controller(keys);
    line
}

/// The script world that tells an expression from other code.
const CHECK_WORLD: &str = "bitter-console-check";

/// Compiles a command as an expression, without running it, and says
/// whether it is one: `expression`, `script`, or `unknown` when the page's
/// content security policy forbids compiling. A command that does not
/// compile must never be sent to the page as a function: the page would get
/// an error event for it.
const CHECK: &str = r#"try {
  const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
  new AsyncFunction("return (\n" + code + "\n);");
  return "expression";
} catch (error) {
  return error instanceof SyntaxError ? "script" : "unknown";
}"#;

/// Runs a command of the input line in the page's main world. An
/// expression runs as the body of a function, so its value, an object
/// included, stays in the page for the tree; anything else, such as
/// `let x = 1` or several statements, runs as a script of the page.
fn run(console: &Rc<Console>, code: String) {
    console.add_input(COMMAND, &code, None);
    let Some(web) = console.web.upgrade() else {
        return;
    };
    let expression = code
        .trim_end_matches(|c: char| c == ';' || c.is_whitespace())
        .to_owned();
    let arguments = glib::VariantDict::new(None);
    arguments.insert("code", expression.as_str());
    let panel = Rc::downgrade(console);
    let page = web.downgrade();
    web.call_async_javascript_function(
        CHECK,
        Some(&arguments.end()),
        Some(CHECK_WORLD),
        None,
        gio::Cancellable::NONE,
        move |result| {
            let (Some(console), Some(web)) = (panel.upgrade(), page.upgrade()) else {
                return;
            };
            if result.is_ok_and(|kind| kind.to_str() == "expression") {
                run_expression(&console, &web, &expression);
            } else {
                run_script(&console, &web, &code);
            }
        },
    );
}

/// Runs an expression as the body of a function in the page's main world
/// and keeps its value there, for the tree.
fn run_expression(console: &Rc<Console>, web: &webkit6::WebView, expression: &str) {
    let body = format!(
        "let __bitterValue, __bitterThrown = false;\n\
         try {{\n__bitterValue = (\n{expression}\n);\n}} catch (error) {{\n\
         __bitterValue = error;\n__bitterThrown = true;\n}}\n\
         return ({TREE})(\"run\", __bitterValue, __bitterThrown);"
    );
    let panel = Rc::downgrade(console);
    web.call_async_javascript_function(
        &body,
        None,
        None,
        None,
        gio::Cancellable::NONE,
        move |result| {
            let Some(console) = panel.upgrade() else {
                return;
            };
            match result {
                Ok(value) => {
                    let answer: serde_json::Value =
                        serde_json::from_str(value.to_str().as_str()).unwrap_or_default();
                    if let Some(thrown) = answer.get("thrown") {
                        let mut text =
                            format!("Uncaught {}", thrown["text"].as_str().unwrap_or(""));
                        let stack = thrown["stack"].as_str().unwrap_or("").trim_end();
                        if !stack.is_empty() {
                            text.push('\n');
                            text.push_str(stack);
                        }
                        console.add_input("error", &text, None);
                    } else {
                        let value = &answer["value"];
                        console.add_input(
                            RESULT,
                            value["text"].as_str().unwrap_or("undefined"),
                            value["id"].as_u64(),
                        );
                    }
                }
                Err(error) => console.add_input("error", error.message(), None),
            }
        },
    );
}

/// Runs a command as a script of the page, whose declarations last for
/// the next commands. Its value comes back as a copy: text, no tree.
fn run_script(console: &Rc<Console>, web: &webkit6::WebView, code: &str) {
    let panel = Rc::downgrade(console);
    web.evaluate_javascript(code, None, None, gio::Cancellable::NONE, move |result| {
        let Some(console) = panel.upgrade() else {
            return;
        };
        let (level, text) = match result {
            Ok(value) if value.is_undefined() => (RESULT, "undefined".to_owned()),
            Ok(value) if value.is_string() => (
                RESULT,
                serde_json::to_string(value.to_str().as_str()).unwrap_or_default(),
            ),
            Ok(value) if value.is_object() => (
                RESULT,
                value
                    .to_json(2)
                    .unwrap_or_else(|| value.to_str())
                    .to_string(),
            ),
            Ok(value) => (RESULT, value.to_str().to_string()),
            Err(error) => ("error", error.message().to_owned()),
        };
        console.add_input(level, &text, None);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(level: &str, text: &str) -> ConsoleMessage {
        ConsoleMessage {
            level: level.into(),
            text: text.into(),
            source: "https://example.test/app.js:3:7".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_source_is_short_in_its_row() {
        for (source, short) in [
            ("https://site.test/js/app.js?v=3:12:7", "app.js:12:7"),
            ("https://site.test/:5964:54528", "site.test:5964:54528"),
            ("http://127.0.0.1:8080/a.js:3:1", "a.js:3:1"),
            ("http://127.0.0.1:8080/", "127.0.0.1:8080"),
            ("https://site.test/app.js:9", "app.js:9"),
            ("", ""),
        ] {
            assert_eq!(short_source(source), short, "{source}");
        }
    }

    /// Sites style their messages with `%c` and place values with `%s`.
    #[gtk4::test]
    fn a_message_places_its_values_and_leaves_its_styles_out() {
        let f = Fixture::new();
        let site = Server::start(|_| {
            page(
                "Format",
                &[],
                r#"<script>
                console.log("%cStop!%c now", "color: red; font-size: 40px", "");
                console.log("%s has %d items, %f%% %o", "Cart", "3.9", 1.5, {a: 1}, "rest");
                console.log("100%", 5);
                console.log("%s and %s", "one");
                console.log("alone %c");
                console.log(1, "%s", 2);
                </script>"#,
            )
        });
        f.load(&site.base, "Format");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let console = console_of(&view);
        view.web.reload();
        assert!(wait_until(WAIT, || texts(&console).len() == 6));
        assert_eq!(
            texts(&console),
            [
                "Stop! now",
                r#"Cart has 3 items, 1.5% {"a":1} rest"#,
                "100% 5",
                "one and %s",
                "alone %c",
                "1 %s 2",
            ]
        );
    }

    /// DEV-08.8: groups fold, a table has columns, a failed assertion is an
    /// error, `%c` colors its part of the text, and counters and timers
    /// are listed.
    #[gtk4::test]
    fn groups_tables_assertions_and_styles_are_shown() {
        let f = Fixture::new();
        f.window.window.set_size_request(1200, 900);
        let site = Server::start(|head| {
            let script = if head.starts_with("GET /blank ") {
                ""
            } else {
                r#"
                console.group("Cart of %s", "Ann");
                console.log("three items");
                console.groupCollapsed("Prices");
                console.log("one price");
                console.groupEnd();
                console.warn("slow");
                console.groupEnd();
                console.log("outside");
                console.table([{ name: "Ann", age: 31 }, { name: "Bartholomew", city: "Recife" }]);
                console.table([{ name: "Ann", age: 31 }], ["age"]);
                console.table(["x", [1, 2]]);
                console.table(new Map([["k", 1]]));
                console.table("plain");
                console.assert(1 === 1, "never");
                console.assert(false, "%d left", 3);
                console.assert(false);
                console.log("%cé Stop!%c now", "color: #fff; background: red; font-weight: bold", "color: #fefefe");
                console.count(); console.count("a"); console.count();
                console.time("t"); console.timeEnd("t"); console.timeEnd("t");
                function outer() { console.trace("here"); }
                outer();
                console.dir({ a: 1 });
                "#
            };
            page("Groups", &[], &format!("<script>{script}</script>"))
        });
        f.load(&format!("{}/blank", site.base), "Groups");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let console = console_of(&view);
        view.web.load_uri(&site.base);
        assert!(
            wait_until(WAIT, || texts(&console).last().map(String::as_str)
                == Some(r#"{"a":1}"#)),
            "{:?}",
            texts(&console)
        );
        let shown = texts(&console);
        assert_eq!(
            shown[..13],
            [
                "Cart of Ann",
                "three items",
                "Prices",
                "slow",
                "outside",
                "(index)  name         age  city\n0        Ann          31\n1        Bartholomew       Recife",
                "(index)  age\n0        31",
                "(index)  0  1  Value\n0              x\n1        1  2",
                "(index)  Key  Value\n0        k    1",
                "plain",
                "Assertion failed: 3 left",
                "Assertion failed",
                "é Stop! now",
            ]
        );
        assert_eq!(shown[13..16], ["default: 1", "a: 1", "default: 2"]);
        assert!(
            shown[16].starts_with("t: ") && shown[16].ends_with(" ms"),
            "{shown:?}"
        );
        assert!(shown[17].starts_with("here\nouter@"), "{shown:?}");
        assert_eq!(shown.len(), 19, "{shown:?}");
        let lines = console.list.visible();
        assert_eq!(
            lines[..5]
                .iter()
                .map(|line| (line.groups.len(), line.expanded, line.expandable()))
                .collect::<Vec<_>>(),
            [
                (0, true, true),
                (1, false, false),
                (1, false, true),
                (1, false, false),
                (0, false, false)
            ]
        );
        assert_eq!(lines[10].level, "error");
        assert!(
            lines.iter().all(|line| line.source.starts_with(&site.base)),
            "{lines:?}"
        );
        assert!(lines[5].written().contains("[log] \n(index)"));

        // The rows: a group's messages are indented below its title, and a
        // table shows every row.
        assert!(wait_until(WAIT, || drawn(&console).len() >= 13));
        let row = |text: &str| row_starting(&console, text);
        assert_eq!(row("Cart of Ann").margin_start(), 0);
        assert_eq!(row("slow").margin_start(), INDENT);
        assert!(message_of(&row("(index)  name")).label().contains("Recife"));
        console
            .list
            .view
            .scroll_to(0, gtk4::ListScrollFlags::NONE, None);
        screenshot("console-groups-light");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        screenshot("console-groups-dark");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);

        // Opening the closed group shows its message; closing the outer one
        // hides all it holds. A search finds what a closed group hides.
        expander_of(&row("Prices")).emit_clicked();
        assert!(wait_until(WAIT, || texts(&console)[3] == "one price"));
        assert!(wait_until(WAIT, || drawn(&console).iter().any(|row| {
            message_of(row).label() == "one price" && row.margin_start() == 2 * INDENT
        })));
        expander_of(&row("Cart of Ann")).emit_clicked();
        assert!(wait_until(WAIT, || texts(&console)[1] == "outside"));
        let search: gtk4::SearchEntry = first(&page_of(&view));
        search.set_text("price");
        assert!(wait_until(WAIT, || texts(&console) == ["Prices", "one price"]));
        search.set_text("");
        assert!(wait_until(WAIT, || texts(&console)
            .get(1)
            .map(String::as_str)
            == Some("outside")));
        console.clear();
        assert!(console.filter.closed.borrow().is_empty());
        super::super::panels::close_panels(&view);
    }

    #[gtk4::test]
    fn a_style_of_the_page_is_used_where_it_can_be_read() {
        let style = |color: &str, background: &str| ConsoleStyle {
            from: 1,
            to: 3,
            color: color.into(),
            background: background.into(),
            ..Default::default()
        };
        let drawn = |style: ConsoleStyle, dark: bool| {
            let mut line = Line::new(0, message("log", "é😀b"), 0);
            line.styles = vec![style];
            attributes(&line, dark).map(|list| list.to_str().to_string())
        };
        // The part is one letter of two UTF-16 units and four bytes.
        assert_eq!(
            drawn(style("red", ""), false).unwrap(),
            "2 6 foreground #ffff00000000"
        );
        // White text needs its dark background, or a dark theme.
        assert_eq!(drawn(style("white", ""), false), None);
        assert!(drawn(style("white", ""), true).is_some());
        assert!(
            drawn(style("white", "black"), false)
                .unwrap()
                .contains("background")
        );
        // Yellow behind white text cannot be read; nor what is no color.
        assert_eq!(drawn(style("", "yellow"), true), None);
        assert_eq!(drawn(style("url(x)", "var(--a)"), false), None);
        let mut bold = style("", "");
        bold.bold = true;
        bold.to = 900;
        assert_eq!(drawn(bold, false).unwrap(), "2 7 weight bold");
    }

    #[test]
    fn equal_messages_in_a_row_make_one_line() {
        let mut line = Line::new(4, message("warn", "slow"), 10);
        assert!(line.absorb(5, &message("warn", "slow"), 20));
        assert!(
            !line.absorb(7, &message("warn", "slow"), 30),
            "not in a row"
        );
        assert!(
            !line.absorb(6, &message("log", "slow"), 30),
            "another level"
        );
        assert!(
            !line.absorb(6, &message("warn", "fast"), 30),
            "another text"
        );
        assert_eq!(
            (line.count, line.first, line.last, line.time),
            (2, 4, 5, 20)
        );
        assert!(
            line.written()
                .ends_with("[warn] slow  (https://example.test/app.js:3:7)  ×2")
        );
    }

    #[test]
    fn the_level_filter_keeps_the_input_lines() {
        let filter = Filter::default();
        filter.levels.set(ERRORS | WARNINGS);
        let line = |level: &str| Line::new(0, message(level, "text"), 0);
        let shown: Vec<_> = [
            "error", "warn", "info", "log", "debug", COMMAND, RESULT, PROPERTY,
        ]
        .into_iter()
        .filter(|level| filter.matches(&line(level)))
        .collect();
        assert_eq!(shown, ["error", "warn", COMMAND, RESULT, PROPERTY]);
        filter.levels.set(ALL_LEVELS);
        filter.text.replace("app.js".into());
        assert!(filter.matches(&line("log")), "the source matches");
        filter.text.replace("nothing".into());
        assert!(!filter.matches(&line("log")));
    }

    #[test]
    fn the_history_goes_back_and_returns_to_the_draft() {
        let mut history = History::default();
        assert_eq!(history.step(true, "draft"), None, "nothing ran yet");
        history.push("first");
        history.push("second");
        history.push("second");
        assert_eq!(history.items, ["first", "second"], "no repeat in a row");
        assert_eq!(history.step(false, "draft"), None);
        assert_eq!(history.step(true, "draft").as_deref(), Some("second"));
        assert_eq!(history.step(true, "second").as_deref(), Some("first"));
        assert_eq!(history.step(true, "first"), None, "the oldest");
        assert_eq!(history.step(false, "first").as_deref(), Some("second"));
        assert_eq!(history.step(false, "second").as_deref(), Some("draft"));
        for number in 0..HISTORY + 5 {
            history.push(&number.to_string());
        }
        assert_eq!(history.items.len(), HISTORY);
        assert_eq!(history.items[0], "5");
    }

    #[test]
    fn a_tree_line_is_written_indented() {
        let mut line = Line::new(0, message("log", "name: 1"), 0);
        line.level = PROPERTY.into();
        line.depth = 2;
        line.source.clear();
        assert!(
            line.written().ends_with("[property]     name: 1"),
            "{}",
            line.written()
        );
        assert!(!line.expandable());
        line.handle = Some(3);
        assert!(line.expandable());
        let stack = Line::new(0, message("error", "Uncaught Error\nf@x.js:1:2"), 0);
        assert!(stack.expandable(), "a stack");
    }

    // Browser tests: the real window on a temporary profile, with pages
    // served on a loopback address.
    use super::super::browser_tests::{Fixture, WAIT};
    use super::super::panel_list::SAVE_TO;
    use crate::test_support::{Server, page, wait_until};

    /// A page that logs every level, a message over two lines, a message
    /// three times in a row, an error no script catches and a promise
    /// rejected with no handler, both from a function, for their stacks.
    const EVERY_LEVEL: &str = r#"<script>
        console.log("plain log");
        console.info("some info");
        console.warn("a warning");
        console.error("an error");
        console.debug("debugging");
        console.log("first line\nsecond line");
        for (let i = 0; i < 3; i++) console.log("repeated");
        </script><script>
        function explode() { throw new Error("boom"); }
        explode();
        </script><script>
        function refuse() { return Promise.reject(new Error("refused")); }
        refuse();
        </script>"#;

    fn site() -> Server {
        Server::start(|head| {
            if head.starts_with("GET /next ") {
                page("Next", &[], "<script>console.log('next page')</script>")
            } else if head.starts_with("GET /flood ") {
                page(
                    "Flood",
                    &[],
                    "<script>for (let i = 0; i < 10000; i++) console.log(`message ${i}`);</script>",
                )
            } else if head.starts_with("GET /blank ") {
                page("Blank", &[], "<p>blank</p>")
            } else if head.starts_with("GET /strict ") {
                // No script of the page may compile code at run time.
                page(
                    "Strict",
                    &["Content-Security-Policy: script-src 'self'"],
                    "<p>strict</p>",
                )
            } else {
                page("Console", &[], EVERY_LEVEL)
            }
        })
    }

    /// The Console of a tab's open panels.
    fn console_of(view: &TabView) -> Rc<Console> {
        view.panels.borrow().as_ref().unwrap().keep[0]
            .clone()
            .downcast::<Console>()
            .unwrap()
    }

    /// The Console's page.
    fn page_of(view: &TabView) -> gtk4::Widget {
        let panels = view.panels.borrow();
        panels
            .as_ref()
            .unwrap()
            .stack
            .child_by_name("console")
            .unwrap()
    }

    /// Every widget below `widget`, depth first.
    fn below(widget: &gtk4::Widget) -> Vec<gtk4::Widget> {
        let mut found = Vec::new();
        let mut child = widget.first_child();
        while let Some(current) = child {
            found.push(current.clone());
            found.extend(below(&current));
            child = current.next_sibling();
        }
        found
    }

    /// The widget below `widget` named `name`.
    fn named<T: IsA<gtk4::Widget>>(widget: &gtk4::Widget, name: &str) -> T {
        below(widget)
            .into_iter()
            .find(|found| found.widget_name() == name)
            .and_then(|found| found.downcast().ok())
            .unwrap_or_else(|| panic!("no widget named {name}"))
    }

    /// The first widget of type `T` below `widget`.
    fn first<T: IsA<gtk4::Widget>>(widget: &gtk4::Widget) -> T {
        below(widget)
            .into_iter()
            .find_map(|found| found.downcast().ok())
            .unwrap()
    }

    /// The text of the lines the Console shows.
    fn texts(console: &Console) -> Vec<String> {
        console
            .list
            .visible()
            .into_iter()
            .map(|line| line.text)
            .collect()
    }

    /// The rows the list drew, as widgets.
    fn drawn(console: &Console) -> Vec<gtk4::Widget> {
        below(console.list.view.upcast_ref())
            .into_iter()
            .filter(|widget| widget.has_css_class("devtools-row"))
            .collect()
    }

    /// The message label of a drawn row.
    fn message_of(row: &gtk4::Widget) -> gtk4::Label {
        below(row)
            .into_iter()
            .find(|widget| widget.has_css_class("devtools-message"))
            .and_downcast()
            .unwrap()
    }

    /// The source button and the expander of a drawn row.
    fn source_of(row: &gtk4::Widget) -> gtk4::Button {
        below(row)
            .into_iter()
            .find(|widget| widget.has_css_class("devtools-source"))
            .and_downcast()
            .unwrap()
    }

    fn expander_of(row: &gtk4::Widget) -> gtk4::Button {
        below(row)
            .into_iter()
            .find(|widget| widget.has_css_class("devtools-expander"))
            .and_downcast()
            .unwrap()
    }

    /// The drawn row whose message starts with `text`.
    fn row_starting(console: &Console, text: &str) -> gtk4::Widget {
        let mut found = None;
        assert!(
            wait_until(WAIT, || {
                found = drawn(console)
                    .into_iter()
                    .find(|row| message_of(row).label().starts_with(text));
                found.is_some()
            }),
            "no row {text}"
        );
        found.unwrap()
    }

    /// The input line of the Console's page.
    fn input_of(page: &gtk4::Widget) -> gtk4::TextView {
        named(page, "console-input")
    }

    /// Presses `key` in the input line, as the person would; whether the
    /// input line handled it.
    fn press(input: &gtk4::TextView, key: gtk4::gdk::Key, state: gtk4::gdk::ModifierType) -> bool {
        let keys = input
            .observe_controllers()
            .into_iter()
            .filter_map(|c| c.ok()?.downcast::<gtk4::EventControllerKey>().ok())
            .find(|keys| keys.propagation_phase() == gtk4::PropagationPhase::Capture)
            .unwrap();
        keys.emit_by_name::<bool>(
            "key-pressed",
            &[&glib::translate::IntoGlib::into_glib(key), &0u32, &state],
        )
    }

    fn input_text(input: &gtk4::TextView) -> String {
        let buffer = input.buffer();
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string()
    }

    /// Runs `code` from the input line and waits for its result or error.
    fn run_line(console: &Console, input: &gtk4::TextView, code: &str) -> Line {
        let before = console.list.store.n_items();
        input.buffer().set_text(code);
        assert!(press(
            input,
            gtk4::gdk::Key::Return,
            gtk4::gdk::ModifierType::empty()
        ));
        assert_eq!(input_text(input), "");
        let answer = || {
            (before..console.list.store.n_items())
                .filter_map(|index| console.list.get(index))
                .find(|line| {
                    line.depth == 0
                        && line.key != 0
                        && (line.level == RESULT || line.level == "error")
                })
        };
        assert!(
            wait_until(WAIT, || answer().is_some()),
            "no answer to {code}"
        );
        answer().unwrap()
    }

    /// The lines below the line with `key` in the tree, as text.
    fn properties(console: &Console, key: u64) -> Vec<String> {
        let all: Vec<Line> = (0..console.list.store.n_items())
            .filter_map(|index| console.list.get(index))
            .collect();
        let Some(at) = all.iter().position(|line| line.key == key) else {
            return Vec::new();
        };
        all[at + 1..]
            .iter()
            .take_while(|line| line.depth > all[at].depth)
            .filter(|line| line.depth == all[at].depth + 1)
            .map(|line| line.text.clone())
            .collect()
    }

    /// Opens or closes the line with `key`, as Enter on it does.
    fn toggle_line(console: &Rc<Console>, key: u64) {
        let index = (0..console.list.store.n_items())
            .find(|index| console.list.get(*index).is_some_and(|line| line.key == key))
            .unwrap();
        console.toggle(index);
    }

    fn clipboard(widget: &impl IsA<gtk4::Widget>) -> String {
        let copied = Rc::new(RefCell::new(None));
        let reply = copied.clone();
        widget
            .as_ref()
            .clipboard()
            .read_text_async(gio::Cancellable::NONE, move |text| {
                reply.replace(Some(
                    text.ok()
                        .flatten()
                        .map(|t| t.to_string())
                        .unwrap_or_default(),
                ));
            });
        assert!(wait_until(WAIT, || copied.borrow().is_some()));
        copied.take().unwrap()
    }

    fn set_clipboard(widget: &impl IsA<gtk4::Widget>, text: &str) {
        copy_text(widget, text);
        assert!(wait_until(WAIT, || clipboard(widget) == text));
    }

    /// The level filter's check buttons, in the menu's order.
    fn level_checks(page: &gtk4::Widget) -> Vec<gtk4::CheckButton> {
        let menu: gtk4::MenuButton = first(page);
        below(&menu.popover().unwrap().child().unwrap())
            .into_iter()
            .filter_map(|widget| widget.downcast().ok())
            .collect()
    }

    fn screenshot(label: &str) {
        thread_local! {
            static STYLED: Cell<bool> = const { Cell::new(false) };
        }
        if let Ok(folder) = std::env::var("BITTER_PANEL_SHOTS") {
            // The browser's own style sheet, which tests leave out.
            if !STYLED.replace(true) {
                crate::style::load();
            }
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

    /// DEV-04.1 and the *Preserve log* of DEV-04.2: every level with its
    /// icon, source and time, repeats on one line, a long message that
    /// expands, what a page logged before the panel opened, and the log
    /// across a navigation.
    #[gtk4::test]
    fn the_console_lists_every_level_and_preserves_the_log() {
        let f = Fixture::new();
        f.window.window.set_size_request(1200, 900);
        let site = site();
        // Logged before the panel opened: not kept (ADR 0002).
        f.load(&site.base, "Console");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let console = console_of(&view);
        let page = page_of(&view);
        let content: gtk4::Stack = named(&page, "console-content");
        console.refresh();
        assert!(texts(&console).is_empty());
        assert_eq!(content.visible_child_name().as_deref(), Some("empty"));
        // A reload shows them.
        view.web.reload();
        assert!(
            wait_until(WAIT, || texts(&console)
                .iter()
                .any(|text| text.contains("refused"))),
            "{:?}",
            texts(&console)
        );
        assert_eq!(content.visible_child_name().as_deref(), Some("list"));
        let lines = console.list.visible();
        let levels: Vec<_> = lines.iter().map(|line| line.level.as_str()).collect();
        assert_eq!(
            levels,
            [
                "log", "info", "warn", "error", "debug", "log", "log", "error", "error"
            ],
            "{lines:?}"
        );
        let repeated = &lines[6];
        assert_eq!((repeated.text.as_str(), repeated.count), ("repeated", 3));
        assert!(lines.iter().all(|line| time_of_day(line.time).len() == 12));
        // Sources are the page's address with line and column.
        assert!(
            lines[..7]
                .iter()
                .all(|line| line.source.starts_with(&site.base) && line.source.contains(':')),
            "{lines:?}"
        );
        assert!(lines[7].text.contains("Uncaught Error: boom"));
        assert!(lines[8].text.starts_with("Unhandled rejection: refused"));

        // The drawn rows: icon and color per level, the repeat count.
        assert!(wait_until(WAIT, || drawn(&console).len() >= lines.len()));
        let rows = drawn(&console);
        let icon = |row: &gtk4::Widget| {
            row.first_child()
                .and_downcast::<gtk4::Image>()
                .unwrap()
                .icon_name()
                .map(|name| name.to_string())
        };
        let row_of = |text: &str| {
            rows.iter()
                .find(|row| message_of(row).label() == text)
                .unwrap_or_else(|| panic!("no row {text}"))
                .clone()
        };
        let error = row_of("an error");
        assert_eq!(icon(&error).as_deref(), Some("dialog-error-symbolic"));
        assert!(message_of(&error).has_css_class("error"));
        let warning = row_of("a warning");
        assert_eq!(icon(&warning).as_deref(), Some("dialog-warning-symbolic"));
        assert!(message_of(&warning).has_css_class("warning"));
        assert_eq!(
            icon(&row_of("some info")).as_deref(),
            Some("dialog-information-symbolic")
        );
        assert_eq!(icon(&row_of("plain log")), None);
        let count = message_of(&row_of("repeated"))
            .next_sibling()
            .and_downcast::<gtk4::Label>()
            .unwrap();
        assert!(count.is_visible());
        assert_eq!(count.label(), "3");
        // A message over two lines shows its first, and all of it when
        // activated.
        let long = row_of("first line");
        assert!(
            message_of(&long)
                .tooltip_text()
                .is_some_and(|tip| tip.contains("second line"))
        );
        let position = console
            .list
            .visible()
            .iter()
            .position(|line| line.text.starts_with("first line"))
            .unwrap() as u32;
        console
            .list
            .view
            .emit_by_name::<()>("activate", &[&position]);
        assert!(wait_until(WAIT, || {
            drawn(&console)
                .iter()
                .any(|row| message_of(row).label() == "first line\nsecond line")
        }));
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            // Room for every line in the screenshots.
            view.dock.set_position(view.dock.height() / 3);
            console
                .list
                .view
                .scroll_to(0, gtk4::ListScrollFlags::NONE, None);
        }
        screenshot("console-light");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        screenshot("console-dark");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);

        // Preserve log keeps the old page's messages across a navigation.
        let frame = view.panels.borrow().as_ref().unwrap().frame.clone();
        let preserve = below(frame.upcast_ref())
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk4::CheckButton>().ok())
            .find(|check| check.label().as_deref() == Some("Preserve log"))
            .unwrap();
        preserve.set_active(true);
        f.load(&format!("{}/next", site.base), "Next");
        assert!(wait_until(WAIT, || texts(&console).contains(&"next page".into())));
        assert!(texts(&console).contains(&"plain log".into()));
        // Without it, a navigation starts the list again.
        preserve.set_active(false);
        f.load(&format!("{}/blank", site.base), "Blank");
        console.refresh();
        assert!(texts(&console).is_empty(), "{:?}", texts(&console));
        assert_eq!(content.visible_child_name().as_deref(), Some("empty"));
        super::super::panels::close_panels(&view);
    }

    /// DEV-04.2 and DEV-04.5 on a tab under automation: the filters,
    /// *Clear*, the input line, copying a row and every row, and saving
    /// as text never change what the automation client reads.
    #[gtk4::test]
    fn clear_filters_copy_and_save_leave_the_recorder_alone() {
        let f = Fixture::new();
        let site = site();
        f.load(&format!("{}/blank", site.base), "Blank");
        let view = f.active().view().unwrap();
        // What `bitter-cli agent console` reads.
        let recorder = f.browser.agent_watch(&view);
        f.load(&site.base, "Console");
        // The rejection is the last message the page logs.
        assert!(wait_until(WAIT, || recorder
            .console
            .list(false)
            .0
            .iter()
            .any(|m| m.text.starts_with("Unhandled rejection"))));
        let recorded = || recorder.console.list(false).0;
        // The panel of an automated tab shows what the recorder holds.
        f.browser.command("diagnostics");
        let console = console_of(&view);
        let page = page_of(&view);
        let content: gtk4::Stack = named(&page, "console-content");
        assert!(wait_until(WAIT, || texts(&console)
            .iter()
            .any(|text| text.starts_with("Unhandled rejection"))));

        // The level filter.
        let checks = level_checks(&page);
        let labels: Vec<_> = checks
            .iter()
            .map(|c| c.label().unwrap().to_string())
            .collect();
        assert_eq!(labels, ["Errors", "Warnings", "Info", "Logs", "Debug"]);
        for check in &checks[1..] {
            check.set_active(false);
        }
        let errors = texts(&console);
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert!(errors[0] == "an error" && errors[1].starts_with("Uncaught Error: boom"));
        assert!(errors[2].starts_with("Unhandled rejection: refused"));
        let menu: gtk4::MenuButton = first(&page);
        assert_eq!(menu.label().as_deref(), Some("Some Levels"));
        // The text filter, which also matches sources.
        let search: gtk4::SearchEntry = first(&page);
        search.set_text("warning");
        assert!(wait_until(WAIT, || content.visible_child_name().as_deref()
            == Some("unmatched")));
        let unmatched = content
            .child_by_name("unmatched")
            .and_downcast::<adw::StatusPage>()
            .unwrap();
        assert_eq!(
            unmatched.description().as_deref(),
            Some("Nothing matches “warning”.")
        );
        // Clear Filter turns every level on again and empties the text.
        unmatched
            .child()
            .and_downcast::<gtk4::Button>()
            .unwrap()
            .emit_clicked();
        assert!(wait_until(WAIT, || texts(&console).len() == 9));
        assert!(checks.iter().all(gtk4::CheckButton::is_active));
        assert_eq!(menu.label().as_deref(), Some("All Levels"));
        search.set_text("app");
        assert!(wait_until(WAIT, || texts(&console).len() < 9));
        search.set_text(":");
        assert!(
            wait_until(WAIT, || texts(&console).len() == 9),
            "sources match"
        );
        search.set_text("");
        assert!(wait_until(WAIT, || texts(&console).len() == 9));

        // The input line writes into the panel only.
        let input = input_of(&page);
        let result = run_line(&console, &input, "console.info('from the line'); 6 * 7");
        assert_eq!(result.text, "42");
        let tail: Vec<_> = console
            .list
            .visible()
            .iter()
            .rev()
            .take(3)
            .map(|line| (line.level.clone(), line.text.clone()))
            .collect();
        assert_eq!(
            tail,
            [
                (RESULT.to_owned(), "42".to_owned()),
                ("info".to_owned(), "from the line".to_owned()),
                (
                    COMMAND.to_owned(),
                    "console.info('from the line'); 6 * 7".to_owned()
                ),
            ]
        );
        assert!(
            recorded()
                .iter()
                .all(|m| m.level != COMMAND && m.level != RESULT && m.level != PROPERTY),
            "{:?}",
            recorded()
        );

        // Copy a message: Ctrl+C on the selected row.
        let position = console
            .list
            .visible()
            .iter()
            .position(|line| line.text == "an error")
            .unwrap() as u32;
        console.list.selection.set_selected(position);
        set_clipboard(&page, "");
        let keys = console
            .list
            .view
            .observe_controllers()
            .into_iter()
            .filter_map(|c| c.ok()?.downcast::<gtk4::EventControllerKey>().ok())
            .next()
            .unwrap();
        let handled = keys.emit_by_name::<bool>(
            "key-pressed",
            &[
                &glib::translate::IntoGlib::into_glib(gtk4::gdk::Key::c),
                &0u32,
                &gtk4::gdk::ModifierType::CONTROL_MASK,
            ],
        );
        assert!(handled);
        assert_eq!(clipboard(&page), "an error");
        // And from the row's menu.
        set_clipboard(&page, "");
        assert!(wait_until(WAIT, || !drawn(&console).is_empty()));
        let row = drawn(&console)
            .into_iter()
            .find(|row| message_of(row).label() == "a warning")
            .unwrap();
        let click = row
            .observe_controllers()
            .into_iter()
            .filter_map(|c| c.ok()?.downcast::<gtk4::GestureClick>().ok())
            .next()
            .unwrap();
        click.emit_by_name::<()>("pressed", &[&1i32, &4.0f64, &4.0f64]);
        let popover = below(&row)
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk4::Popover>().ok())
            .unwrap();
        let item: gtk4::Button = first(popover.upcast_ref());
        assert_eq!(item.label().as_deref(), Some("Copy Message"));
        item.emit_clicked();
        assert_eq!(clipboard(&page), "a warning");
        assert_eq!(
            console
                .list
                .selection
                .selected_item()
                .map(|item| super::super::panel_list::row::<Line>(&item).text),
            Some("a warning".into())
        );

        // Copy all and save: the rows the filter shows.
        checks[3].set_active(false);
        let written = console.written();
        assert!(written.contains("[error] an error"), "{written}");
        assert!(!written.contains("plain log"), "{written}");
        // One entry per row, an error's stack on the lines after it.
        let rows: String = console
            .list
            .visible()
            .iter()
            .map(|line| format!("{}\n", line.written()))
            .collect();
        assert_eq!(written, rows);
        assert!(written.contains("\nexplode@"), "{written}");
        named::<gtk4::Button>(&page, "console-copy-all").emit_clicked();
        assert_eq!(clipboard(&page), written);
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("console.txt");
        SAVE_TO.with(|chosen| chosen.replace(Some(file.clone())));
        named::<gtk4::Button>(&page, "console-save").emit_clicked();
        SAVE_TO.with(|chosen| chosen.replace(None));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
        checks[3].set_active(true);

        // Clear empties the panel, not the recorder, which holds what the
        // page logged, also from the input line's command.
        let before = recorded();
        assert!(before.iter().any(|m| m.text == "from the line"));
        named::<gtk4::Button>(&page, "console-clear").emit_clicked();
        assert!(texts(&console).is_empty());
        assert_eq!(content.visible_child_name().as_deref(), Some("empty"));
        assert_eq!(recorded(), before);
        assert_eq!(f.browser.agent_watch(&view).console.list(false).0, before);
        view.web.evaluate_javascript(
            "console.log('after clear')",
            None,
            None,
            gio::Cancellable::NONE,
            |_| {},
        );
        assert!(wait_until(WAIT, || texts(&console) == ["after clear"]));
        assert_eq!(recorded().len(), before.len() + 1);
        super::super::panels::close_panels(&view);
    }

    /// Runs `code` in the page's main world and returns its value as text.
    fn evaluate(view: &TabView, code: &str) -> String {
        let out = Rc::new(RefCell::new(None));
        let reply = out.clone();
        view.web
            .evaluate_javascript(code, None, None, gio::Cancellable::NONE, move |result| {
                reply.replace(Some(result.map_or_else(
                    |error| error.to_string(),
                    |value| value.to_str().to_string(),
                )));
            });
        assert!(wait_until(WAIT, || out.borrow().is_some()));
        out.take().unwrap()
    }

    /// DEV-04.3: the input line runs expressions and scripts in the
    /// page's main world, over several lines and with a history, shows
    /// values as text and objects as a tree whose properties the page
    /// lists when a line opens, and writes into the panel only.
    #[gtk4::test]
    fn the_input_line_runs_commands_and_shows_objects_as_a_tree() {
        let f = Fixture::new();
        f.window.window.set_size_request(1200, 900);
        let site = site();
        f.load(&format!("{}/blank", site.base), "Blank");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let console = console_of(&view);
        let page = page_of(&view);
        let input = input_of(&page);
        let none = gtk4::gdk::ModifierType::empty();

        // Expressions: their value as text, strings quoted, `await` allowed.
        assert_eq!(run_line(&console, &input, "6 * 7").text, "42");
        assert_eq!(
            run_line(&console, &input, "'bit' + 'ter';").text,
            "\"bitter\""
        );
        assert_eq!(run_line(&console, &input, "undefined").text, "undefined");
        assert_eq!(
            run_line(&console, &input, "await Promise.resolve(5)").text,
            "5"
        );
        // A declaration runs as a script of the page and lasts.
        assert_eq!(
            run_line(&console, &input, "let answer = 41").text,
            "undefined"
        );
        assert_eq!(run_line(&console, &input, "answer + 1").text, "42");
        // Shift+Enter is left to the text view, which starts a new line;
        // Enter runs every line.
        input.buffer().set_text("answer");
        assert!(!press(
            &input,
            gtk4::gdk::Key::Return,
            gtk4::gdk::ModifierType::SHIFT_MASK
        ));
        assert_eq!(input_text(&input), "answer", "nothing ran");
        let several = "const twice = (n) => n * 2;\ntwice(answer)";
        assert_eq!(run_line(&console, &input, several).text, "82");
        let command = console
            .list
            .visible()
            .into_iter()
            .rev()
            .find(|line| line.level == COMMAND)
            .unwrap();
        assert_eq!(command.text, several);
        assert!(command.expandable());

        // The history: Up in the first line goes back, Down in the last
        // comes forward, back to the draft.
        let buffer = input.buffer();
        buffer.set_text("draft");
        assert!(press(&input, gtk4::gdk::Key::Up, none));
        assert_eq!(input_text(&input), several);
        assert!(
            !press(&input, gtk4::gdk::Key::Up, none),
            "the cursor is in the last line: Up moves it"
        );
        buffer.place_cursor(&buffer.start_iter());
        assert!(press(&input, gtk4::gdk::Key::Up, none));
        assert_eq!(input_text(&input), "answer + 1");
        assert!(press(&input, gtk4::gdk::Key::Down, none));
        assert_eq!(input_text(&input), several);
        assert!(press(&input, gtk4::gdk::Key::Down, none));
        assert_eq!(input_text(&input), "draft");

        // What a command throws is an error with its stack.
        let thrown = run_line(
            &console,
            &input,
            "(function fail() { throw new TypeError('oops'); })()",
        );
        assert_eq!(thrown.level, "error");
        assert!(
            thrown.text.starts_with("Uncaught TypeError: oops\n") && thrown.text.contains("fail"),
            "{}",
            thrown.text
        );

        // An object is a tree: the page lists its properties when its line
        // opens, and those that are objects open too.
        let object = run_line(
            &console,
            &input,
            "({ name: 'bitter', list: [1, 2], nested: { deep: true } })",
        );
        assert_eq!(
            object.text,
            r#"{name: "bitter", list: Array(2), nested: Object}"#
        );
        assert!(object.handle.is_some());
        let row = row_starting(&console, "{name:");
        let expander = expander_of(&row);
        assert!(expander.is_visible());
        assert_eq!(expander.icon_name().as_deref(), Some("pan-end-symbolic"));
        // The expander opens the line, as Enter on it does.
        expander.emit_clicked();
        assert!(wait_until(WAIT, || !properties(&console, object.key).is_empty()));
        assert_eq!(
            properties(&console, object.key),
            [
                "name: \"bitter\"",
                "list: Array(2) [1, 2]",
                "nested: {deep: true}",
                "[[Prototype]]: Object",
            ]
        );
        assert_eq!(
            expander_of(&row_starting(&console, "{name:"))
                .icon_name()
                .as_deref(),
            Some("pan-down-symbolic")
        );
        let nested = console
            .list
            .visible()
            .into_iter()
            .find(|line| line.text.starts_with("nested:"))
            .unwrap();
        assert_eq!(nested.depth, 1);
        toggle_line(&console, nested.key);
        assert!(wait_until(WAIT, || properties(&console, nested.key)
            == ["deep: true", "[[Prototype]]: Object"]));
        let child = row_starting(&console, "deep: true");
        assert_eq!(child.margin_start(), 2 * INDENT);
        // A DOM node lists the getters of its kind, read on the node.
        let body = run_line(&console, &input, "document.body");
        assert_eq!(body.text, "<body>");
        toggle_line(&console, body.key);
        assert!(wait_until(WAIT, || properties(&console, body.key)
            .contains(&"tagName: \"BODY\"".to_owned())));
        if std::env::var_os("BITTER_PANEL_SHOTS").is_some() {
            view.dock.set_position(view.dock.height() / 3);
        }
        screenshot("console-input-light");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        screenshot("console-input-dark");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        // Closing a line removes every line below it in the tree.
        let before = console.list.store.n_items();
        toggle_line(&console, object.key);
        assert!(properties(&console, object.key).is_empty());
        assert_eq!(console.list.store.n_items(), before - 6);
        // An object the page no longer holds says so.
        let gone = run_line(&console, &input, "[1, 2, 3]");
        assert_eq!(gone.text, "Array(3) [1, 2, 3]");
        evaluate(
            &view,
            "window[Symbol.for('bitter.devtools.console')].objects.clear()",
        );
        toggle_line(&console, gone.key);
        assert!(wait_until(WAIT, || properties(&console, gone.key)
            == ["The page no longer holds this object."]));

        // None of it reached the recorder an automation client reads, not
        // even an error event for a command that is no expression.
        let log = view.diagnostics.get().unwrap().0.clone();
        assert!(
            log.console.list(false).0.is_empty(),
            "{:?}",
            log.console.list(false)
        );
        // Clear makes the page forget the objects.
        run_line(&console, &input, "[document]");
        let store = "window[Symbol.for('bitter.devtools.console')].objects.size";
        assert_ne!(evaluate(&view, store), "0");
        named::<gtk4::Button>(&page, "console-clear").emit_clicked();
        assert!(wait_until(WAIT, || evaluate(&view, store) == "0"));

        // A page whose content security policy forbids `eval` still runs
        // what the input line sends.
        f.load(&format!("{}/strict", site.base), "Strict");
        assert_eq!(
            evaluate(&view, "try { eval('1'); 'allowed' } catch { 'forbidden' }"),
            "forbidden"
        );
        assert_eq!(run_line(&console, &input, "6 * 7").text, "42");
        assert_eq!(
            run_line(&console, &input, "let strict = 1").text,
            "undefined"
        );
        let object = run_line(&console, &input, "({ strict })");
        assert_eq!(object.text, "{strict: 1}");
        assert!(object.handle.is_some(), "a tree");
        assert!(
            log.console.list(false).0.is_empty(),
            "{:?}",
            log.console.list(false)
        );
        super::super::panels::close_panels(&view);
    }

    /// DEV-04.4: an error no script caught and a rejected promise show
    /// their stacks, and a click on their source opens Debug.
    #[gtk4::test]
    fn errors_show_their_stack_and_open_native_debug() {
        let f = Fixture::new();
        f.window.window.set_size_request(1200, 900);
        let site = site();
        f.load(&format!("{}/blank", site.base), "Blank");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let console = console_of(&view);
        f.load(&site.base, "Console");
        assert!(wait_until(WAIT, || texts(&console)
            .iter()
            .any(|text| text.starts_with("Unhandled rejection"))));
        let lines = console.list.visible();
        let uncaught = lines
            .iter()
            .find(|line| line.text.starts_with("Uncaught Error: boom"))
            .unwrap();
        assert!(uncaught.text.contains("\nexplode@"), "{}", uncaught.text);
        assert!(uncaught.source.starts_with(&site.base), "{uncaught:?}");
        let rejected = lines
            .iter()
            .find(|line| line.text.starts_with("Unhandled rejection: refused"))
            .unwrap();
        assert!(rejected.text.contains("\nrefuse@"), "{}", rejected.text);
        assert!(rejected.source.starts_with(&site.base), "{rejected:?}");

        // The row shows the message; its expander shows the stack.
        let row = row_starting(&console, "Uncaught Error: boom");
        assert!(!message_of(&row).label().contains("explode@"));
        expander_of(&row).emit_clicked();
        assert!(wait_until(WAIT, || message_of(&row_starting(
            &console,
            "Uncaught Error: boom"
        ))
        .label()
        .contains("explode@")));
        screenshot("console-errors-light");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        screenshot("console-errors-dark");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        let source = source_of(&row_starting(&console, "Uncaught Error: boom"));
        assert!(source.tooltip_text().unwrap().starts_with(&uncaught.source));
        source.emit_clicked();
        assert_eq!(
            view.panels
                .borrow()
                .as_ref()
                .unwrap()
                .stack
                .visible_child_name()
                .as_deref(),
            Some("debug")
        );
        assert!(view.recording.get());
    }

    /// DEV-04.6 and ADR 0002, finding 2: *Clear Browsing Data* empties
    /// the open panels and the recorder they read, console and network.
    #[gtk4::test]
    fn clearing_browsing_data_empties_the_open_panels() {
        let f = Fixture::new();
        let site = site();
        f.load(&format!("{}/blank", site.base), "Blank");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let console = console_of(&view);
        f.load(&site.base, "Console");
        assert!(wait_until(WAIT, || texts(&console).contains(&"an error".into())));
        let log = view.diagnostics.get().unwrap().0.clone();
        assert!(wait_until(WAIT, || !log.network.list(false).0.is_empty()));
        // The Network panel shows its requests.
        let stack = view.panels.borrow().as_ref().unwrap().stack.clone();
        stack.set_visible_child_name("network");
        let network = stack.child_by_name("network").unwrap();
        let state = below(&network)
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk4::Stack>().ok())
            .find(|stack| stack.widget_name() == "network-content")
            .unwrap();
        assert!(wait_until(WAIT, || state.visible_child_name().as_deref()
            == Some("list")));
        // The periodic refresh stops while Network is hidden. Clearing
        // history must discard its rows before it is shown again.
        stack.set_visible_child_name("console");
        assert!(wait_until(WAIT, || !network.is_mapped()));
        assert_eq!(state.visible_child_name().as_deref(), Some("list"));

        let done = Rc::new(RefCell::new(None));
        let seen = done.clone();
        f.browser.hooks().clear_data(
            crate::preferences::ClearRequest {
                since: Some(0),
                history: true,
                site_data: false,
                cache: false,
                downloads: false,
            },
            Box::new(move |result| *seen.borrow_mut() = Some(result)),
        );
        assert!(wait_until(WAIT, || done.borrow().is_some()));
        assert_eq!(done.take(), Some(Ok(())));
        assert!(texts(&console).is_empty(), "{:?}", texts(&console));
        assert!(log.console.list(false).0.is_empty());
        assert!(log.network.list(false).0.is_empty());
        assert!(log.sent.borrow().is_empty());
        assert_eq!(state.visible_child_name().as_deref(), Some("empty"));
        // The panels go on recording what the page does next.
        evaluate(&view, "console.log('after clearing')");
        assert!(wait_until(WAIT, || texts(&console) == ["after clearing"]));
        super::super::panels::close_panels(&view);
    }

    /// DEV-04.1: a page that logs 10,000 messages. The recorder keeps the
    /// newest 500, the list says how many it dropped, and showing,
    /// scrolling and filtering stay quick. The times are printed for the
    /// record.
    #[gtk4::test]
    fn ten_thousand_messages_keep_the_console_responsive() {
        let f = Fixture::new();
        f.window.window.set_size_request(1200, 900);
        let site = site();
        f.load(&format!("{}/blank", site.base), "Blank");
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let console = console_of(&view);
        let page = page_of(&view);
        // The longest the main loop went without running a 10 ms timer.
        let stall = Rc::new(Cell::new((std::time::Instant::now(), 0.0f64)));
        let watch = stall.clone();
        let ticking = glib::timeout_add_local(Duration::from_millis(10), move || {
            let (last, longest) = watch.get();
            let gap = last.elapsed().as_secs_f64() * 1000.0;
            watch.set((std::time::Instant::now(), longest.max(gap)));
            glib::ControlFlow::Continue
        });
        let started = std::time::Instant::now();
        f.load(&format!("{}/flood", site.base), "Flood");
        let load_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert!(wait_until(WAIT, || texts(&console)
            .last()
            .map(String::as_str)
            == Some("message 9999")));
        let show_ms = started.elapsed().as_secs_f64() * 1000.0;
        let lines = console.list.visible();
        assert_eq!(lines.len(), CAPACITY);
        assert_eq!(lines[0].text, "message 9500");
        assert!(wait_until(WAIT, || !drawn(&console).is_empty()));
        let notice = page
            .first_child()
            .unwrap()
            .next_sibling()
            .and_downcast::<gtk4::Box>()
            .unwrap();
        assert!(notice.is_visible());
        assert_eq!(
            notice
                .last_child()
                .and_downcast::<gtk4::Label>()
                .unwrap()
                .label(),
            "9,500 older messages dropped. The panel keeps the newest 500."
        );
        // Scrolling to the first row and back to the last.
        let adjustment = console.list.scroll.vadjustment();
        let started = std::time::Instant::now();
        console
            .list
            .view
            .scroll_to(0, gtk4::ListScrollFlags::NONE, None);
        assert!(wait_until(WAIT, || adjustment.value() == 0.0
            && drawn(&console)
                .iter()
                .any(|row| message_of(row).label() == "message 9500")));
        let top_ms = started.elapsed().as_secs_f64() * 1000.0;
        let started = std::time::Instant::now();
        console.list.scroll_to_end();
        assert!(wait_until(WAIT, || drawn(&console)
            .iter()
            .any(|row| message_of(row).label() == "message 9999")));
        let end_ms = started.elapsed().as_secs_f64() * 1000.0;
        // A filter over the 500 rows.
        let search: gtk4::SearchEntry = first(&page);
        let started = std::time::Instant::now();
        search.set_text("message 99");
        assert!(wait_until(WAIT, || console.list.visible().len() == 100));
        let filter_ms = started.elapsed().as_secs_f64() * 1000.0;
        ticking.remove();
        let stall_ms = stall.get().1;
        // The panel's worst refresh: 500 new messages, all different, in
        // place of the 500 it shows.
        search.set_text("");
        assert!(wait_until(WAIT, || console.list.visible().len() == CAPACITY));
        let log = view.diagnostics.get().unwrap().0.clone();
        let refresh_ms = super::super::panels::tests::median_ms(|| {
            for number in 0..CAPACITY {
                log.console.push(ConsoleMessage {
                    level: "log".into(),
                    text: format!("pushed {number}"),
                    source: String::new(),
                    ..Default::default()
                });
            }
            console.refresh();
        });
        assert_eq!(console.list.store.n_items() as usize, CAPACITY);
        eprintln!(
            "console flood: 10000 messages, load {load_ms:.0} ms, shown {show_ms:.0} ms, \
             longest main loop stall {stall_ms:.0} ms, scroll to top {top_ms:.0} ms, \
             to end {end_ms:.0} ms, filter {filter_ms:.0} ms (with the search entry's delay), \
             refresh of 500 new messages {refresh_ms:.2} ms (median of 15)"
        );
        // Generous bounds: a list that rebuilt every row would miss them
        // on a busy machine too.
        assert!(top_ms < 2000.0 && end_ms < 2000.0, "{top_ms} {end_ms}");
        assert!(filter_ms < 2000.0, "{filter_ms}");
        super::super::panels::close_panels(&view);
    }
}
