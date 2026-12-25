use super::permissions::PermissionBar;
use bitter_core::session::SavedTab;
use gtk4::prelude::*;
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use webkit6::prelude::*;
use webkit6::{NetworkSession, UserContentManager, WebView, WebViewSessionState};

/// The problem page's second action, run at most once.
type Alternative = Rc<RefCell<Option<Box<dyn Fn()>>>>;

/// How a new page view gets its engine state.
pub enum Engine<'a> {
    Session(&'a NetworkSession),
    /// A page opened by another one with `window.open`, sharing its process
    /// so the two can script each other.
    Related(&'a WebView),
}

pub struct Tab {
    pub id: String,
    saved: RefCell<SavedTab>,
    /// The page, from the first time the tab is shown until it is unloaded.
    view: RefCell<Option<Rc<TabView>>>,
    /// A private tab loads in a separate engine session that is discarded
    /// with the last private tab, and leaves nothing in the profile.
    pub private: bool,
    /// When the tab was last shown or left, to find tabs nobody looks at.
    last_shown: Cell<Instant>,
    /// What an unloaded tab keeps of its page: the back and forward list
    /// and whether it was muted.
    unloaded: RefCell<Option<Unloaded>>,
}

/// The state of a page that was unloaded to save memory.
struct Unloaded {
    history: Option<WebViewSessionState>,
    muted: bool,
}

/// Bitter DevTools of a tab, in a single dock.
pub struct DevtoolsPanels {
    /// The dock's end child: the panels' toolbar and the panels.
    pub frame: gtk4::Box,
    /// One page per panel, named `console`, `network`, `storage`,
    /// `elements` and `performance`.
    pub stack: gtk4::Stack,
    /// The panels' handlers on the page's view, disconnected when they
    /// close.
    pub handlers: Vec<gtk4::glib::SignalHandlerId>,
    /// What the panels keep while they are open, such as the Console's
    /// state; their pages hold it weakly.
    pub keep: Vec<std::rc::Rc<dyn std::any::Any>>,
}

pub struct TabView {
    /// The widget shown in the browser's page stack.
    pub root: gtk4::Overlay,
    pages: gtk4::Stack,
    /// The page and, when it is docked, the Web Inspector.
    pub dock: gtk4::Paned,
    /// The browser is moving the dock's handle: not the person's size.
    pub placing_inspector: Rc<Cell<bool>>,
    pub web: WebView,
    /// This page's content filters, so blocking can differ per site.
    pub content: UserContentManager,
    pub permissions: Rc<PermissionBar>,
    link_status: gtk4::Label,
    problem: adw::StatusPage,
    problem_action: gtk4::Button,
    alternative: Alternative,
    /// The `http:` addresses this tab was sent to that HTTPS-only mode
    /// upgrades, until the load ends: when the HTTPS version fails, the
    /// browser offers the one that was asked for. Frames of the page add
    /// theirs too, as the engine does not say which frame a navigation is
    /// for.
    pub upgrades: RefCell<Vec<String>>,
    /// The tab that opened this one with `window.open`.
    pub opener: RefCell<Option<String>>,
    /// The filter revision and blocking state last given to `content`.
    pub filter_state: Cell<Option<(u64, bool)>>,
    /// The revision of the HTTPS-only filter last given to `content`.
    pub https_filter: Cell<u64>,
    pub failed: Cell<bool>,
    pub cancelled: Cell<bool>,
    /// The navigation policy refused where the loading page redirected to.
    pub redirect_refused: Cell<bool>,
    pub certificate_failed: Cell<bool>,
    /// The problem page stands in for an error answer without a body: the
    /// load itself did not fail.
    pub empty_error: Cell<bool>,
    pub visited: Cell<bool>,
    /// The address of the page on the screen, which stays while the next
    /// one is on its way. The engine's own address is already the next.
    page: RefCell<String>,
    /// The page of the load under way took the place of the one before.
    pub arrived: Cell<bool>,
    /// `visited` of the page on the screen, for a load that ends before
    /// its page arrives.
    visited_before: Cell<bool>,
    /// The engine began the load that was asked for last.
    pub begun: Cell<bool>,
    /// The load was stopped before the engine began it.
    pub stop_due: Cell<bool>,
    /// The load failed while the computer was offline; it is tried again
    /// when the connection returns.
    pub retry_online: Cell<bool>,
    pub requested: RefCell<String>,
    /// The sites an internal page lists, whose icons it shows once known.
    pub listed_sites: RefCell<Vec<String>>,
    /// The internal page shown is out of date and is written again when the
    /// load under way ends.
    pub refresh_due: Cell<bool>,
    /// The load under way writes an internal page.
    pub writing: Cell<bool>,
    /// The internal page that opens when the one being written has ended.
    pub next_page: RefCell<Option<String>>,
    /// What the page did under automation; set when a program first works
    /// with this page.
    pub diagnostics: std::cell::OnceCell<(Rc<super::agent_log::AgentLog>, webkit6::UserScript)>,
    pub recording: Rc<Cell<bool>>,
    pub stylesheets: Rc<super::stylesheets::Stylesheets>,
    pub panels: RefCell<Option<DevtoolsPanels>>,
    pub agent: Rc<std::cell::OnceCell<Rc<super::agent_log::AgentLog>>>,
}

impl Tab {
    pub fn new(saved: SavedTab) -> Self {
        Self::with_privacy(saved, false)
    }

    pub fn with_privacy(saved: SavedTab, private: bool) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            saved: RefCell::new(saved),
            view: Default::default(),
            private,
            last_shown: Cell::new(Instant::now()),
            unloaded: Default::default(),
        }
    }

    pub fn internal_title(uri: &str, private: bool) -> Option<&'static str> {
        use crate::i18n::tr;
        match uri {
            bitter_core::session::HOME_URI => {
                Some(tr(if private { "Private Tab" } else { "New Tab" }))
            }
            "bitter://history" => Some(tr("History")),
            "bitter://bookmarks" => Some(tr("Bookmarks")),
            _ => None,
        }
    }

    /// The page, while the tab has one.
    pub fn view(&self) -> Option<Rc<TabView>> {
        self.view.borrow().clone()
    }

    /// The page, if `web` is still its engine view. Signals of a view that
    /// was unloaded can arrive after its tab moved on to a new one.
    pub fn view_for(&self, web: &WebView) -> Option<Rc<TabView>> {
        self.view().filter(|view| view.web == *web)
    }

    pub fn has_view(&self) -> bool {
        self.view.borrow().is_some()
    }

    /// Gives the tab its page. Returns the back and forward list and mute
    /// state it had when it was unloaded, if it was.
    pub fn attach(&self, view: Rc<TabView>) -> Option<(Option<WebViewSessionState>, bool)> {
        *self.view.borrow_mut() = Some(view);
        self.unloaded
            .borrow_mut()
            .take()
            .map(|unloaded| (unloaded.history, unloaded.muted))
    }

    /// Takes the page away and keeps what is needed to load it again.
    pub fn detach(&self) -> Option<Rc<TabView>> {
        let view = self.view.borrow_mut().take()?;
        *self.unloaded.borrow_mut() = Some(Unloaded {
            history: view.web.session_state(),
            muted: view.web.is_muted(),
        });
        Some(view)
    }

    /// Whether the tab's page was unloaded to save memory.
    pub fn is_unloaded(&self) -> bool {
        self.unloaded.borrow().is_some()
    }

    /// Whether an unloaded tab will come back muted.
    pub fn unloaded_muted(&self) -> bool {
        self.unloaded
            .borrow()
            .as_ref()
            .is_some_and(|unloaded| unloaded.muted)
    }

    /// Mutes or unmutes an unloaded tab for when it loads again. Returns
    /// the new state, or `None` when the tab is not unloaded.
    pub fn toggle_unloaded_muted(&self) -> Option<bool> {
        let mut unloaded = self.unloaded.borrow_mut();
        let unloaded = unloaded.as_mut()?;
        unloaded.muted = !unloaded.muted;
        Some(unloaded.muted)
    }

    pub fn mark_shown(&self, now: Instant) {
        self.last_shown.set(now);
    }

    /// How long nobody has looked at the tab.
    pub fn idle_for(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.last_shown.get())
    }

    pub fn saved(&self) -> SavedTab {
        self.saved.borrow().clone()
    }

    pub fn update(&self, uri: &str, title: &str) {
        // The current tab may display a file even though snapshots exclude it.
        let mut saved = self.saved.borrow_mut();
        saved.uri = uri.to_owned();
        saved.title = title.to_owned();
    }

    /// The id of the sidebar folder that holds the tab.
    pub fn folder(&self) -> Option<String> {
        self.saved.borrow().folder.clone()
    }

    pub fn set_folder(&self, folder: Option<String>) {
        self.saved.borrow_mut().folder = folder;
    }

    pub fn uri(&self) -> String {
        self.saved.borrow().uri.clone()
    }

    pub fn title(&self) -> String {
        // A background tab can remain unloaded indefinitely. Localize its
        // browser-owned title without changing saved data or website titles.
        let saved = self.saved.borrow();
        Self::internal_title(&saved.uri, self.private)
            .unwrap_or(&saved.title)
            .to_owned()
    }
}

impl TabView {
    pub fn new(engine: Engine, settings: &webkit6::Settings, retry: impl Fn() + 'static) -> Self {
        let content = UserContentManager::new();
        super::selects::install(&content);
        let builder = WebView::builder()
            .settings(settings)
            .user_content_manager(&content)
            .hexpand(true)
            .vexpand(true);
        let web = match engine {
            Engine::Session(session) => builder.network_session(session).build(),
            Engine::Related(opener) => builder.related_view(opener).build(),
        };
        let pages = gtk4::Stack::new();
        let problem = adw::StatusPage::builder().css_classes(["compact"]).build();
        let button = gtk4::Button::builder()
            .label(crate::i18n::tr("Try Again"))
            .halign(gtk4::Align::Center)
            .css_classes(["pill", "suggested-action"])
            .build();
        button.connect_clicked(move |_| retry());
        let problem_action = gtk4::Button::builder()
            .halign(gtk4::Align::Center)
            .visible(false)
            .css_classes(["pill"])
            .build();
        let actions = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(12)
            .halign(gtk4::Align::Center)
            .build();
        actions.append(&button);
        actions.append(&problem_action);
        problem.set_child(Some(&actions));
        let alternative: Alternative = Rc::default();
        let pending = alternative.clone();
        problem_action.connect_clicked(move |_| {
            let action = pending.borrow_mut().take();
            if let Some(action) = action {
                action();
            }
        });
        let scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .child(&problem)
            .build();
        pages.add_named(&web, Some("website"));
        pages.add_named(&scroll, Some("problem"));
        let permissions = PermissionBar::new();
        let column = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        column.append(&permissions.revealer);
        let dock = gtk4::Paned::builder()
            .orientation(gtk4::Orientation::Vertical)
            .start_child(&pages)
            .resize_start_child(true)
            .shrink_start_child(false)
            .resize_end_child(false)
            .shrink_end_child(false)
            .wide_handle(false)
            .vexpand(true)
            .css_classes(["inspector-dock"])
            .build();
        column.append(&dock);
        let link_status = gtk4::Label::builder()
            .halign(gtk4::Align::Start)
            .valign(gtk4::Align::End)
            .ellipsize(gtk4::pango::EllipsizeMode::Middle)
            .max_width_chars(90)
            .can_target(false)
            .visible(false)
            .css_classes(["link-status"])
            .build();
        let root = gtk4::Overlay::builder().child(&column).build();
        root.add_overlay(&link_status);
        // WebKit reports no target when the pointer leaves the page.
        let motion = gtk4::EventControllerMotion::new();
        let weak_status = link_status.downgrade();
        motion.connect_leave(move |_| {
            if let Some(status) = weak_status.upgrade() {
                status.set_visible(false);
            }
        });
        web.add_controller(motion);
        Self {
            root,
            pages,
            dock,
            placing_inspector: Rc::default(),
            stylesheets: super::stylesheets::Stylesheets::watch(&web),
            web,
            content,
            permissions,
            link_status,
            problem,
            problem_action,
            alternative,
            upgrades: RefCell::default(),
            opener: RefCell::default(),
            filter_state: Cell::new(None),
            https_filter: Cell::new(0),
            failed: Cell::new(false),
            cancelled: Cell::new(false),
            redirect_refused: Cell::new(false),
            certificate_failed: Cell::new(false),
            empty_error: Cell::new(false),
            visited: Cell::new(false),
            page: RefCell::default(),
            arrived: Cell::new(false),
            visited_before: Cell::new(false),
            begun: Cell::new(true),
            stop_due: Cell::new(false),
            retry_online: Cell::new(false),
            requested: RefCell::new(String::new()),
            listed_sites: RefCell::default(),
            refresh_due: Cell::new(false),
            writing: Cell::new(false),
            next_page: RefCell::default(),
            diagnostics: Default::default(),
            recording: Default::default(),
            panels: Default::default(),
            agent: Default::default(),
        }
    }

    /// Shows where a hovered link goes, or hides the address.
    pub fn show_link(&self, uri: Option<&str>) {
        match uri {
            Some(uri) if !uri.is_empty() => {
                self.link_status.set_label(uri);
                self.link_status.set_visible(true);
            }
            _ => self.link_status.set_visible(false),
        }
    }

    /// Adds a second button to the problem page, such as opening a site
    /// over HTTP. Cleared by the next problem or load.
    pub fn set_alternative(&self, label: &str, action: impl Fn() + 'static) {
        self.problem_action.set_label(label);
        self.problem_action.set_visible(true);
        self.alternative.replace(Some(Box::new(action)));
    }

    pub fn loading_started(&self) {
        self.failed.set(false);
        self.cancelled.set(false);
        self.redirect_refused.set(false);
        self.certificate_failed.set(false);
        self.empty_error.set(false);
        if self.arrived.replace(false) {
            self.visited_before.set(self.visited.get());
        }
        self.visited.set(false);
        self.begun.set(true);
        self.retry_online.set(false);
        self.clear_alternative();
        self.show_link(None);
        self.pages.set_visible_child_name("website");
    }

    /// The page at `uri` is on the screen now, in place of the one before.
    pub fn page_arrived(&self, uri: &str) {
        self.arrived.set(true);
        self.page_moved(uri);
    }

    /// The load ended before its page arrived: the one before stays.
    pub fn page_stays(&self) {
        self.arrived.set(true);
        self.visited.set(self.visited_before.get());
        // Without a page before, Reload asks for the stopped one again.
        let page = self.page.borrow();
        if !page.is_empty() {
            *self.requested.borrow_mut() = page.clone();
        }
    }

    /// The page on the screen changed its own address.
    pub fn page_moved(&self, uri: &str) {
        *self.page.borrow_mut() = uri.to_owned();
        *self.requested.borrow_mut() = uri.to_owned();
    }

    /// The address of the page on the screen, or what the engine names when
    /// no page arrived yet.
    pub fn page_address(&self) -> String {
        let page = self.page.borrow();
        if page.is_empty() {
            self.web.uri().map(Into::into).unwrap_or_default()
        } else {
            page.clone()
        }
    }

    fn clear_alternative(&self) {
        self.problem_action.set_visible(false);
        self.alternative.replace(None);
    }

    /// The title of the problem page, while it is shown.
    #[cfg(test)]
    pub fn problem_title(&self) -> Option<String> {
        (self.pages.visible_child_name().as_deref() == Some("problem"))
            .then(|| self.problem.title().to_string())
    }

    /// The description of the problem page, while it is shown.
    #[cfg(test)]
    pub fn problem_description(&self) -> Option<String> {
        (self.pages.visible_child_name().as_deref() == Some("problem"))
            .then(|| self.problem.description().map(|text| text.to_string()))
            .flatten()
    }

    /// Presses the problem page's button, as a person would.
    #[cfg(test)]
    pub fn choose_alternative(&self) {
        self.problem_action.emit_clicked();
    }

    pub fn show_problem(&self, title: &str, description: &str, icon: &str) {
        self.failed.set(true);
        self.clear_alternative();
        self.show_link(None);
        self.problem.set_title(title);
        self.problem
            .set_description(Some(&gtk4::glib::markup_escape_text(description)));
        self.problem.set_icon_name(Some(icon));
        self.pages.set_visible_child_name("problem");
    }
}

#[cfg(test)]
mod tests {
    use super::Tab;
    use bitter_core::session::SavedTab;

    #[test]
    fn tab_round_trips_its_saved_uri_and_title() {
        let tab = Tab::new(SavedTab {
            uri: "https://example.test/".into(),
            title: "Example".into(),
            folder: None,
        });
        assert_eq!(tab.uri(), "https://example.test/");
        assert_eq!(tab.title(), "Example");
        tab.update("https://example.test/other", "Other title");
        assert_eq!(tab.uri(), "https://example.test/other");
        assert_eq!(tab.title(), "Other title");
        assert_eq!(
            tab.saved(),
            SavedTab {
                uri: "https://example.test/other".into(),
                title: "Other title".into(),
                folder: None,
            }
        );
        // Every tab has a unique id.
        assert_ne!(tab.id, Tab::new(SavedTab::new("https://a.test/", "A")).id);
    }

    #[gtk4::test]
    fn problem_pages_replace_the_site_until_the_next_load() {
        use super::*;
        let _guard = crate::test_support::gtk_lock();
        adw::init().unwrap();
        let session = NetworkSession::new_ephemeral();
        let retries = Rc::new(Cell::new(0));
        let counted = retries.clone();
        let view = TabView::new(
            Engine::Session(&session),
            &webkit6::Settings::new(),
            move || counted.set(counted.get() + 1),
        );
        assert_eq!(view.pages.visible_child_name().as_deref(), Some("website"));
        assert!(!view.failed.get());

        view.show_link(Some("https://example.test/next"));
        assert!(view.link_status.is_visible());
        assert_eq!(view.link_status.label(), "https://example.test/next");
        view.show_link(Some(""));
        assert!(!view.link_status.is_visible());
        view.show_link(Some("https://example.test/next"));

        view.show_problem(
            "Could not load",
            "Check <your> connection",
            "network-error-symbolic",
        );
        assert!(view.failed.get());
        assert!(!view.link_status.is_visible(), "the link preview is stale");
        assert_eq!(view.pages.visible_child_name().as_deref(), Some("problem"));
        assert_eq!(view.problem.title(), "Could not load");
        assert_eq!(
            view.problem.description().as_deref(),
            Some("Check &lt;your&gt; connection")
        );
        assert!(!view.problem_action.is_visible());

        let chosen = Rc::new(Cell::new(0));
        let counted = chosen.clone();
        view.set_alternative("Continue", move || counted.set(counted.get() + 1));
        assert!(view.problem_action.is_visible());
        assert_eq!(view.problem_action.label().as_deref(), Some("Continue"));
        view.problem_action.emit_clicked();
        view.problem_action.emit_clicked();
        assert_eq!(chosen.get(), 1, "the alternative runs once");

        view.certificate_failed.set(true);
        view.cancelled.set(true);
        view.visited.set(true);
        view.set_alternative("Continue", || {});
        view.loading_started();
        assert!(!view.failed.get());
        assert!(!view.certificate_failed.get());
        assert!(!view.cancelled.get());
        assert!(!view.visited.get());
        assert!(!view.problem_action.is_visible());
        assert_eq!(view.pages.visible_child_name().as_deref(), Some("website"));
        assert_eq!(retries.get(), 0);

        // A pop-up shares its opener's engine.
        let popup = TabView::new(Engine::Related(&view.web), &webkit6::Settings::new(), || {});
        assert!(popup.opener.borrow().is_none());
        assert!(popup.root.child().is_some());
    }
}

#[test]
fn restored_titles_follow_browser_language_before_loading() {
    use bitter_core::session::HOME_URI;
    let tab = Tab::new(SavedTab::new("bitter://history", "Histórico"));
    assert_eq!(tab.title(), "History");
    assert!(!tab.has_view());
    let private = Tab::with_privacy(SavedTab::new(HOME_URI, "New Tab"), true);
    assert_eq!(private.title(), "Private Tab");
    let site = Tab::new(SavedTab::new("https://example.org/", "Histórico"));
    assert_eq!(site.title(), "Histórico");
}
