//! The Console panel of Bitter DevTools (DEV-04): the page's console
//! messages in a virtualized list, filters by level and text, *Clear*,
//! copy and save, and the line that evaluates JavaScript.
//!
//! The panel reads the tab's recorder (`AgentLog::console`, ADR 0002) and
//! never changes it: an automation client reads the same recorder. The
//! panel keeps its place in the recorder by the numbers of its messages.
//! *Clear*, and a navigation without *Preserve log*, move the panel's mark
//! past what it holds, and the lines of the input line stay in the panel.
use super::panel_list::{RowList, copy_text, save_text, thousands, time_of_day};
use super::*;
use crate::webview::agent_log::{AgentLog, CAPACITY, ConsoleMessage, clip};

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

/// The filter bit of a level; 0 for the input line's lines, which every
/// level filter shows.
fn level_bit(level: &str) -> u8 {
    match level {
        "error" => ERRORS,
        "warn" | "warning" => WARNINGS,
        "info" => INFO,
        "debug" => DEBUG,
        COMMAND | RESULT => 0,
        _ => LOGS,
    }
}

/// The level in words, for the tooltip and the accessible name.
fn level_word(level: &str) -> &'static str {
    match level {
        "error" => "Error",
        "warn" | "warning" => "Warning",
        "info" => "Info",
        "debug" => "Debug",
        COMMAND => "Command",
        RESULT => "Result",
        _ => "Log",
    }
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
    /// Whether the line shows its whole text.
    pub expanded: bool,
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
            expanded: false,
        }
    }

    /// Counts `message` in this line when it repeats the line's message
    /// right after it.
    fn absorb(&mut self, number: u64, message: &ConsoleMessage, time: i64) -> bool {
        if self.last + 1 != number
            || self.level != message.level
            || self.text != message.text
            || self.source != message.source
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
        let mut out = format!("{} [{}] {}", time_of_day(self.time), self.level, self.text);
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
}

impl Filter {
    fn matches(&self, line: &Line) -> bool {
        let bit = level_bit(&line.level);
        if bit != 0 && self.levels.get() & bit == 0 {
            return false;
        }
        let text = self.text.borrow();
        text.is_empty()
            || [&line.level, &line.text, &line.source]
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
        while self.list.get(gone).is_some_and(|line| line.last < oldest) {
            gone += 1;
        }
        if gone > 0 {
            self.list.store.splice(0, gone, &[] as &[glib::Object]);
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
    /// longer shown, and an automation client still reads them.
    pub fn clear(&self) {
        let pushed = self.log.console.pushed();
        self.mark.set(pushed);
        self.next.set(pushed);
        self.list.store.remove_all();
        self.show_state();
    }

    /// Adds a line of the input line: in the panel only.
    fn add_input(&self, level: &str, text: &str) {
        // What the command logged comes before its result.
        self.refresh();
        let number = self.next.get();
        self.list.append(vec![Line {
            level: level.into(),
            text: clip(text),
            source: String::new(),
            count: 1,
            time: glib::real_time(),
            first: number,
            last: number,
            expanded: false,
        }]);
        self.list.scroll_to_end();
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
            self.notice_label.set_label(&format!(
                "{} older {} dropped. The panel keeps the newest {}.",
                thousands(dropped),
                if dropped == 1 { "message" } else { "messages" },
                thousands(CAPACITY as u64)
            ));
        }
        let state = if self.list.store.n_items() == 0 {
            "empty"
        } else if self.list.filtered.n_items() == 0 {
            let text = self.filter.text.borrow();
            self.unmatched
                .set_description(Some(&glib::markup_escape_text(&if text.is_empty() {
                    "No message has one of the chosen levels.".to_owned()
                } else {
                    format!("Nothing matches “{text}”.")
                })));
            "unmatched"
        } else {
            "list"
        };
        self.content.set_visible_child_name(state);
    }
}

/// The widgets of a row, made once and filled for each line it shows.
fn row_setup(item: &gtk4::ListItem) {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    row.add_css_class("devtools-row");
    let icon = gtk4::Image::builder()
        .pixel_size(16)
        .width_request(16)
        .valign(gtk4::Align::Start)
        .margin_top(2)
        .build();
    let message = gtk4::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .selectable(false)
        .build();
    message.add_css_class("monospace");
    message.add_css_class("devtools-message");
    let count = gtk4::Label::builder().valign(gtk4::Align::Start).build();
    count.add_css_class("devtools-count");
    count.add_css_class("numeric");
    let source = gtk4::Label::builder()
        .xalign(1.0)
        .ellipsize(gtk4::pango::EllipsizeMode::Middle)
        .max_width_chars(36)
        .valign(gtk4::Align::Start)
        .build();
    source.add_css_class("caption");
    let time = gtk4::Label::builder().valign(gtk4::Align::Start).build();
    time.add_css_class("caption");
    time.add_css_class("numeric");
    for widget in [
        icon.upcast_ref::<gtk4::Widget>(),
        message.upcast_ref(),
        count.upcast_ref(),
        source.upcast_ref(),
        time.upcast_ref(),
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
    let [icon, message, count, source, time] = parts.as_slice() else {
        return;
    };
    let (Some(icon), Some(message), Some(count), Some(source), Some(time)) = (
        icon.downcast_ref::<gtk4::Image>(),
        message.downcast_ref::<gtk4::Label>(),
        count.downcast_ref::<gtk4::Label>(),
        source.downcast_ref::<gtk4::Label>(),
        time.downcast_ref::<gtk4::Label>(),
    ) else {
        return;
    };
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
    let word = level_word(&line.level);
    let first_line = line.text.lines().next().unwrap_or("");
    if line.expanded {
        message.set_label(&line.text);
        message.set_wrap(true);
        message.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        message.set_ellipsize(gtk4::pango::EllipsizeMode::None);
    } else {
        message.set_label(first_line);
        message.set_wrap(false);
        message.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    }
    message.set_tooltip_text(Some(&format!("{word}: {}", line.text)));
    count.set_visible(line.count > 1);
    count.set_label(&thousands(line.count));
    source.set_visible(!line.source.is_empty());
    source.set_label(&line.source);
    source.set_tooltip_text(Some(&line.source));
    time.set_label(&time_of_day(line.time));
    let mut name = format!("{word}: {first_line}");
    if line.count > 1 {
        name.push_str(&format!(", {} times", line.count));
    }
    if !line.source.is_empty() {
        name.push_str(&format!(", {}", line.source));
    }
    item.set_accessible_label(&name);
}

/// The menu of the level filter: one check button per level.
fn level_menu(filter: &Rc<Filter>, changed: impl Fn() + 'static) -> gtk4::MenuButton {
    let menu = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    let button = gtk4::MenuButton::builder()
        .label("All Levels")
        .tooltip_text("Show messages of these levels")
        .build();
    button.add_css_class("flat");
    let changed = Rc::new(changed);
    for (bit, label) in LEVELS {
        let check = gtk4::CheckButton::builder()
            .label(label)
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
                    ALL_LEVELS => "All Levels",
                    0 => "No Levels",
                    _ => "Some Levels",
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
    let list = RowList::new(
        "Console messages",
        row_setup,
        row_bind,
        move |line| matching.matches(line),
        |line: &Line| line.text.clone(),
        "Copy Message",
    );
    let row = super::panels::toolbar();
    let search = gtk4::SearchEntry::builder()
        .placeholder_text("Filter by message or source")
        .hexpand(true)
        .build();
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
    });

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
                    Ok(path) => tracing::info!("Console saved to {}", path.display()),
                    Err(error) => tracing::warn!("Could not save the console: {error}"),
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

    // A line shows its whole text when activated (Enter, double click).
    let weak = Rc::downgrade(&console);
    console.list.view.connect_activate(move |_, position| {
        if let Some(console) = weak.upgrade()
            && let Some((index, mut line)) = console.list.shown(position)
        {
            line.expanded = !line.expanded;
            console.list.replace(index, line);
            console.list.selection.set_selected(position);
        }
    });

    page.append(&super::panels::scrolling(&row));
    page.append(&notice);
    page.append(&content);
    page.append(&input_line(view, &console));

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

/// The line that evaluates JavaScript in the page's main world, with a
/// history on Up and Down. Its commands and results go into the panel,
/// never into the recorder an automation client reads.
fn input_line(view: &Rc<TabView>, console: &Rc<Console>) -> gtk4::Entry {
    let input = gtk4::Entry::builder()
        .placeholder_text("Evaluate JavaScript in this tab   ↵")
        .margin_start(6)
        .margin_end(6)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    input.add_css_class("monospace");
    input.update_property(&[gtk4::accessible::Property::Label("JavaScript")]);
    let web = view.web.downgrade();
    let history = Rc::new(RefCell::new(VecDeque::<String>::new()));
    let keys = gtk4::EventControllerKey::new();
    let saved = history.clone();
    let pos = Rc::new(Cell::new(0usize));
    let index = pos.clone();
    keys.connect_key_pressed(move |controller, key, _, _| {
        let items = saved.borrow();
        match key {
            gtk4::gdk::Key::Up => index.set((index.get() + 1).min(items.len())),
            gtk4::gdk::Key::Down => index.set(index.get().saturating_sub(1)),
            _ => return glib::Propagation::Proceed,
        }
        if let Some(entry) = controller.widget().and_downcast::<gtk4::Entry>() {
            entry.set_text(
                items
                    .get(items.len() - index.get())
                    .map_or("", String::as_str),
            );
            entry.set_position(-1);
        }
        glib::Propagation::Stop
    });
    input.add_controller(keys);
    let panel = Rc::downgrade(console);
    input.connect_activate(move |entry| {
        let (Some(web), Some(console)) = (web.upgrade(), panel.upgrade()) else {
            return;
        };
        let code = entry.text().to_string();
        if code.trim().is_empty() {
            return;
        }
        if history.borrow().len() >= 100 {
            history.borrow_mut().pop_front();
        }
        history.borrow_mut().push_back(code.clone());
        pos.set(0);
        entry.set_text("");
        console.add_input(COMMAND, &code);
        let panel = Rc::downgrade(&console);
        web.evaluate_javascript(&code, None, None, gio::Cancellable::NONE, move |result| {
            let Some(console) = panel.upgrade() else {
                return;
            };
            let (level, text) = match result {
                Ok(value) if value.is_object() => (
                    RESULT,
                    value
                        .to_json(2)
                        .unwrap_or_else(|| value.to_str())
                        .to_string(),
                ),
                Ok(value) => (RESULT, value.to_str().to_string()),
                Err(error) => ("error", error.to_string()),
            };
            console.add_input(level, &text);
        });
    });
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(level: &str, text: &str) -> ConsoleMessage {
        ConsoleMessage {
            level: level.into(),
            text: text.into(),
            source: "https://example.test/app.js:3:7".into(),
        }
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
        let shown: Vec<_> = ["error", "warn", "info", "log", "debug", COMMAND, RESULT]
            .into_iter()
            .filter(|level| filter.matches(&line(level)))
            .collect();
        assert_eq!(shown, ["error", "warn", COMMAND, RESULT]);
        filter.levels.set(ALL_LEVELS);
        filter.text.replace("app.js".into());
        assert!(filter.matches(&line("log")), "the source matches");
        filter.text.replace("nothing".into());
        assert!(!filter.matches(&line("log")));
    }

    // Browser tests: the real window on a temporary profile, with pages
    // served on a loopback address.
    use super::super::browser_tests::{Fixture, WAIT};
    use super::super::panel_list::SAVE_TO;
    use crate::test_support::{Server, page, wait_until};

    /// A page that logs every level, a message over two lines, a message
    /// three times in a row and an error no script catches.
    const EVERY_LEVEL: &str = r#"<script>
        console.log("plain log");
        console.info("some info");
        console.warn("a warning");
        console.error("an error");
        console.debug("debugging");
        console.log("first line\nsecond line");
        for (let i = 0; i < 3; i++) console.log("repeated");
        </script><script>throw new Error("boom");</script>"#;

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
        row.first_child()
            .unwrap()
            .next_sibling()
            .unwrap()
            .downcast()
            .unwrap()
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
        if let Ok(folder) = std::env::var("BITTER_PANEL_SHOTS") {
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
                .any(|text| text.contains("boom"))),
            "{:?}",
            texts(&console)
        );
        assert_eq!(content.visible_child_name().as_deref(), Some("list"));
        let lines = console.list.visible();
        let levels: Vec<_> = lines.iter().map(|line| line.level.as_str()).collect();
        assert_eq!(
            levels,
            [
                "log", "info", "warn", "error", "debug", "log", "log", "error"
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
        assert!(wait_until(WAIT, || recorder
            .console
            .list(false)
            .0
            .iter()
            .any(|m| m.text.contains("boom"))));
        let recorded = || recorder.console.list(false).0;
        // The panel of an automated tab shows what the recorder holds.
        f.browser.command("diagnostics");
        let console = console_of(&view);
        let page = page_of(&view);
        let content: gtk4::Stack = named(&page, "console-content");
        assert!(wait_until(WAIT, || texts(&console).contains(&"an error".into())));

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
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors[0] == "an error" && errors[1].starts_with("Uncaught Error: boom"));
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
        assert!(wait_until(WAIT, || texts(&console).len() == 8));
        assert!(checks.iter().all(gtk4::CheckButton::is_active));
        assert_eq!(menu.label().as_deref(), Some("All Levels"));
        search.set_text("app");
        assert!(wait_until(WAIT, || texts(&console).len() < 8));
        search.set_text(":");
        assert!(
            wait_until(WAIT, || texts(&console).len() == 8),
            "sources match"
        );
        search.set_text("");
        assert!(wait_until(WAIT, || texts(&console).len() == 8));

        // The input line writes into the panel only.
        let input = page.last_child().and_downcast::<gtk4::Entry>().unwrap();
        input.set_text("console.info('from the line'); 6 * 7");
        input.emit_activate();
        assert!(wait_until(WAIT, || console
            .list
            .visible()
            .iter()
            .any(|line| line.level == RESULT && line.text == "42")));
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
                .all(|m| m.level != COMMAND && m.level != RESULT),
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
        assert_eq!(written.lines().count(), console.list.visible().len());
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
