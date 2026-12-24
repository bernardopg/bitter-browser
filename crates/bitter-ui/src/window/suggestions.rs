use super::{Browser, Target, WorkspaceId, navigation_target, preferences};
use crate::suggestion_worker::{Matches, ResultSet};
use gtk4::{glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::time::Duration;

const DEBOUNCE: Duration = Duration::from_millis(90);
const MAX_RESULTS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Destination {
    Navigate(String),
    Switch(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Suggestion {
    title: String,
    detail: String,
    icon: &'static str,
    destination: Destination,
}

struct Suggestions {
    browser: Weak<Browser>,
    popover: gtk4::Popover,
    list: gtk4::ListBox,
    scroll: gtk4::ScrolledWindow,
    rows: RefCell<Vec<Suggestion>>,
    generation: Cell<u64>,
    scheduled: RefCell<Option<glib::SourceId>>,
    pending: RefCell<Option<glib::JoinHandle<()>>>,
}

pub(super) fn connect(browser: &Rc<Browser>) {
    let omnibar = browser.toolbar.omnibar();
    let list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::Single)
        .activate_on_single_click(true)
        .focusable(false)
        .build();
    crate::a11y::name(&list, crate::i18n::tr("Suggestions"));
    let popover = gtk4::Popover::builder()
        .autohide(false)
        .has_arrow(false)
        .position(gtk4::PositionType::Bottom)
        .css_classes(["omnibar-suggestions"])
        .build();
    popover.set_parent(omnibar.widget());
    // GtkEntry does not manage extra children; release the popover with it.
    let weak_popover = popover.downgrade();
    omnibar.widget().connect_destroy(move |_| {
        if let Some(popover) = weak_popover.upgrade() {
            popover.unparent();
        }
    });
    let scroll = gtk4::ScrolledWindow::builder()
        .width_request(300)
        .max_content_height(310)
        .propagate_natural_height(true)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&list)
        .build();
    popover.set_child(Some(&scroll));
    let state = Rc::new(Suggestions {
        browser: Rc::downgrade(browser),
        popover,
        list,
        scroll,
        rows: Default::default(),
        generation: Cell::new(0),
        scheduled: Default::default(),
        pending: Default::default(),
    });

    let handlers = state.clone();
    omnibar.connect_changed(move |query| handlers.edit(query));
    let handlers = state.clone();
    omnibar.connect_focus_out(move || handlers.dismiss());
    let handlers = state.clone();
    omnibar.connect_activate(move |input| handlers.activate(&input));
    let handlers = state.clone();
    omnibar.connect_key_pressed(move |key, _| {
        use gtk4::gdk::Key;
        if key == Key::Escape
            && handlers
                .browser
                .upgrade()
                .is_some_and(|browser| browser.toolbar.omnibar().editing())
        {
            handlers.dismiss();
            return glib::Propagation::Stop;
        }
        if !handlers.popover.is_visible() {
            return glib::Propagation::Proceed;
        }
        match key {
            Key::Down => handlers.move_selection(1),
            Key::Up => handlers.move_selection(-1),
            Key::Escape => handlers.dismiss(),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    let weak = Rc::downgrade(&state);
    state.list.connect_row_activated(move |_, row| {
        if let Some(state) = weak.upgrade() {
            state.activate_row(row.index() as usize);
        }
    });
}

impl Suggestions {
    fn invalidate(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        if let Some(source) = self.scheduled.borrow_mut().take() {
            source.remove();
        }
        if let Some(pending) = self.pending.borrow_mut().take() {
            pending.abort();
        }
    }

    fn reset(&self) {
        self.invalidate();
        self.popover.popdown();
        self.rows.borrow_mut().clear();
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
    }

    fn dismiss(&self) {
        self.reset();
        if let Some(browser) = self.browser.upgrade()
            && let Some(tab) = browser.active()
        {
            browser.display_address(&tab);
        }
    }

    fn edit(self: &Rc<Self>, input: String) {
        self.invalidate();
        let Some(browser) = self.browser.upgrade() else {
            return;
        };
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed.starts_with("bitter://") {
            self.reset();
            return;
        }
        let generation = self.generation.get();
        self.render(local_results(&browser, trimmed, None));
        if trimmed.chars().take(2).count() < 2
            || trimmed.len() > 512
            || browser.suggestions.is_none()
        {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(DEBOUNCE, move || {
            let Some(state) = weak.upgrade() else { return };
            state.scheduled.borrow_mut().take();
            let Some(browser) = state.browser.upgrade() else {
                return;
            };
            let Some(worker) = &browser.suggestions else {
                return;
            };
            let reply = worker.submit(input.clone());
            let weak = Rc::downgrade(&state);
            let task = glib::spawn_future_local(async move {
                let Ok(result) = reply.await else { return };
                let Some(state) = weak.upgrade() else { return };
                let Some(browser) = state.browser.upgrade() else {
                    return;
                };
                let omnibar = browser.toolbar.omnibar();
                if generation == state.generation.get()
                    && omnibar.editing()
                    && omnibar.text() == input
                {
                    state.render(local_results(&browser, input.trim(), Some(result)));
                }
            });
            *state.pending.borrow_mut() = Some(task);
        });
        *self.scheduled.borrow_mut() = Some(source);
    }

    fn render(&self, next: Vec<Suggestion>) {
        if next.is_empty() {
            self.popover.popdown();
            self.rows.borrow_mut().clear();
            while let Some(child) = self.list.first_child() {
                self.list.remove(&child);
            }
            return;
        }
        let same = *self.rows.borrow() == next;
        if !same {
            let previous = self.list.selected_row().map(|row| row.index() as usize);
            let preferred = {
                let old = self.rows.borrow();
                previous
                    .and_then(|index| old.get(index))
                    .and_then(|selected| {
                        next.iter()
                            .position(|candidate| candidate.destination == selected.destination)
                    })
                    .unwrap_or(0)
            };
            while let Some(child) = self.list.first_child() {
                self.list.remove(&child);
            }
            for suggestion in &next {
                self.list.append(&build_row(suggestion));
            }
            *self.rows.borrow_mut() = next;
            self.list
                .select_row(self.list.row_at_index(preferred as i32).as_ref());
        }
        if let Some(browser) = self.browser.upgrade() {
            let width = browser.toolbar.omnibar().widget().width().clamp(260, 540);
            self.scroll.set_width_request(width);
        }
        if !self.popover.is_visible() {
            self.popover.popup();
        }
    }

    fn move_selection(&self, offset: i32) {
        let count = self.rows.borrow().len() as i32;
        if count == 0 {
            return;
        }
        let current = self.list.selected_row().map_or(0, |row| row.index());
        let next = (current + offset).rem_euclid(count);
        self.list.select_row(self.list.row_at_index(next).as_ref());
    }

    fn activate(&self, input: &str) {
        if self.popover.is_visible()
            && self
                .browser
                .upgrade()
                .is_some_and(|browser| browser.toolbar.omnibar().editing())
            && let Some(row) = self.list.selected_row()
        {
            self.activate_row(row.index() as usize);
            return;
        }
        self.reset();
        if let Some(browser) = self.browser.upgrade() {
            match navigation_target(input, preferences::current(&browser.preferences).search) {
                Ok(Some(Target::Address(uri) | Target::Search(uri))) => {
                    browser.navigate_active(&uri)
                }
                Ok(None) => {}
                Err(message) => browser.toast(message),
            }
        }
    }

    fn activate_row(&self, index: usize) {
        let destination = self
            .rows
            .borrow()
            .get(index)
            .map(|row| match &row.destination {
                Destination::Navigate(uri) => Destination::Navigate(uri.clone()),
                Destination::Switch(id) => Destination::Switch(id.clone()),
            });
        self.reset();
        if let Some(browser) = self.browser.upgrade() {
            match destination {
                Some(Destination::Navigate(uri)) => browser.navigate_active(&uri),
                Some(Destination::Switch(id)) => browser.select_id(&id),
                None => {}
            }
        }
    }
}

impl Drop for Suggestions {
    fn drop(&mut self) {
        if let Some(source) = self.scheduled.get_mut().take() {
            source.remove();
        }
        if let Some(pending) = self.pending.get_mut().take() {
            pending.abort();
        }
    }
}

fn local_results(browser: &Browser, input: &str, result: Option<ResultSet>) -> Vec<Suggestion> {
    let engine = preferences::current(&browser.preferences).search;
    let mut results = Vec::new();
    let query = input.to_lowercase();
    let direct = match navigation_target(input, engine) {
        Ok(Some(Target::Address(uri))) => Some((
            crate::i18n::tr("Open {input}").replace("{input}", input),
            "web-browser-symbolic",
            uri,
        )),
        Ok(Some(Target::Search(uri))) => Some((
            crate::i18n::tr("Search {engine} for “{input}”")
                .replace("{engine}", engine.label())
                .replace("{input}", input),
            "edit-find-symbolic",
            uri,
        )),
        _ => None,
    };
    if let Some((title, icon, target)) = direct {
        results.push(Suggestion {
            title,
            detail: target.clone(),
            icon,
            destination: Destination::Navigate(target),
        });
    }
    let workspace = browser.workspace.get();
    let all = browser.workspaces.borrow();
    let active_id = all[workspace.index()]
        .tabs
        .get(all[workspace.index()].selected)
        .map(|tab| tab.id.as_str());
    for candidate in
        std::iter::once(workspace).chain(WorkspaceId::ALL.into_iter().filter(|id| *id != workspace))
    {
        let entries = all[candidate.index()].tabs.iter().filter_map(|tab| {
            if Some(tab.id.as_str()) == active_id {
                return None;
            }
            let uri = tab.uri();
            let title = tab.title();
            if !title.to_lowercase().contains(&query) && !uri.to_lowercase().contains(&query) {
                return None;
            }
            let workspace = crate::i18n::tr(
                [
                    "Workspace 1",
                    "Workspace 2",
                    "Workspace 3",
                    "Workspace 4",
                    "Workspace 5",
                ][candidate.index()],
            );
            Some(Suggestion {
                title: crate::i18n::tr("Switch to {title}").replace("{title}", &title),
                detail: format!("{workspace} · {uri}"),
                icon: "tab-new-symbolic",
                destination: Destination::Switch(tab.id.clone()),
            })
        });
        results.extend(entries.take(MAX_RESULTS.saturating_sub(results.len())));
    }
    for (title, target, icon) in [
        (
            "History",
            "bitter://history",
            "document-open-recent-symbolic",
        ),
        ("Bookmarks", "bitter://bookmarks", "user-bookmarks-symbolic"),
        ("Preferences", "bitter://settings", "emblem-system-symbolic"),
    ] {
        let title = crate::i18n::tr(title);
        if title.to_lowercase().contains(&query) {
            results.push(Suggestion {
                title: title.to_owned(),
                detail: target.to_owned(),
                icon,
                destination: Destination::Navigate(target.to_owned()),
            });
        }
    }
    if let Some(result) = result {
        append_saved(&mut results, result.bookmarks, "user-bookmarks-symbolic");
        append_saved(
            &mut results,
            result.history,
            "document-open-recent-symbolic",
        );
    }
    results.truncate(MAX_RESULTS);
    results
}

fn append_saved(results: &mut Vec<Suggestion>, matches: Matches, icon: &'static str) {
    let mut seen: HashSet<String> = results
        .iter()
        .filter_map(|row| match &row.destination {
            Destination::Navigate(uri) => Some(uri.clone()),
            _ => None,
        })
        .collect();
    for (uri, title) in matches {
        if results.len() >= MAX_RESULTS {
            break;
        }
        if super::is_recordable_uri(&uri) && seen.insert(uri.clone()) {
            results.push(Suggestion {
                title: if title.trim().is_empty() {
                    uri.clone()
                } else {
                    title
                },
                detail: uri.clone(),
                icon,
                destination: Destination::Navigate(uri),
            });
        }
    }
}

fn build_row(suggestion: &Suggestion) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::builder()
        .activatable(true)
        .focusable(false)
        .build();
    let container = gtk4::Box::builder()
        .spacing(10)
        .margin_start(10)
        .margin_end(10)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    let icon = gtk4::Image::builder()
        .icon_name(suggestion.icon)
        .pixel_size(16)
        .build();
    let text = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    let title = label(&suggestion.title, "omnibar-suggestion-title");
    let detail = label(&suggestion.detail, "omnibar-suggestion-detail");
    detail.add_css_class("secondary-text");
    text.append(&title);
    text.append(&detail);
    container.append(&icon);
    container.append(&text);
    row.set_child(Some(&container));
    let said = [&suggestion.title, &suggestion.detail]
        .into_iter()
        .filter(|text| !text.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    crate::a11y::name(&row, &said);
    row
}

fn label(value: &str, class: &str) -> gtk4::Label {
    gtk4::Label::builder()
        .label(value)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .css_classes([class])
        .build()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn suggestion(title: &str, uri: &str, icon: &'static str) -> Suggestion {
        Suggestion {
            title: title.to_owned(),
            detail: uri.to_owned(),
            icon,
            destination: Destination::Navigate(uri.to_owned()),
        }
    }

    #[gtk4::test]
    fn the_address_of_a_suggestion_is_readable() {
        let _guard = crate::test_support::gtk_lock();
        // Colors do not depend on the display; popovers do not map on a
        // headless Weston without a seat, so the measure runs on X11.
        if crate::test_support::skipped_on_wayland("contrast is measured on X11") {
            return;
        }
        let entry = gtk4::Entry::new();
        let window = crate::contrast::in_window(&entry);
        // The popover as `connect` builds it.
        let list = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::Single)
            .build();
        for (title, uri) in [
            ("Example", "https://example.test/"),
            ("Another page", "https://another.test/path"),
        ] {
            list.append(&build_row(&suggestion(
                title,
                uri,
                "user-bookmarks-symbolic",
            )));
        }
        let popover = gtk4::Popover::builder()
            .autohide(false)
            .has_arrow(false)
            .position(gtk4::PositionType::Bottom)
            .css_classes(["omnibar-suggestions"])
            .child(
                &gtk4::ScrolledWindow::builder()
                    .width_request(300)
                    .max_content_height(310)
                    .propagate_natural_height(true)
                    .hscrollbar_policy(gtk4::PolicyType::Never)
                    .child(&list)
                    .build(),
            )
            .build();
        popover.set_parent(&entry);
        popover.popup();
        let shown = popover.clone();
        assert!(crate::test_support::wait_until(
            std::time::Duration::from_secs(5),
            || shown.is_mapped()
        ));
        crate::contrast::assert_secondary_text_readable("address suggestions", &list);
        popover.popdown();
        popover.unparent();
        window.destroy();
    }

    #[test]
    fn append_saved_skips_unrecordable_and_duplicate_urls() {
        let mut results = vec![suggestion(
            "Existing",
            "https://example.test/",
            "user-bookmarks-symbolic",
        )];
        append_saved(
            &mut results,
            vec![
                ("https://example.test/".into(), "Duplicate".into()),
                ("bitter://history".into(), "Internal".into()),
                ("https://user:pass@secret.test/".into(), "Secret".into()),
                ("not a url".into(), "Bad".into()),
                ("https://new.test/".into(), "New".into()),
            ],
            "document-open-recent-symbolic",
        );
        assert_eq!(results.len(), 2);
        assert_eq!(results[1].title, "New");
        assert_eq!(results[1].detail, "https://new.test/");
        assert_eq!(results[1].icon, "document-open-recent-symbolic");
    }

    #[test]
    fn append_saved_uses_url_when_title_is_blank_and_respects_limit() {
        let mut results = Vec::new();
        let matches: Matches = (0..10)
            .map(|i| (format!("https://site{i}.test/"), String::new()))
            .collect();
        append_saved(&mut results, matches, "user-bookmarks-symbolic");
        assert_eq!(results.len(), MAX_RESULTS);
        assert_eq!(results[0].title, "https://site0.test/");
        assert_eq!(results[0].detail, "https://site0.test/");
        assert_eq!(
            results[MAX_RESULTS - 1].detail,
            format!("https://site{}.test/", MAX_RESULTS - 1)
        );
    }

    #[test]
    fn append_saved_dedups_against_navigate_rows_only() {
        let mut results = vec![Suggestion {
            title: "Switch to Example".into(),
            detail: "Workspace 1 · https://example.test/".into(),
            icon: "tab-new-symbolic",
            destination: Destination::Switch("tab-1".into()),
        }];
        append_saved(
            &mut results,
            vec![("https://example.test/".into(), "Example".into())],
            "user-bookmarks-symbolic",
        );
        assert_eq!(results.len(), 2);
        assert_eq!(results[1].title, "Example");
    }

    use crate::test_support::wait_until;
    use crate::window::browser_tests::{BOOKMARKS, Fixture, WAIT};

    const GUIDE: &str = "http://127.0.0.1:9/guide";

    /// The suggestion list inside the address bar's popover.
    pub(in crate::window) fn popover(f: &Fixture) -> (gtk4::Popover, gtk4::ListBox) {
        fn list_in(widget: &gtk4::Widget) -> Option<gtk4::ListBox> {
            if let Some(list) = widget.downcast_ref::<gtk4::ListBox>() {
                return Some(list.clone());
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                if let Some(list) = list_in(&current) {
                    return Some(list);
                }
                child = current.next_sibling();
            }
            None
        }
        let mut child = f.entry().first_child();
        while let Some(widget) = child {
            if widget.has_css_class("omnibar-suggestions") {
                let list = list_in(&widget).expect("a suggestion list");
                return (widget.downcast().unwrap(), list);
            }
            child = widget.next_sibling();
        }
        panic!("the address bar has no suggestion popover");
    }

    fn titles(rows: &[Suggestion]) -> Vec<&str> {
        rows.iter().map(|row| row.title.as_str()).collect()
    }

    #[gtk4::test]
    fn local_results_offer_the_address_open_tabs_pages_and_saved_matches() {
        let f = Fixture::new();
        f.browser.new_tab(WorkspaceId::Second, BOOKMARKS, false);
        f.browser.new_tab(WorkspaceId::Main, GUIDE, false);

        let rows = local_results(&f.browser, "book", None);
        assert_eq!(
            titles(&rows),
            [
                "Search DuckDuckGo for “book”",
                "Switch to Bookmarks",
                "Bookmarks"
            ]
        );
        assert_eq!(rows[1].detail, "Workspace 2 · bitter://bookmarks");
        assert!(matches!(rows[1].destination, Destination::Switch(_)));
        assert_eq!(
            rows[2].destination,
            Destination::Navigate("bitter://bookmarks".into())
        );

        // The active tab is never offered as a tab to switch to.
        let rows = local_results(&f.browser, "new tab", None);
        assert_eq!(titles(&rows), ["Search DuckDuckGo for “new tab”"]);

        let saved = ResultSet {
            bookmarks: vec![("https://example.test/saved".into(), "Saved".into())],
            history: vec![
                (
                    "https://example.test/".into(),
                    "Duplicate of the address".into(),
                ),
                ("https://example.test/visited".into(), String::new()),
            ],
        };
        let rows = local_results(&f.browser, "example.test", Some(saved));
        assert_eq!(
            titles(&rows),
            ["Open example.test", "Saved", "https://example.test/visited"]
        );
        assert_eq!(rows[0].detail, "https://example.test/");

        // An unavailable scheme has no direct row, only matching pages.
        let rows = local_results(&f.browser, "ftp://history", None);
        assert!(rows.is_empty());
        let rows = local_results(&f.browser, "pref", None);
        assert_eq!(rows.last().unwrap().detail, "bitter://settings");

        // The list never grows past its limit.
        for _ in 0..12 {
            f.browser.new_tab(WorkspaceId::Second, BOOKMARKS, false);
        }
        assert_eq!(local_results(&f.browser, "book", None).len(), MAX_RESULTS);
    }

    #[gtk4::test]
    fn typing_shows_saved_pages_and_a_row_navigates_or_switches_tabs() {
        let f = Fixture::new();
        f.browser
            .history
            .add_visit(GUIDE, Some("Walking guide"))
            .unwrap();
        f.browser.new_tab(WorkspaceId::Second, BOOKMARKS, false);
        let (popover, list) = popover(&f);
        let rows = || (0..).map_while(|index| list.row_at_index(index)).count();
        assert!(!popover.is_visible());

        f.entry().set_text("walking");
        assert!(popover.is_visible(), "the search row shows at once");
        assert_eq!(rows(), 1);
        // History is searched on a worker after a short pause.
        assert!(wait_until(WAIT, || rows() == 2), "{} rows", rows());
        list.row_at_index(1).unwrap().activate();
        assert_eq!(f.active().uri(), GUIDE);
        assert!(!popover.is_visible());
        assert_eq!(rows(), 0);

        f.entry().set_text("bookm");
        assert!(popover.is_visible());
        // Search, the open tab and the Bookmarks page.
        assert_eq!(rows(), 3);
        list.row_at_index(1).unwrap().activate();
        assert_eq!(f.browser.workspace.get(), WorkspaceId::Second);
        assert_eq!(f.active().uri(), BOOKMARKS);
        assert!(!popover.is_visible());

        // Internal addresses and an emptied bar show no suggestions.
        f.entry().set_text("bitter://hist");
        assert!(!popover.is_visible());
        f.entry().set_text("b");
        assert!(popover.is_visible());
        f.entry().set_text("");
        assert!(!popover.is_visible());

        // Enter with the list open takes the selected row.
        f.entry().set_text("bitter history page");
        f.entry().set_text("histor");
        assert!(popover.is_visible());
        list.select_row(list.row_at_index(1).as_ref());
        f.entry().emit_activate();
        assert_eq!(f.active().uri(), "bitter://history");
        assert!(!popover.is_visible());
    }

    #[gtk4::test]
    fn closing_the_window_with_the_address_bar_focused_logs_no_warning() {
        let f = Fixture::new();
        let (popover, _) = popover(&f);
        let entry = f.entry();
        entry.grab_focus();
        entry.set_text("walking");
        assert!(popover.is_visible());
        let (weak_entry, weak_popover) = (entry.downgrade(), popover.downgrade());
        drop((entry, popover));
        // GtkEntry does not manage the popover it was given: unless the
        // popover is released with it, finalizing the address bar logs
        // "Finalizing GtkEntry, but it still has children left" (fixed in
        // version 0.2.0).
        let watch = crate::test_support::LogWatch::start();
        drop(f);
        assert!(
            wait_until(WAIT, || weak_entry.upgrade().is_none()),
            "the address bar outlived the window"
        );
        crate::test_support::settle();
        // Without GTK_A11Y=none, GTK registers with the accessibility bus
        // in the background, and the headless session has no registry: its
        // complaint can arrive at any moment and is not the window's.
        let logged: Vec<String> = watch
            .logged()
            .into_iter()
            .filter(|message| !message.contains("org.a11y."))
            .collect();
        assert!(logged.is_empty(), "closing the window logged {logged:#?}");
        assert!(
            weak_popover.upgrade().is_none(),
            "the suggestions popover outlived the window"
        );
    }
}
