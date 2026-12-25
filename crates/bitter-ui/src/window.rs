use crate::chrome::Chrome;
use crate::command_palette::CommandPalette;
use crate::commands;
use crate::content_blocking::ContentBlocker;
use crate::downloads::Downloads;
use crate::find_bar::FindBar;
use crate::https_only;
use crate::internal_pages::{self, ListKind, Look};
use crate::preferences::{self, PreferenceState};
use crate::profile_session::{ProfileData, ProfileHost};
use crate::session_writer::SessionWriter;
use crate::sidebar::{Sidebar, tab_item::TabEvent, tab_list::Row};
use crate::suggestion_worker::SuggestionWorker;
use crate::toolbar::{Toolbar, omnibar::Security};
use crate::webview::context_menu::{self, MenuActions};
use crate::webview::permissions::{self, Prompt, Request};
use crate::webview::tab::{Engine, Tab, TabView};
use bitter_core::config::Preferences;
use bitter_core::inspector_layout::InspectorLayout;
use bitter_core::keybindings::KeyBindings;
use bitter_core::new_tab::NewTabPage;
use bitter_core::records::{Permission, SiteSettings, ZoomLevels, site_origin};
use bitter_core::session::{
    self, FolderColor, HOME_URI, MAX_FOLDERS, MAX_PINS, MAX_TABS, SavedFolder, SavedPin, SavedTab,
    SavedWorkspace, Session, WorkspaceId,
};
use bitter_core::{bookmarks::Bookmarks, config::SearchEngine, history::History};
use customize::changed_shortcuts;
use gtk4::{gio, glib, prelude::*};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::{Rc, Weak};
use std::time::Duration;
use webkit6::prelude::*;

mod console_panel;
mod customize;
mod hooks;
mod inspector;
mod organize;
mod panel_list;
mod panels;
use organize::{display_order, sidebar_rows};
mod automation;
mod automation_capture;
mod automation_input;
mod automation_net;
mod automation_state;
mod automation_video;
mod site_info;
mod split;
mod storage_panel;
mod suggestions;
mod unload;
mod web;
mod window_state;

const MAX_CLOSED_TABS: usize = 20;
/// The file of the profile's cookies, in its website data directory.
pub(crate) const COOKIES_FILE: &str = "cookies.sqlite";

pub struct BitterWindow {
    window: adw::ApplicationWindow,
    browser: Rc<Browser>,
}

#[derive(Default)]
struct WorkspaceTabs {
    tabs: Vec<Rc<Tab>>,
    selected: usize,
    /// The sidebar folders, in display order. Their tabs come first in
    /// `tabs`, folder by folder, and the tabs outside folders after them.
    folders: Vec<SavedFolder>,
}

/// A tab to open.
struct NewTab<'a> {
    uri: &'a str,
    title: &'a str,
    /// Where in the workspace; the end when `None`.
    index: Option<usize>,
    foreground: bool,
    private: bool,
    /// The sidebar folder it opens in.
    folder: Option<String>,
}

struct ClosedTab {
    workspace: WorkspaceId,
    index: usize,
    tab: Rc<Tab>,
}

struct Browser {
    window: glib::WeakRef<adw::ApplicationWindow>,
    stack: gtk4::Stack,
    /// The page area: the stack on the left and the split view's right pane.
    panes: gtk4::Paned,
    /// Holds the page of the split view's right tab.
    side: adw::Bin,
    /// The two tabs shown side by side, if any.
    split: RefCell<Option<split::Split>>,
    /// Whether the divider of this split view was placed in the middle.
    panes_sized: Cell<bool>,
    /// Set while a selection arranges the panes and moves the focus.
    arranging_panes: Cell<bool>,
    toolbar: Toolbar,
    sidebar: Sidebar,
    photo: crate::profiles_dialog::Photo,
    palette: CommandPalette,
    feedback: adw::ToastOverlay,
    downloads: Rc<Downloads>,
    find: Rc<FindBar>,
    fullscreen: Cell<bool>,
    chrome: Rc<Chrome>,
    window_state: Option<gio::Settings>,
    page_fullscreen: Cell<bool>,
    zoom_toast: RefCell<Option<adw::Toast>>,
    zoom_levels: RefCell<ZoomLevels>,
    /// The keyboard shortcuts the person changed.
    key_bindings: RefCell<KeyBindings>,
    /// What a new tab shows.
    new_tab_page: RefCell<NewTabPage>,
    /// Where Bitter DevTools docks and how much room it takes.
    inspector_layout: RefCell<InspectorLayout>,
    /// The pending save of the inspector's size while its handle moves.
    inspector_save: Cell<Option<glib::SourceId>>,
    /// Site icons as `data:` addresses for internal pages, by page address.
    favicons: RefCell<HashMap<String, String>>,
    history: History,
    bookmarks: Bookmarks,
    preferences: PreferenceState,
    network: webkit6::NetworkSession,
    /// The engine session of private tabs, while any is open.
    private_network: RefCell<Option<webkit6::NetworkSession>>,
    web_settings: webkit6::Settings,
    blocker: Rc<ContentBlocker>,
    sites: RefCell<SiteSettings>,
    /// Hosts the user chose to open over HTTP in HTTPS-only mode, this session.
    insecure_allowed: Rc<RefCell<HashSet<String>>>,
    /// The content filter that makes HTTPS-only mode upgrade pages.
    https: web::HttpsFilter,
    menu_actions: OnceCell<MenuActions>,
    workspaces: RefCell<[WorkspaceTabs; 5]>,
    /// Quick-access pins, shared by all workspaces of the profile.
    pins: RefCell<Vec<SavedPin>>,
    /// Lists and switches profiles; absent in tests of a single window.
    host: Option<Rc<dyn ProfileHost>>,
    workspace: Cell<WorkspaceId>,
    selecting: Cell<bool>,
    closed: RefCell<VecDeque<ClosedTab>>,
    writer: RefCell<Option<SessionWriter>>,
    suggestions: Option<SuggestionWorker>,
    history_failed: Cell<bool>,
    session_failed: Cell<bool>,
    /// Whether the system reports a network connection.
    online: Cell<bool>,
    /// What automation keeps for the whole window.
    agent: automation::AgentState,
    /// Messages shown as toasts, so tests can read them.
    #[cfg(test)]
    toasts: RefCell<Vec<String>>,
}

impl BitterWindow {
    pub fn new(
        app: &adw::Application,
        profile: &ProfileData,
        history: History,
        bookmarks: Bookmarks,
        config: PreferenceState,
        host: Option<Rc<dyn ProfileHost>>,
    ) -> Self {
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Bitter Browser")
            .default_width(1200)
            .default_height(800)
            .build();
        // Builder `css_classes` would replace the window's default `background`
        // class, leaving the content area unpainted and text colors unset.
        window.add_css_class("browser-chrome");
        let window_state = window_state::load(&window);
        // The profile's shortcuts, before the widgets that show them.
        let (key_bindings, bindings_error) = KeyBindings::open(profile.store("shortcuts.json"));
        if let Some(error) = bindings_error {
            tracing::warn!("Could not read the keyboard shortcuts: {error}");
        }
        commands::set_changed(changed_shortcuts(&key_bindings));
        let (new_tab_page, new_tab_error) = NewTabPage::open(profile.store("new-tab.json"));
        if let Some(error) = new_tab_error {
            tracing::warn!("Could not read the New Tab settings: {error}");
        }
        let (inspector_layout, layout_error) =
            InspectorLayout::open(profile.store("inspector.json"));
        if let Some(error) = layout_error {
            tracing::warn!("Could not read the inspector layout: {error}");
        }
        let sidebar = Sidebar::new(profile.store("quick-access.json"));
        let photo =
            crate::profiles_dialog::Photo::load(profile.store("avatar.png"), sidebar.avatar());
        let toolbar = Toolbar::new();
        let stack = gtk4::Stack::builder()
            .hexpand(true)
            .vexpand(true)
            .transition_type(gtk4::StackTransitionType::Crossfade)
            .transition_duration(140)
            .build();
        let (panes, side) = split::panes(&stack);
        let find = FindBar::new();
        let chrome = Chrome::new(
            sidebar.widget(),
            toolbar.widget(),
            toolbar.progress(),
            find.widget(),
            panes.upcast_ref(),
            window_state
                .as_ref()
                .is_none_or(|settings| settings.boolean("sidebar-visible")),
        );
        chrome.hold_toolbar_while_focused(toolbar.omnibar().widget());
        let feedback = adw::ToastOverlay::new();
        feedback.set_child(Some(chrome.widget()));
        window.set_content(Some(&feedback));

        if config.borrow().is_err() {
            feedback.add_toast(
                adw::Toast::builder()
                    .title(crate::i18n::tr(
                        "Settings could not be loaded. Defaults are active.",
                    ))
                    .button_label(crate::i18n::tr("Preferences"))
                    .action_name("win.preferences")
                    .timeout(0)
                    .build(),
            );
        }

        let mut writer = None;
        let mut restored = Session::default();
        {
            let store = profile.store("session.json");
            match session::load_from(&store) {
                Ok(snapshot) => {
                    restored = snapshot;
                    if !preferences::current(&config).restore_session {
                        restored.retain_pinned();
                    }
                    writer = SessionWriter::new(store)
                        .map_err(|error| {
                            tracing::warn!("Could not start session writer: {error}");
                            feedback.add_toast(adw::Toast::new(crate::i18n::tr(
                                "Session changes could not be saved.",
                            )));
                        })
                        .ok();
                }
                Err(error) => {
                    tracing::warn!("Could not restore session: {error}");
                    feedback.add_toast(
                        adw::Toast::builder()
                            .timeout(0)
                            .title(crate::i18n::tr(
                                "Could not restore session. The saved file was preserved.",
                            ))
                            .build(),
                    );
                }
            }
        }
        let (zoom_levels, zoom_error) = ZoomLevels::open(profile.store("zoom.json"));
        if let Some(error) = zoom_error {
            tracing::warn!("Could not read saved zoom levels: {error}");
        }
        let network = if profile.web_data_in_memory {
            webkit6::NetworkSession::new_ephemeral()
        } else {
            for error in bitter_core::paths::remove_storage_without_data(std::path::Path::new(
                &profile.web_data_dir,
            )) {
                tracing::warn!("Could not remove an empty site storage: {error}");
            }
            webkit6::NetworkSession::new(Some(&profile.web_data_dir), Some(&profile.web_cache_dir))
        };
        if let Some(data) = network.website_data_manager() {
            data.set_favicons_enabled(true);
        }
        // The engine keeps cookies in memory only unless it is given a
        // file: without it, every sign-in ended with the browser.
        if !profile.web_data_in_memory
            && let Some(cookies) = network.cookie_manager()
        {
            cookies.set_persistent_storage(
                &std::path::Path::new(&profile.web_data_dir)
                    .join(COOKIES_FILE)
                    .to_string_lossy(),
                webkit6::CookiePersistentStorage::Sqlite,
            );
        }
        let initial = preferences::current(&config);
        let web_settings = webkit6::Settings::new();
        web_settings.set_enable_webrtc(true);
        web_settings.set_enable_media_stream(true);
        web_settings.set_enable_back_forward_navigation_gestures(true);
        web_settings.set_enable_developer_extras(false);
        let (sites, sites_error) = SiteSettings::open(profile.store("site-settings.json"));
        if let Some(error) = sites_error {
            tracing::warn!("Could not read site permissions: {error}");
        }
        // Grants that were not used for 90 days are forgotten.
        let mut sites = sites;
        match sites.prune_expired(glib::real_time() / 1_000_000) {
            Ok(0) => {}
            Ok(expired) => tracing::info!("Forgot {expired} unused site permissions"),
            Err(error) => tracing::warn!("Could not forget expired site permissions: {error}"),
        }
        let blocker = ContentBlocker::new(&profile.compiled_filters, profile.filter_lists.clone());
        blocker.set_exceptions(sites.unblocked());
        let downloads = Downloads::new(&feedback, config.clone(), profile.store("downloads.json"));
        downloads.attach(&network);
        toolbar.pack_end(downloads.widget());
        let browser = Rc::new(Browser {
            window: window.downgrade(),
            palette: CommandPalette::new(&window),
            stack,
            panes,
            side,
            split: Default::default(),
            panes_sized: Cell::new(false),
            arranging_panes: Cell::new(false),
            toolbar,
            sidebar,
            photo,
            feedback,
            downloads,
            find,
            fullscreen: Cell::new(false),
            chrome,
            window_state: window_state.clone(),
            page_fullscreen: Cell::new(false),
            zoom_toast: Default::default(),
            zoom_levels: RefCell::new(zoom_levels),
            key_bindings: RefCell::new(key_bindings),
            new_tab_page: RefCell::new(new_tab_page),
            inspector_layout: RefCell::new(inspector_layout),
            inspector_save: Cell::default(),
            favicons: Default::default(),
            history,
            bookmarks,
            preferences: config,
            network,
            private_network: RefCell::new(None),
            web_settings,
            blocker,
            sites: RefCell::new(sites),
            insecure_allowed: Default::default(),
            https: Default::default(),
            menu_actions: OnceCell::new(),
            workspaces: Default::default(),
            pins: RefCell::new(std::mem::take(&mut restored.pins)),
            host,
            workspace: Cell::new(restored.workspace),
            selecting: Cell::new(false),
            closed: Default::default(),
            writer: RefCell::new(writer),
            suggestions: SuggestionWorker::new(
                profile.history_db.clone(),
                profile.bookmarks_db.clone(),
                Some(profile.key.clone()),
            )
            .map_err(|error| tracing::warn!("Could not start address suggestions: {error}"))
            .ok(),
            history_failed: Cell::new(false),
            session_failed: Cell::new(false),
            online: Cell::new(gio::NetworkMonitor::default().is_network_available()),
            agent: Default::default(),
            #[cfg(test)]
            toasts: Default::default(),
        });
        browser.connect(app, &window);
        browser.apply_preferences(initial);
        browser.sidebar.set_profile(&profile.name, profile.color);
        for (workspace, saved) in WorkspaceId::ALL.into_iter().zip(restored.workspaces) {
            // Folders first: tabs are placed by the folder they name.
            let split = saved.valid_split();
            browser.workspaces.borrow_mut()[workspace.index()].folders = saved.folders;
            for tab in saved.tabs {
                browser.insert(workspace, Rc::new(Tab::new(tab)), None);
            }
            if let Some(split) = split {
                browser.restore_split(workspace, split);
            }
            browser.workspaces.borrow_mut()[workspace.index()].selected = saved.selected;
            browser.arrange(workspace);
        }
        browser.sync_pins();
        browser.show_workspace(restored.workspace);
        {
            let browser = browser.clone();
            window.connect_close_request(move |window| {
                if let Some(settings) = &window_state {
                    window_state::save(window, settings);
                }
                browser.save_snapshot();
                if let Some(mut writer) = browser.writer.borrow_mut().take() {
                    writer.finish();
                }
                glib::Propagation::Proceed
            });
        }
        Self { window, browser }
    }

    /// Runs the calls of an automation client on this window.
    pub fn automation_handler(&self) -> crate::automation::Handler {
        let browser = self.browser.clone();
        Rc::new(move |call| {
            let browser = browser.clone();
            Box::pin(async move { browser.automate(call).await })
        })
    }

    /// The cookies the person's sites get, for `hosts` and their
    /// subdomains, as a storage state: what `share_sign_ins` hands to the
    /// `Agent` profile.
    pub fn sign_ins(
        &self,
        hosts: Vec<String>,
    ) -> impl std::future::Future<
        Output = Result<serde_json::Value, bitter_agent::protocol::RpcError>,
    > + 'static {
        let browser = self.browser.clone();
        async move { browser.sign_in_state(&hosts).await }
    }

    /// Shows that a program can control this window.
    pub fn mark_automated(&self, grants: &[bitter_agent::protocol::Grant]) {
        self.window
            .set_title(Some(crate::i18n::tr("Bitter Browser (automation)")));
        self.window.add_css_class("automated");
        self.notify(&automation::notice(grants));
        self.browser.agent.grants.replace(grants.to_vec());
        self.browser.begin_automation();
    }

    /// Lets the first tab a program opens replace the start tab, while
    /// nothing was loaded in it: one page and one web process fewer.
    pub fn offer_start_tab(&self) {
        self.browser.agent.start_tab_free.set(true);
    }

    /// Shows that a program controls this window by the person's leave:
    /// their own window, with their profile, until they or the program
    /// end it.
    pub fn mark_attached(&self) {
        self.window
            .set_title(Some(crate::i18n::tr("Bitter Browser (automation)")));
        self.window.add_css_class("automated");
        self.notify(crate::i18n::tr(
            "Automation is on: a program can see and use the tabs of this window, with your \
             profile, until you close the window or the program ends it.",
        ));
        self.browser.agent.grants.replace(Vec::new());
        self.browser.begin_automation();
    }

    /// Ends what `mark_attached` began: the window is the person's alone
    /// again.
    pub fn unmark_automated(&self) {
        self.window.set_title(Some("Bitter Browser"));
        self.window.remove_css_class("automated");
        self.browser.end_automation();
        self.notify(crate::i18n::tr(
            "Automation ended: no program controls this window.",
        ));
    }

    /// Gives the window the web process extension, so network rules of a
    /// client hold for every request.
    pub fn use_web_extension(&self, extension: Rc<crate::automation::webext::WebExtension>) {
        self.browser.agent.net.extension.replace(Some(extension));
    }

    /// Says how input reaches pages: as real input when the display is
    /// the browser's own, and which folder uploads may come from.
    pub fn configure_automation_input(
        &self,
        own_display: bool,
        uploads: Option<std::path::PathBuf>,
    ) {
        self.browser.agent.input.real.set(own_display);
        self.browser.agent.input.uploads.replace(uploads);
    }

    /// Limits what an automation client may load to these hosts and
    /// their subdomains.
    pub fn limit_automation_to(&self, hosts: Vec<String>) {
        self.browser.agent.hosts.replace(Some(hosts));
    }

    /// Keeps what an automation client loads away from these hosts and
    /// their subdomains.
    pub fn block_automation_hosts(&self, hosts: Vec<String>) {
        self.browser.agent.blocked_hosts.replace(hosts);
    }

    pub fn present(&self) {
        self.window.present();
    }

    /// The window itself, for its actions.
    pub fn widget(&self) -> &adw::ApplicationWindow {
        &self.window
    }

    /// Saves the session and closes the window for good.
    pub fn close(&self) {
        self.window.close();
        self.window.destroy();
    }

    /// Asks the person a question in this window.
    pub fn ask(&self, question: &adw::AlertDialog) {
        question.present(Some(&self.window));
    }

    /// Shows a short message in the window.
    pub fn notify(&self, message: &str) {
        self.browser.toast(message);
    }

    /// The messages shown so far, oldest first.
    #[cfg(test)]
    pub fn shown_messages(&self) -> Vec<String> {
        self.browser.toasts.borrow().clone()
    }

    /// Whether the engine keeps the sites' data of this window in memory.
    #[cfg(test)]
    pub fn web_data_in_memory(&self) -> bool {
        self.browser.network.is_ephemeral()
    }

    #[cfg(test)]
    pub fn profile_label(&self) -> Option<String> {
        self.browser.sidebar.profile_label()
    }

    #[cfg(test)]
    pub fn add_bookmark(&self, uri: &str) {
        self.browser.bookmarks.add_bookmark(uri, None).unwrap();
    }

    #[cfg(test)]
    pub fn bookmark_count(&self) -> i64 {
        self.browser.bookmarks.count().unwrap()
    }

    /// The addresses of the tabs of the workspace on the screen.
    #[cfg(test)]
    pub fn open_addresses(&self) -> Vec<String> {
        let workspaces = self.browser.workspaces.borrow();
        workspaces[self.browser.workspace.get().index()]
            .tabs
            .iter()
            .map(|tab| tab.uri())
            .collect()
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.window.is_visible()
    }

    /// Shows a new name or color for the window's profile.
    pub fn set_profile(&self, name: &str, color: u8) {
        self.browser.sidebar.set_profile(name, color);
    }
}

impl Browser {
    fn connect(self: &Rc<Self>, app: &adw::Application, window: &adw::ApplicationWindow) {
        self.install_inspector_keys(window);
        let weak = Rc::downgrade(self);
        self.sidebar.tab_list().connect_selected(move |id| {
            if let Some(browser) = weak.upgrade()
                && !browser.selecting.get()
            {
                browser.select_id(id);
            }
        });
        let weak = Rc::downgrade(self);
        self.sidebar.tab_list().connect_activated(move |id| {
            // The list keeps the keyboard after a click on a row.
            if let Some(browser) = weak.upgrade()
                && let Some(view) = browser
                    .active()
                    .filter(|tab| tab.id == id)
                    .and_then(|tab| tab.view())
            {
                view.web.grab_focus();
            }
        });
        let weak = Rc::downgrade(self);
        self.sidebar.workspace().connect_selected(move |workspace| {
            if let Some(browser) = weak.upgrade()
                && !browser.selecting.get()
            {
                browser.show_workspace(workspace);
            }
        });
        self.sidebar
            .new_tab_button()
            .set_action_name(Some("win.new_tab"));
        let weak = Rc::downgrade(self);
        self.palette.connect_command_activated(move |command| {
            if let Some(browser) = weak.upgrade() {
                browser.command(command);
            }
        });

        for command in commands::COMMANDS {
            let id = command.id;
            let action = gio::SimpleAction::new(id, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(browser) = weak.upgrade() {
                    browser.command(id);
                }
            });
            window.add_action(&action);
        }
        self.apply_shortcuts(app);
        // Ctrl+1 to Ctrl+8 pick a tab by position; Ctrl+9 picks the last one.
        let select_tab = gio::SimpleAction::new("select_tab", Some(glib::VariantTy::INT32));
        let weak = Rc::downgrade(self);
        select_tab.connect_activate(move |_, parameter| {
            if let Some(browser) = weak.upgrade()
                && let Some(position) = parameter.and_then(|value| value.get::<i32>())
            {
                browser.select_position(position);
            }
        });
        window.add_action(&select_tab);
        for position in 1..=9 {
            app.set_accels_for_action(
                &format!("win.select_tab({position})"),
                &[&format!("<Control>{position}")],
            );
        }
        for verb in TAB_VERBS {
            let action = gio::SimpleAction::new(verb, Some(glib::VariantTy::STRING));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, parameter| {
                if let Some(browser) = weak.upgrade()
                    && let Some(id) = parameter.and_then(|value| value.str())
                {
                    browser.tab_command(verb, id);
                }
            });
            window.add_action(&action);
        }
        // A tab menu's folder items name the tab and the folder.
        let to_folder = gio::SimpleAction::new("tab_to_folder", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        to_folder.connect_activate(move |_, parameter| {
            if let Some(browser) = weak.upgrade()
                && let Some((tab, folder)) = parameter
                    .and_then(|value| value.str())
                    .and_then(|target| target.split_once('\n'))
            {
                browser.move_tab_to_folder(tab, Some(folder));
            }
        });
        window.add_action(&to_folder);
        for verb in organize::FOLDER_VERBS {
            let action = gio::SimpleAction::new(verb, Some(glib::VariantTy::STRING));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, parameter| {
                if let Some(browser) = weak.upgrade()
                    && let Some(id) = parameter.and_then(|value| value.str())
                {
                    browser.folder_command(verb, id);
                }
            });
            window.add_action(&action);
        }
        for verb in organize::PIN_VERBS {
            let action = gio::SimpleAction::new(verb, Some(glib::VariantTy::INT32));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, parameter| {
                if let Some(browser) = weak.upgrade()
                    && let Some(index) = parameter
                        .and_then(|value| value.get::<i32>())
                        .and_then(|index| usize::try_from(index).ok())
                {
                    browser.pin_command(verb, index);
                }
            });
            window.add_action(&action);
        }
        let weak = Rc::downgrade(self);
        self.sidebar
            .tab_list()
            .connect_folder_activated(move |workspace, folder| {
                if let Some(browser) = weak.upgrade() {
                    browser.toggle_folder(workspace, folder);
                }
            });
        let weak = Rc::downgrade(self);
        self.sidebar
            .pins()
            .connect_activated(move |index, new_tab| {
                if let Some(browser) = weak.upgrade() {
                    browser.open_pin(index, new_tab);
                }
            });
        let open_uri = gio::SimpleAction::new("open_uri", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        open_uri.connect_activate(move |_, parameter| {
            let Some(browser) = weak.upgrade() else {
                return;
            };
            match parameter
                .and_then(|value| value.str())
                .and_then(external_uri)
            {
                Some(uri) => {
                    browser.new_tab(browser.workspace.get(), &uri, true);
                }
                None => browser.toast(crate::i18n::tr("This address scheme is unavailable.")),
            }
        });
        window.add_action(&open_uri);
        let keys = gtk4::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape
                && let Some(browser) = weak.upgrade()
                && let Some(tab) = browser.active()
                && let Some(view) = tab.view()
                && view.web.is_loading()
            {
                browser.stop_loading(&view);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        // The web view can consume F11 and Escape, so handle full screen keys
        // before it sees them. Page-requested full screen is left to WebKit.
        let escape = gtk4::EventControllerKey::new();
        escape.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        escape.connect_key_pressed(move |_, key, _, modifiers| {
            if key == gtk4::gdk::Key::F11
                && !modifiers.intersects(gtk4::accelerator_get_default_mod_mask())
                && let Some(browser) = weak.upgrade()
                && !browser.page_fullscreen.get()
            {
                browser.set_fullscreen(!browser.fullscreen.get());
                return glib::Propagation::Stop;
            }
            if key == gtk4::gdk::Key::Escape
                && let Some(browser) = weak.upgrade()
                && browser.fullscreen.get()
                && !browser.page_fullscreen.get()
                && !browser.find.is_open()
            {
                browser.set_fullscreen(false);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(escape);
        // Follow the window manager only after it confirmed full screen, so a
        // request it has not applied yet does not restore the chrome.
        let weak = Rc::downgrade(self);
        let confirmed = Cell::new(false);
        window.connect_fullscreened_notify(move |window| {
            if window.is_fullscreen() {
                confirmed.set(true);
            } else if confirmed.replace(false)
                && let Some(browser) = weak.upgrade()
            {
                browser.set_fullscreen(false);
            }
        });
        suggestions::connect(self);
        site_info::connect(self);
        let weak = Rc::downgrade(self);
        gio::NetworkMonitor::default().connect_network_changed(move |_, available| {
            if let Some(browser) = weak.upgrade() {
                browser.network_changed(available);
            }
        });

        let weak = Rc::downgrade(self);
        self.blocker.connect_changed(move || {
            if let Some(browser) = weak.upgrade() {
                browser.apply_filters_everywhere();
            }
        });
        let open = {
            let weak = Rc::downgrade(self);
            move |uri: String, foreground: bool| {
                if let Some(browser) = weak.upgrade() {
                    // A link opened from a private tab stays private.
                    let private = browser.active().is_some_and(|tab| tab.private);
                    browser.new_tab_in(browser.workspace.get(), &uri, foreground, private);
                }
            }
        };
        let weak = Rc::downgrade(self);
        let search = move || {
            if let Some(browser) = weak.upgrade() {
                browser.search_selection();
            }
        };
        let _ = self.menu_actions.set(MenuActions::new(open, search, {
            let weak = Rc::downgrade(self);
            move || {
                if let Some(browser) = weak.upgrade() {
                    browser.inspect_element()
                }
            }
        }));
        if let Some(context) = webkit6::WebContext::default() {
            let weak = Rc::downgrade(self);
            context.connect_initialize_notification_permissions(move |context| {
                if let Some(browser) = weak.upgrade() {
                    browser.sync_notification_permissions(context);
                }
            });
        }

        self.watch_idle_tabs();
        self.watch_panes();

        if self.writer.borrow().is_some() {
            let weak = Rc::downgrade(self);
            glib::timeout_add_local(Duration::from_millis(500), move || {
                let Some(browser) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let result = browser
                    .writer
                    .borrow()
                    .as_ref()
                    .and_then(SessionWriter::newest_result);
                if let Some(result) = result {
                    match result {
                        Ok(()) => browser.session_failed.set(false),
                        Err(error) if !browser.session_failed.replace(true) => {
                            tracing::warn!("Could not save session: {error}");
                            browser.toast(
                                crate::i18n::tr("Session changes could not be saved. Check disk space and profile permissions."),
                            );
                        }
                        Err(_) => {}
                    }
                }
                glib::ControlFlow::Continue
            });
        }
    }

    fn command(self: &Rc<Self>, command: &str) {
        match command {
            "new_tab" => {
                if self.new_tab(self.workspace.get(), HOME_URI, true) {
                    self.focus_address();
                }
            }
            "close_tab" => {
                if let Some(tab) = self.active() {
                    self.close(&tab.id);
                }
            }
            "new_private_tab" => {
                if self.new_tab_in(self.workspace.get(), HOME_URI, true, true) {
                    self.focus_address();
                }
            }
            "close_private_tabs" => self.close_private_tabs(),
            "new_folder" => self.new_folder_dialog(None),
            "pin_tab" => {
                if let Some(tab) = self.active() {
                    self.toggle_pin(&tab);
                }
            }
            "profiles" => self.show_profiles(),
            "reopen_tab" => self.reopen(),
            "close_other_tabs" => {
                if let Some(tab) = self.active() {
                    self.close_others(&tab.id);
                }
            }
            "duplicate_tab" => {
                if let Some(tab) = self.active() {
                    self.duplicate(&tab.id);
                }
            }
            "move_to_other_workspace" => {
                if let Some(tab) = self.active() {
                    self.move_to_other_workspace(&tab.id);
                }
            }
            "workspace_main" => self.show_workspace(WorkspaceId::Main),
            "workspace_second" => self.show_workspace(WorkspaceId::Second),
            "workspace_third" => self.show_workspace(WorkspaceId::Third),
            "workspace_fourth" => self.show_workspace(WorkspaceId::Fourth),
            "workspace_fifth" => self.show_workspace(WorkspaceId::Fifth),
            "toggle_mute" => {
                if let Some(tab) = self.active() {
                    self.toggle_mute(&tab);
                }
            }
            "hard_reload" => self.with_view(|tab, view| {
                if view.failed.get() || tab.uri().starts_with("bitter://") {
                    self.retry(tab, view);
                } else {
                    view.web.reload_bypass_cache();
                }
            }),
            "home" => self.navigate_active(HOME_URI),
            "shortcuts" => self.show_shortcuts(None),
            "about" => self.present_dialog(&crate::dialogs::about()),
            "next_tab" => self.cycle(1),
            "previous_tab" => self.cycle(-1),
            "move_left" => self.reorder(-1),
            "move_right" => self.reorder(1),
            "focus_omnibar" => self.focus_address(),
            "reload" => self.with_view(|tab, view| {
                if view.web.is_loading() && !view.failed.get() {
                    self.stop_loading(view);
                } else {
                    self.retry(tab, view);
                }
            }),
            "refresh" => self.with_view(|tab, view| self.retry(tab, view)),
            "go_back" | "back" => self.with_view(|_, view| view.web.go_back()),
            "go_forward" | "forward" => self.with_view(|_, view| view.web.go_forward()),
            "palette" => self.palette.show(),
            "history" => self.navigate_active("bitter://history"),
            "bookmarks" => self.navigate_active("bitter://bookmarks"),
            "bookmark_page" => self.toggle_bookmark(),
            "edit_bookmark" => {
                if let Some(tab) = self.active() {
                    self.edit_bookmark(&tab.uri());
                }
            }
            "settings" | "preferences" => self.show_preferences_page(preferences::GENERAL),
            "downloads" => self.downloads.show(),
            "find" => {
                if let Some(tab) = self.active() {
                    let view = self.materialize(&tab);
                    if let Some(controller) = view.web.find_controller() {
                        self.find.open(controller);
                    }
                }
            }
            "find_next" | "find_previous" => {
                if self.find.is_open() {
                    self.find.step(command == "find_next");
                } else {
                    self.command("find");
                }
            }
            "zoom_in" => self.zoom(Some(true)),
            "zoom_out" => self.zoom(Some(false)),
            "zoom_reset" => self.zoom(None),
            "fullscreen" => self.set_fullscreen(!self.fullscreen.get()),
            "toggle_sidebar" => {
                if let Some(visible) = self.chrome.toggle_sidebar()
                    && let Some(settings) = &self.window_state
                    && let Err(error) = settings.set_boolean("sidebar-visible", visible)
                {
                    tracing::warn!("Could not save the sidebar state: {error}");
                }
            }
            "zen_mode" => self.toggle_zen_mode(),
            "unload_tabs" => self.unload_inactive_tabs(),
            "split_view" => self.toggle_split(),
            "split_focus" => self.focus_other_pane(),
            "split_swap" => self.swap_split(),
            "print" => self.with_view(|_, view| {
                let print = webkit6::PrintOperation::new(&view.web);
                print.connect_failed(|_, error| tracing::warn!("Printing failed: {error}"));
                print.run_dialog(self.window.upgrade().as_ref());
            }),
            "devtools" => self.toggle_inspector(),
            "diagnostics" => self.diagnostics(None),
            "show_console" => self.diagnostics(Some("console")),
            "show_network" => self.diagnostics(Some("network")),
            "show_storage" => self.diagnostics(Some("storage")),
            "inspect_element" => self.inspect_element(),
            "inspector_side" => self.switch_inspector_side(),
            "clear_data" => {
                if let Some(window) = self.window.upgrade() {
                    let weak = Rc::downgrade(self);
                    preferences::present_clear_data(&window, self.hooks(), move |message| {
                        if let Some(browser) = weak.upgrade() {
                            browser.toast(&message);
                        }
                    });
                }
            }
            "site_permissions" => self.show_preferences_page(preferences::PERMISSIONS),
            "copy_url" => {
                if let Some(tab) = self.active() {
                    self.copy_address(&tab);
                }
            }
            _ => {}
        }
    }

    #[cfg(test)]
    fn palette_is_open(&self) -> bool {
        self.palette.is_open()
    }

    fn active(&self) -> Option<Rc<Tab>> {
        let all = self.workspaces.borrow();
        let group = &all[self.workspace.get().index()];
        group.tabs.get(group.selected).cloned()
    }

    fn tab_position(&self, id: &str) -> Option<(WorkspaceId, usize)> {
        let all = self.workspaces.borrow();
        WorkspaceId::ALL.into_iter().find_map(|workspace| {
            all[workspace.index()]
                .tabs
                .iter()
                .position(|tab| tab.id == id)
                .map(|index| (workspace, index))
        })
    }

    fn insert(
        self: &Rc<Self>,
        workspace: WorkspaceId,
        tab: Rc<Tab>,
        index: Option<usize>,
    ) -> usize {
        {
            let mut all = self.workspaces.borrow_mut();
            let group = &mut all[workspace.index()];
            let index = index.unwrap_or(group.tabs.len()).min(group.tabs.len());
            // The selection follows its tab, not its position.
            if index <= group.selected && !group.tabs.is_empty() {
                group.selected += 1;
            }
            group.tabs.insert(index, tab.clone());
        }
        let weak = Rc::downgrade(self);
        self.sidebar.tab_list().insert(
            &tab.id,
            &tab.title(),
            workspace,
            tab.private,
            move |id, event| {
                if let Some(browser) = weak.upgrade() {
                    match event {
                        TabEvent::Close => browser.close(id),
                        TabEvent::ToggleMute => browser.tab_command("tab_toggle_mute", id),
                    }
                }
            },
        );
        self.arrange(workspace);
        if tab.view().is_none() {
            self.load_saved_favicon(&tab);
            if tab.is_unloaded() {
                let tabs = self.sidebar.tab_list();
                tabs.set_unloaded(&tab.id, true);
                tabs.set_audio(&tab.id, false, tab.unloaded_muted());
            }
        }
        // Folders may have moved the tab from where it was inserted.
        self.tab_position(&tab.id)
            .map_or(0, |(_, position)| position)
    }

    /// Puts a workspace's tabs in display order (folders first, each with
    /// its tabs, then the tabs outside folders) and shows that order in the
    /// sidebar. The selected tab stays selected.
    fn arrange(&self, workspace: WorkspaceId) {
        let rows = {
            let mut all = self.workspaces.borrow_mut();
            let group = &mut all[workspace.index()];
            let selected = group.tabs.get(group.selected).map(|tab| tab.id.clone());
            // A tab whose folder is gone is outside folders.
            for tab in &group.tabs {
                if let Some(folder) = tab.folder()
                    && !group.folders.iter().any(|known| known.id == folder)
                {
                    tab.set_folder(None);
                }
            }
            let folders: Vec<Option<String>> = group.tabs.iter().map(|tab| tab.folder()).collect();
            let order = display_order(&group.folders, &folders);
            group.tabs = order
                .iter()
                .map(|index| group.tabs[*index].clone())
                .collect();
            if let Some(selected) = selected {
                group.selected = group
                    .tabs
                    .iter()
                    .position(|tab| tab.id == selected)
                    .unwrap_or(0);
            }
            let tabs: Vec<(String, Option<String>)> = group
                .tabs
                .iter()
                .map(|tab| (tab.id.clone(), tab.folder()))
                .collect();
            sidebar_rows(&group.folders, &tabs, group.selected)
        };
        let selecting = self.selecting.replace(true);
        self.sidebar.tab_list().arrange(workspace, &rows);
        if let Some(split) = self.split.borrow().as_ref() {
            self.sidebar.tab_list().pair(&split.left, &split.right);
        }
        self.selecting.set(selecting);
    }

    /// Whether the tab at `index` is hidden by a collapsed folder.
    fn in_collapsed_folder(&self, workspace: WorkspaceId, index: usize) -> bool {
        let all = self.workspaces.borrow();
        let group = &all[workspace.index()];
        group
            .tabs
            .get(index)
            .and_then(|tab| tab.folder())
            .is_some_and(|folder| {
                group
                    .folders
                    .iter()
                    .any(|known| known.id == folder && known.collapsed)
            })
    }

    /// Shows the stored icon of a tab whose page has not been loaded yet.
    fn load_saved_favicon(self: &Rc<Self>, tab: &Rc<Tab>) {
        let uri = tab.uri();
        if !is_recordable_uri(&uri) {
            return;
        }
        let Some(database) = self
            .network
            .website_data_manager()
            .and_then(|data| data.favicon_database())
        else {
            return;
        };
        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        database.favicon(&uri, gio::Cancellable::NONE, move |result| {
            if let Ok(texture) = result
                && let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                && tab.view().is_none()
            {
                browser
                    .sidebar
                    .tab_list()
                    .set_favicon(&tab.id, Some(&texture));
            }
        });
    }

    fn new_tab(self: &Rc<Self>, workspace: WorkspaceId, uri: &str, foreground: bool) -> bool {
        self.new_tab_in(workspace, uri, foreground, false)
    }

    /// Opens a tab at the end of `workspace`, private or not.
    fn new_tab_in(
        self: &Rc<Self>,
        workspace: WorkspaceId,
        uri: &str,
        foreground: bool,
        private: bool,
    ) -> bool {
        if self.workspaces.borrow()[workspace.index()].tabs.len() >= MAX_TABS {
            self.toast(crate::i18n::tr(
                "This workspace has reached its 100-tab limit.",
            ));
            return false;
        }
        let title = if uri == HOME_URI {
            home_title(private)
        } else {
            uri
        };
        self.open_tab(
            workspace,
            NewTab {
                uri,
                title,
                index: None,
                foreground,
                private,
                folder: None,
            },
        );
        true
    }

    fn open_tab(self: &Rc<Self>, workspace: WorkspaceId, new: NewTab) {
        let tab = Rc::new(Tab::with_privacy(
            SavedTab {
                uri: new.uri.to_string(),
                title: new.title.to_string(),
                folder: new.folder,
            },
            new.private,
        ));
        let index = self.insert(workspace, tab, new.index);
        if new.foreground {
            self.select(workspace, index);
        } else {
            self.save_snapshot();
        }
    }

    /// Selects a tab of the current workspace by its 1-based position;
    /// position 9 always means the last tab.
    fn select_position(self: &Rc<Self>, position: i32) {
        let workspace = self.workspace.get();
        let count = self.workspaces.borrow()[workspace.index()].tabs.len();
        if let Some(index) = position_index(position, count) {
            self.select(workspace, index);
        }
    }

    /// Runs a tab menu action on the tab with this id.
    fn tab_command(self: &Rc<Self>, verb: &str, id: &str) {
        let Some((workspace, index)) = self.tab_position(id) else {
            return;
        };
        let tab = self.workspaces.borrow()[workspace.index()].tabs[index].clone();
        match verb {
            "tab_close" => self.close(id),
            "tab_close_others" => self.close_others(id),
            "tab_duplicate" => self.duplicate(id),
            "tab_move_workspace" => self.move_to_other_workspace(id),
            "tab_move_1" => self.move_to(id, WorkspaceId::Main),
            "tab_move_2" => self.move_to(id, WorkspaceId::Second),
            "tab_move_3" => self.move_to(id, WorkspaceId::Third),
            "tab_move_4" => self.move_to(id, WorkspaceId::Fourth),
            "tab_move_5" => self.move_to(id, WorkspaceId::Fifth),
            "tab_reload" => {
                if let Some(view) = tab.view() {
                    self.retry(&tab, &view);
                }
            }
            "tab_copy_address" => self.copy_address(&tab),
            "tab_toggle_mute" => self.toggle_mute(&tab),
            "tab_unload" => self.unload_tab(&tab),
            "tab_split" => self.split_with(&tab),
            "tab_pin" => self.toggle_pin(&tab),
            "tab_new_folder" => self.new_folder_dialog(Some(id.to_owned())),
            "tab_leave_folder" => self.move_tab_to_folder(id, None),
            _ => {}
        }
    }

    fn copy_address(&self, tab: &Tab) {
        let uri = tab.uri();
        if address_text(&uri).is_empty() {
            self.toast(crate::i18n::tr("This page has no address to copy."));
        } else if let Some(display) = gtk4::gdk::Display::default() {
            display.clipboard().set_text(&uri);
            self.toast(crate::i18n::tr("Address copied"));
        }
    }

    fn toggle_mute(self: &Rc<Self>, tab: &Rc<Tab>) {
        // An unloaded tab keeps the choice for when it loads again.
        if let Some(muted) = tab.toggle_unloaded_muted() {
            self.sidebar.tab_list().set_audio(&tab.id, false, muted);
            return;
        }
        let Some(view) = tab.view() else {
            self.toast(crate::i18n::tr("Open this tab before muting it."));
            return;
        };
        view.web.set_is_muted(!view.web.is_muted());
        self.refresh_audio(tab, &view);
    }

    fn refresh_audio(&self, tab: &Tab, view: &TabView) {
        self.sidebar.tab_list().set_audio(
            &tab.id,
            view.web.is_playing_audio(),
            view.web.is_muted(),
        );
    }

    /// Opens a copy of a tab right after it and selects the copy.
    fn duplicate(self: &Rc<Self>, id: &str) {
        let Some((workspace, index)) = self.tab_position(id) else {
            return;
        };
        if self.workspaces.borrow()[workspace.index()].tabs.len() >= MAX_TABS {
            self.toast(crate::i18n::tr(
                "This workspace has reached its 100-tab limit.",
            ));
            return;
        }
        let original = self.workspaces.borrow()[workspace.index()].tabs[index].clone();
        let saved = original.saved();
        // The copy opens next to the original, in the same folder.
        self.open_tab(
            workspace,
            NewTab {
                uri: &saved.uri,
                title: &saved.title,
                index: Some(index + 1),
                foreground: true,
                private: original.private,
                folder: original.folder(),
            },
        );
    }

    /// Closes every other tab of the workspace that holds this tab.
    fn close_others(self: &Rc<Self>, id: &str) {
        let Some((workspace, _)) = self.tab_position(id) else {
            return;
        };
        let others: Vec<String> = self.workspaces.borrow()[workspace.index()]
            .tabs
            .iter()
            .filter(|tab| tab.id != id)
            .map(|tab| tab.id.clone())
            .collect();
        if others.is_empty() {
            return;
        }
        // Select the kept tab first so closing does not walk the selection.
        if self.workspace.get() == workspace {
            self.select_id(id);
        }
        let count = others.len();
        for other in others {
            self.close(&other);
        }
        self.toast(&match count {
            1 => crate::i18n::tr("Closed 1 other tab").to_owned(),
            count => {
                crate::i18n::tr("Closed {count} other tabs").replace("{count}", &count.to_string())
            }
        });
    }

    /// Moves a tab, with its loaded page, to the end of the other workspace
    /// and follows it there.
    fn move_to_other_workspace(self: &Rc<Self>, id: &str) {
        let Some((workspace, _)) = self.tab_position(id) else {
            return;
        };
        self.move_to(id, other_workspace(workspace));
    }
    fn move_to(self: &Rc<Self>, id: &str, target: WorkspaceId) {
        let Some((workspace, index)) = self.tab_position(id) else {
            return;
        };
        if workspace == target {
            return;
        }
        if self.workspaces.borrow()[target.index()].tabs.len() >= MAX_TABS {
            self.toast(crate::i18n::tr(
                "The other workspace has reached its 100-tab limit.",
            ));
            return;
        }
        // Both tabs of a split view are in one workspace.
        self.drop_split_of(id);
        let tab = {
            let mut all = self.workspaces.borrow_mut();
            let group = &mut all[workspace.index()];
            let tab = group.tabs.remove(index);
            group.selected = selection_after_close(group.selected, index, group.tabs.len());
            tab
        };
        // Folders belong to a workspace; the tab arrives outside them.
        tab.set_folder(None);
        self.selecting.set(true);
        self.sidebar.tab_list().remove(workspace, id);
        self.selecting.set(false);
        self.arrange(workspace);
        let index = self.insert(target, tab.clone(), None);
        if let Some(view) = tab.view() {
            self.sidebar
                .tab_list()
                .set_favicon(&tab.id, view.web.favicon().as_ref());
            self.refresh_audio(&tab, &view);
        }
        self.select(target, index);
        self.toast(crate::i18n::tr(match target {
            WorkspaceId::Main => "Tab moved to Workspace 1",
            WorkspaceId::Second => "Tab moved to Workspace 2",
            WorkspaceId::Third => "Tab moved to Workspace 3",
            WorkspaceId::Fourth => "Tab moved to Workspace 4",
            WorkspaceId::Fifth => "Tab moved to Workspace 5",
        }));
    }

    /// Follows the system's connection state. When the connection returns,
    /// the page in view is reloaded if it failed while offline; background
    /// tabs wait until they are selected.
    fn network_changed(&self, available: bool) {
        if self.online.replace(available) == available || !available {
            return;
        }
        self.with_view(|tab, view| {
            if view.retry_online.replace(false) {
                self.toast(crate::i18n::tr("Back online. Reloading the page."));
                self.retry(tab, view);
            }
        });
    }

    fn present_dialog(&self, dialog: &impl IsA<adw::Dialog>) {
        if let Some(window) = self.window.upgrade()
            && window.visible_dialog().is_none()
        {
            self.with_view(|_, view| view.show_link(None));
            dialog.present(Some(&window));
        }
    }

    fn show_workspace(self: &Rc<Self>, workspace: WorkspaceId) {
        let (empty, index) = {
            let all = self.workspaces.borrow();
            let group = &all[workspace.index()];
            (group.tabs.is_empty(), group.selected)
        };
        if empty {
            self.new_tab(workspace, HOME_URI, true);
        } else {
            self.select(workspace, index);
        }
    }

    fn select_id(self: &Rc<Self>, id: &str) {
        if let Some((workspace, index)) = self.tab_position(id) {
            self.select(workspace, index);
        }
    }

    fn select(self: &Rc<Self>, workspace: WorkspaceId, index: usize) {
        // The tab being left counts as seen until now.
        let now = std::time::Instant::now();
        if let Some(current) = self.active() {
            current.mark_shown(now);
        }
        if let Some(beside) = self.beside_active() {
            beside.mark_shown(now);
        }
        let (tab, previous) = {
            let mut all = self.workspaces.borrow_mut();
            let group = &mut all[workspace.index()];
            let Some(tab) = group.tabs.get(index).cloned() else {
                return;
            };
            let previous = std::mem::replace(&mut group.selected, index);
            (tab, previous)
        };
        // A collapsed folder shows only its selected tab.
        if self.in_collapsed_folder(workspace, index)
            || self.in_collapsed_folder(workspace, previous)
        {
            self.arrange(workspace);
        }
        self.find.close();
        self.workspace.set(workspace);
        self.selecting.set(true);
        self.sidebar.workspace().show(workspace);
        self.sidebar.tab_list().show(workspace, &tab.id);
        self.selecting.set(false);
        tab.mark_shown(now);
        self.arranging_panes.set(true);
        let view = self.show_panes(&tab);
        // A page that failed offline is tried again once it is looked at.
        if self.online.get() && view.retry_online.replace(false) {
            self.retry(&tab, &view);
        }
        self.display_address(&tab);
        self.refresh_view(&tab, &view);
        view.web.grab_focus();
        self.arranging_panes.set(false);
        self.save_snapshot();
    }

    fn close(self: &Rc<Self>, id: &str) {
        let Some((workspace, index)) = self.tab_position(id) else {
            return;
        };
        // A split view ends when one of its tabs closes.
        self.drop_split_of(id);
        let (tab, selected, empty, was_active) = {
            let mut all = self.workspaces.borrow_mut();
            let group = &mut all[workspace.index()];
            let was_active = self.workspace.get() == workspace && group.selected == index;
            let tab = group.tabs.remove(index);
            group.selected = selection_after_close(group.selected, index, group.tabs.len());
            (tab, group.selected, group.tabs.is_empty(), was_active)
        };
        if let Some(view) = tab.view() {
            view.permissions.dismiss();
            view.web.stop_loading();
            self.remove_page(&view);
        }
        self.selecting.set(true);
        self.sidebar.tab_list().remove(workspace, id);
        self.selecting.set(false);
        self.arrange(workspace);
        // A private tab cannot be reopened: nothing about it is kept.
        if tab.uri() != HOME_URI && !tab.private {
            let mut closed = self.closed.borrow_mut();
            // Closed tabs retain metadata only; their WebKit page can be released.
            closed.push_front(ClosedTab {
                workspace,
                index,
                tab: Rc::new(Tab::new(tab.saved())),
            });
            closed.truncate(MAX_CLOSED_TABS);
        }
        let private = tab.private;
        drop(tab);
        if private {
            self.end_private_session_if_unused();
        }
        if was_active {
            if empty {
                self.new_tab(workspace, HOME_URI, true);
            } else {
                self.select(workspace, selected);
            }
        } else {
            self.save_snapshot();
        }
    }

    fn private_tab_ids(&self) -> Vec<String> {
        self.workspaces
            .borrow()
            .iter()
            .flat_map(|group| group.tabs.iter())
            .filter(|tab| tab.private)
            .map(|tab| tab.id.clone())
            .collect()
    }

    /// Discards the private engine session with the last private tab: its
    /// cookies, storage and cache exist only in that session.
    fn end_private_session_if_unused(&self) {
        if self.private_tab_ids().is_empty() {
            self.private_network.replace(None);
        }
    }

    fn close_private_tabs(self: &Rc<Self>) {
        let ids = self.private_tab_ids();
        if ids.is_empty() {
            self.toast(crate::i18n::tr("No private tabs are open."));
            return;
        }
        for id in &ids {
            self.close(id);
        }
        self.toast(&match ids.len() {
            1 => crate::i18n::tr("Closed 1 private tab").to_owned(),
            count => crate::i18n::tr("Closed {count} private tabs")
                .replace("{count}", &count.to_string()),
        });
    }

    /// The engine session a tab loads in. The private one is created with
    /// the first private tab and follows the same network preferences.
    fn session_for(self: &Rc<Self>, tab: &Tab) -> webkit6::NetworkSession {
        if !tab.private {
            return self.network.clone();
        }
        if let Some(session) = self.private_network.borrow().as_ref() {
            return session.clone();
        }
        let session = webkit6::NetworkSession::new_ephemeral();
        if let Some(data) = session.website_data_manager() {
            data.set_favicons_enabled(true);
        }
        self.downloads.attach_private(&session);
        self.private_network.replace(Some(session.clone()));
        self.apply_network_preferences(&session, preferences::current(&self.preferences));
        session
    }

    fn reopen(self: &Rc<Self>) {
        let Some(closed) = self.closed.borrow_mut().pop_front() else {
            return;
        };
        if self.workspaces.borrow()[closed.workspace.index()]
            .tabs
            .len()
            >= MAX_TABS
        {
            self.closed.borrow_mut().push_front(closed);
            self.toast(crate::i18n::tr(
                "Close a tab in that workspace before reopening this one.",
            ));
            return;
        }
        let index = self.insert(closed.workspace, closed.tab, Some(closed.index));
        self.select(closed.workspace, index);
    }

    fn cycle(self: &Rc<Self>, offset: isize) {
        let workspace = self.workspace.get();
        let (selected, count) = {
            let all = self.workspaces.borrow();
            let group = &all[workspace.index()];
            (group.selected, group.tabs.len())
        };
        if count == 0 {
            return;
        }
        // Step over the tabs a collapsed folder hides.
        let mut index = selected;
        for _ in 0..count {
            index = (index as isize + offset).rem_euclid(count as isize) as usize;
            if !self.in_collapsed_folder(workspace, index) {
                break;
            }
        }
        self.select(workspace, index);
    }

    /// Moves the selected tab one place within its folder, or among the
    /// tabs outside folders.
    fn reorder(self: &Rc<Self>, offset: isize) {
        let workspace = self.workspace.get();
        let index = {
            let mut all = self.workspaces.borrow_mut();
            let group = &mut all[workspace.index()];
            if group.tabs.is_empty() {
                return;
            }
            let current = group.selected;
            let next = (current as isize + offset).clamp(0, group.tabs.len() as isize - 1) as usize;
            if next == current || group.tabs[next].folder() != group.tabs[current].folder() {
                return;
            }
            group.tabs.swap(current, next);
            group.selected = next;
            next
        };
        self.arrange(workspace);
        self.select(workspace, index);
    }

    fn save_snapshot(&self) {
        let writer = self.writer.borrow();
        let Some(writer) = writer.as_ref() else {
            return;
        };
        let all = self.workspaces.borrow();
        let mut snapshot = Session {
            workspace: self.workspace.get(),
            workspaces: WorkspaceId::ALL.map(|workspace| {
                let group = &all[workspace.index()];
                // Private tabs are never written to the session file.
                let privacy: Vec<bool> = group.tabs.iter().map(|tab| tab.private).collect();
                SavedWorkspace {
                    selected: saved_selection(&privacy, group.selected),
                    tabs: group
                        .tabs
                        .iter()
                        .filter(|tab| !tab.private)
                        .map(|tab| {
                            let saved = tab.saved();
                            SavedTab::new(&saved.uri, &saved.title)
                                .in_folder(saved.folder.as_deref())
                        })
                        .collect(),
                    folders: group.folders.clone(),
                    split: split::saved_split(self.split.borrow().as_ref(), &group.tabs),
                }
            }),
            pins: self.pins.borrow().clone(),
        };
        if !preferences::current(&self.preferences).restore_session {
            snapshot.retain_pinned();
        }
        writer.queue(snapshot);
    }

    fn toast(&self, message: &str) {
        #[cfg(test)]
        self.toasts.borrow_mut().push(message.to_owned());
        self.feedback
            .add_toast(adw::Toast::new(crate::i18n::tr(message)));
    }

    /// Recently visited sites for the New Tab page, one per host.
    fn frequent_sites(&self) -> Vec<(String, String)> {
        let Ok(rows) = self.history.recent(200) else {
            return Vec::new();
        };
        let mut hosts = std::collections::HashSet::new();
        rows.into_iter()
            .filter(|(url, _)| {
                url::Url::parse(url)
                    .ok()
                    .and_then(|url| url.host_str().map(str::to_owned))
                    .is_some_and(|host| hosts.insert(host))
            })
            .take(8)
            .collect()
    }

    fn default_zoom(&self) -> f64 {
        f64::from(preferences::current(&self.preferences).default_zoom) / 100.0
    }

    fn saved_zoom(&self, uri: &str) -> f64 {
        zoom_host(uri)
            .and_then(|host| self.zoom_levels.borrow().get(&host))
            .unwrap_or_else(|| self.default_zoom())
    }

    /// Steps the active tab's zoom, or resets it when `zoom_in` is `None`,
    /// and remembers the level for the page's site.
    fn zoom(&self, zoom_in: Option<bool>) {
        self.with_view(|tab, view| {
            let level = match zoom_in {
                Some(zoom_in) => next_zoom(view.web.zoom_level(), zoom_in),
                None => self.default_zoom(),
            };
            view.web.set_zoom_level(level);
            let host = zoom_host(&tab.uri());
            // A remembered zoom level would name a site visited privately.
            if let Some(host) = host.as_ref().filter(|_| !tab.private) {
                let mut levels = self.zoom_levels.borrow_mut();
                // Resetting returns the site to the default zoom.
                let result = match zoom_in {
                    Some(_) => levels.set(host, level),
                    None => levels.forget(host),
                };
                if let Err(error) = result {
                    tracing::warn!("Could not save the zoom level: {error}");
                }
            }
            let title = match &host {
                Some(host) => crate::i18n::tr("Zoom {percent}% for {host}")
                    .replace("{percent}", &format!("{:.0}", level * 100.0))
                    .replace("{host}", host),
                None => crate::i18n::tr("Zoom {percent}%")
                    .replace("{percent}", &format!("{:.0}", level * 100.0)),
            };
            let toast = adw::Toast::builder().title(title).timeout(2).build();
            if let Some(previous) = self.zoom_toast.replace(Some(toast.clone())) {
                previous.dismiss();
            }
            self.feedback.add_toast(toast);
        });
    }

    /// Fullscreen hides the browser chrome so the page fills the screen.
    fn set_fullscreen(&self, fullscreen: bool) {
        if self.fullscreen.replace(fullscreen) == fullscreen {
            return;
        }
        self.chrome.set_fullscreen(fullscreen);
        if let Some(window) = self.window.upgrade() {
            if fullscreen {
                window.fullscreen();
            } else {
                window.unfullscreen();
            }
        }
        if fullscreen {
            self.find.close();
            if !self.page_fullscreen.get() {
                self.toast(crate::i18n::tr("Press F11 or Esc to exit full screen"));
            }
        }
    }

    /// Zen Mode: the sidebar and the toolbar both hide until the pointer
    /// reaches their window edge. Turning it off docks both again. The
    /// choice is saved like the two switches in Preferences.
    fn toggle_zen_mode(self: &Rc<Self>) {
        let mut next = preferences::current(&self.preferences);
        let on = !(next.auto_hide_sidebar && next.auto_hide_toolbar);
        next.auto_hide_sidebar = on;
        next.auto_hide_toolbar = on;
        let saved = match self.preferences.borrow_mut().as_mut() {
            Ok(store) => store.save(next).map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = &saved {
            tracing::warn!("Could not save Zen Mode: {error}");
        }
        self.apply_preferences(next);
        self.toast(match (on, saved.is_ok()) {
            (true, true) => crate::i18n::tr(
                "Zen Mode is on. Point at the left or top edge to show the sidebar or toolbar.",
            ),
            (false, true) => crate::i18n::tr("Zen Mode is off"),
            (true, false) => crate::i18n::tr(
                "Zen Mode is on until the browser closes. Preferences could not be saved.",
            ),
            (false, false) => crate::i18n::tr(
                "Zen Mode is off until the browser closes. Preferences could not be saved.",
            ),
        });
    }

    fn focus_address(&self) {
        self.chrome.show_toolbar();
        self.toolbar.omnibar().grab_focus();
        self.toolbar.omnibar().select_all();
    }

    fn show_preferences(self: &Rc<Self>) {
        self.show_preferences_page(preferences::GENERAL);
    }

    fn show_preferences_page(self: &Rc<Self>, page: &str) {
        if let Some(window) = self.window.upgrade()
            && window.visible_dialog().is_none()
        {
            // The pointer no longer hovers the page's links.
            self.with_view(|_, view| view.show_link(None));
            preferences::present(&window, &self.preferences, self.hooks(), page);
        }
    }

    fn with_view(&self, f: impl FnOnce(&Tab, &TabView)) {
        if let Some(tab) = self.active()
            && let Some(view) = tab.view()
        {
            f(&tab, &view);
        }
    }

    fn navigate_active(self: &Rc<Self>, uri: &str) {
        if uri == "bitter://settings" {
            self.with_view(|tab, _| self.display_address(tab));
            self.show_preferences();
            return;
        }
        self.with_view(|tab, view| {
            self.navigate(tab, view, uri);
            view.web.grab_focus();
        });
    }

    fn navigate(&self, tab: &Tab, view: &TabView, uri: &str) {
        self.navigate_with(tab, view, uri, &[]);
    }

    /// The same, with extra request headers for a web address.
    fn navigate_with(&self, tab: &Tab, view: &TabView, uri: &str, headers: &[(String, String)]) {
        // A new tab opens the page the person chose instead of the
        // browser's own; a private one keeps its explanation.
        let start = (uri == HOME_URI && !tab.private)
            .then(|| self.start_address())
            .flatten();
        let uri = start.as_deref().unwrap_or(uri);
        view.next_page.take();
        // Of two internal pages written one right after the other in a new
        // tab, the engine can cancel the second as well: the tab stayed
        // blank (WebKitGTK 2.52, 2026-12-24). The first one ends within
        // moments, so the second waits for that.
        if let Some(title) = Tab::internal_title(uri, tab.private)
            && view.writing.get()
            && view.web.is_loading()
        {
            tab.update(uri, title);
            view.next_page.replace(Some(uri.to_owned()));
            self.display_active_address(tab);
            return;
        }
        let mut listed = Vec::new();
        let html = match uri {
            HOME_URI if tab.private => Some(internal_pages::private_tab(&Look::current())),
            HOME_URI => {
                let (sites, customized) = self.new_tab_sites();
                listed = sites.iter().map(|site| site.url.clone()).collect();
                Some(internal_pages::new_tab(
                    &Look::current(),
                    &internal_pages::NewTabView {
                        sites: &sites,
                        customized,
                    },
                ))
            }
            "bitter://history" => Some(match self.history.recent(100) {
                Ok(rows) => {
                    listed = rows.iter().map(|(url, _)| url.clone()).collect();
                    internal_pages::list(&Look::current(), ListKind::History, &rows)
                }
                Err(error) => {
                    internal_pages::unavailable(&Look::current(), "History", &error.to_string())
                }
            }),
            "bitter://bookmarks" => Some(match self.bookmarks.get_all() {
                Ok(rows) => {
                    listed = rows.iter().map(|(url, _)| url.clone()).collect();
                    internal_pages::list(&Look::current(), ListKind::Bookmarks, &rows)
                }
                Err(error) => {
                    internal_pages::unavailable(&Look::current(), "Bookmarks", &error.to_string())
                }
            }),
            _ => None,
        };
        view.listed_sites.replace(listed);
        view.begun.set(false);
        view.stop_due.set(false);
        let title = Tab::internal_title(uri, tab.private).unwrap_or(uri);
        *view.requested.borrow_mut() = uri.to_owned();
        // Internal pages have fixed titles, also when restored or reopened.
        if tab.uri() != uri || html.is_some() {
            tab.update(uri, title);
        }
        // A view without a page yet takes the site's zoom before its first
        // load, such as the start page that replaces the home page.
        if view.web.uri().is_none() {
            view.web.set_zoom_level(self.saved_zoom(uri));
        }
        view.writing.set(html.is_some());
        if let Some(html) = html {
            view.web.load_html(&html, Some(uri));
        } else if headers.is_empty() {
            view.web.load_uri(uri);
        } else {
            let request = webkit6::URIRequest::new(uri);
            if let Some(list) = request.http_headers() {
                for (name, value) in headers {
                    list.replace(name, value);
                }
            }
            view.web.load_request(&request);
        }
    }

    /// The server answered the page's address with an error. Its own page
    /// about that is shown and kept in the history like any other; without
    /// one the window would stay blank, so the browser says what happened.
    fn explain_empty_error(self: &Rc<Self>, tab: &Rc<Tab>, view: &TabView, status: u32) {
        let Some(resource) = view.web.main_resource() else {
            return;
        };
        let (weak, weak_tab, web) = (
            Rc::downgrade(self),
            Rc::downgrade(tab),
            view.web.downgrade(),
        );
        let asked = resource.clone();
        resource.data(gio::Cancellable::NONE, move |body| {
            let (Some((browser, tab)), Some(web)) = (upgrade(&weak, &weak_tab), web.upgrade())
            else {
                return;
            };
            // Another load may have begun meanwhile.
            let Some(view) = tab.view_for(&web).filter(|view| {
                !web.is_loading() && !view.failed.get() && web.main_resource() == Some(asked)
            }) else {
                return;
            };
            // The engine gives an empty body as one zero byte.
            let blank = |byte: &u8| *byte == 0 || byte.is_ascii_whitespace();
            if body.is_ok_and(|body| !body.iter().all(blank)) {
                if !tab.private {
                    let title = web.title().filter(|title| !title.trim().is_empty());
                    browser.record_history(&view.page_address(), title.as_deref());
                }
                return;
            }
            let (title, text) = match status {
                404 | 410 => (
                    crate::i18n::tr("This page was not found"),
                    crate::i18n::tr("The site has no page at this address (error {status})."),
                ),
                400..500 => (
                    crate::i18n::tr("The site refused to show this page"),
                    crate::i18n::tr("It answered with error {status} and gave no reason."),
                ),
                _ => (
                    crate::i18n::tr("The site has a problem"),
                    crate::i18n::tr("It answered with error {status}. Try again later."),
                ),
            };
            view.show_problem(
                title,
                &text.replace("{status}", &status.to_string()),
                "dialog-error-symbolic",
            );
            view.empty_error.set(true);
            browser.display_active_address(&tab);
            browser.refresh_view(&tab, &view);
        });
    }

    /// Stops the load of the tab, as the person or a program asked. A load
    /// that is stopped before the engine began it never ends for the engine
    /// (WebKitGTK 2.54): the tab would keep loading, under an address that
    /// never answered. That one is stopped as soon as it begins.
    fn stop_loading(&self, view: &TabView) {
        view.next_page.take();
        if view.web.is_loading() && !view.begun.get() {
            view.stop_due.set(true);
        } else {
            view.web.stop_loading();
        }
    }

    /// Takes over the address that the page on the screen gave itself with a
    /// fragment or the history API. The engine reports no load for those.
    fn follow_page_address(&self, tab: &Tab, view: &TabView) {
        if view.failed.get() || !view.visited.get() {
            return;
        }
        if let Some(uri) = view
            .web
            .uri()
            .filter(|uri| !uri.is_empty() && tab.uri() != *uri)
        {
            tab.update(&uri, &tab.title());
            view.page_moved(&uri);
            self.display_active_address(tab);
            self.save_snapshot();
        }
    }

    fn retry(&self, tab: &Tab, view: &TabView) {
        let internal = tab.uri().starts_with("bitter://");
        if internal && view.next_page.borrow().is_some() {
            // It is on its way and will be written then.
        } else if view.failed.get() {
            let uri = view.requested.borrow().clone();
            self.navigate(tab, view, &uri);
        } else if internal {
            self.navigate(tab, view, &tab.uri());
        } else {
            view.web.reload();
        }
    }

    fn materialize(self: &Rc<Self>, tab: &Rc<Tab>) -> Rc<TabView> {
        if let Some(view) = tab.view() {
            return view;
        }
        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        let session = self.session_for(tab);
        let view = Rc::new(TabView::new(
            Engine::Session(&session),
            &self.web_settings,
            move || {
                if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                    && let Some(view) = tab.view()
                {
                    browser.retry(&tab, &view);
                }
            },
        ));
        let restored = tab.attach(view.clone());
        self.connect_view(tab, &view);
        self.stack.add_child(&view.root);
        let uri = tab.uri();
        self.apply_filters(&view, &uri);
        // The saved zoom is in place before the page loads. Set only when
        // the load commits, it came after the page's first layout on a
        // busy computer: a restored page showed at the default zoom, its
        // scripts saw that width, and then it jumped to its own zoom.
        view.web.set_zoom_level(self.saved_zoom(&uri));
        match restored {
            Some((history, muted)) => {
                self.sidebar.tab_list().set_unloaded(&tab.id, false);
                view.web.set_is_muted(muted);
                self.reload_unloaded(tab, &view, history.as_ref(), &uri);
            }
            None => self.navigate(tab, &view, &uri),
        }
        view
    }

    fn connect_view(self: &Rc<Self>, tab: &Rc<Tab>, view: &TabView) {
        view.stylesheets
            .set_enabled(preferences::current(&self.preferences).developer_tools);
        if self.agent.automated.get() {
            self.agent_watch(view);
        }
        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_load_changed(move |web, event| {
            let Some((browser, tab)) = upgrade(&weak, &weak_tab) else {
                return;
            };
            let Some(view) = tab.view_for(web) else {
                return;
            };
            let view = &*view;
            match event {
                webkit6::LoadEvent::Started | webkit6::LoadEvent::Redirected => {
                    if event == webkit6::LoadEvent::Started {
                        view.loading_started();
                        view.permissions.dismiss();
                        if view.stop_due.take() {
                            let web = web.clone();
                            // Not from inside the engine's own notice.
                            glib::idle_add_local_once(move || web.stop_loading());
                        }
                    }
                    // A redirect away from the web fails next: the tab keeps
                    // the address of the page that redirected.
                    let away = event == webkit6::LoadEvent::Redirected
                        && web.uri().is_some_and(|uri| {
                            !matches!(
                                crate::navigation::scheme(&uri).as_deref(),
                                Some("http" | "https")
                            )
                        });
                    // Content-blocking filters are not chosen here: for a
                    // navigation the page started, the engine still reports
                    // the page being left at this moment. The address
                    // notification and the document's response choose them.
                    if let Some(uri) = web.uri().filter(|_| !away) {
                        *view.requested.borrow_mut() = uri.to_string();
                        // HTTPS-only mode: a redirect back to plain HTTP on
                        // a host whose HTTPS version was already asked for
                        // means the site has no secure version. The engine
                        // asks no policy for a redirect it saw before, so
                        // this is the place that sees each one.
                        if event == webkit6::LoadEvent::Redirected {
                            if browser.downgraded_again(&tab, view, &uri) {
                                return;
                            }
                            browser.note_upgrade(view, &uri);
                        }
                    }
                }
                webkit6::LoadEvent::Committed => {
                    // What the page before asked goes away with it.
                    view.permissions.dismiss();
                    if let Some(uri) = web.uri() {
                        view.page_arrived(&uri);
                        if view.next_page.borrow().is_none() {
                            tab.update(&uri, &uri);
                        }
                        web.set_zoom_level(browser.saved_zoom(&uri));
                    }
                }
                webkit6::LoadEvent::Finished if !view.failed.get() => {
                    // A cancelled load also finishes; keep its upgrades.
                    if !view.cancelled.get() {
                        view.upgrades.borrow_mut().clear();
                    }
                    let stays = view.cancelled.get() && !view.arrived.get();
                    if stays {
                        view.page_stays();
                    }
                    // A load that was stopped in a new tab leaves the
                    // engine without an address: the tab keeps its own.
                    if let Some(uri) = web.uri().filter(|uri| !uri.is_empty()) {
                        let title = web.title().filter(|title| !title.trim().is_empty());
                        if !stays {
                            view.page_moved(&uri);
                        }
                        if view.next_page.borrow().is_none() {
                            tab.update(&uri, title.as_deref().unwrap_or(&uri));
                        }
                        browser.display_active_address(&tab);
                        let listed = view.listed_sites.take();
                        if !listed.is_empty() && uri.starts_with("bitter://") {
                            browser.fill_favicons(&tab, view, listed);
                        }
                        if !view.cancelled.get() {
                            view.visited.set(true);
                            if let Some(status) = error_status(web) {
                                browser.explain_empty_error(&tab, view, status);
                            } else if !tab.private {
                                browser.record_history(&uri, title.as_deref());
                            }
                        }
                        browser.save_snapshot();
                    }
                }
                _ => {}
            }
            browser.refresh_view(&tab, view);
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_is_loading_notify(move |web| {
            if web.is_loading() {
                return;
            }
            if let Some(view) = weak_tab.upgrade().and_then(|tab| tab.view_for(web)) {
                view.writing.set(false);
            }
            let (weak, weak_tab, web) = (weak.clone(), weak_tab.clone(), web.clone());
            // Not from inside the engine's own notice of the end.
            glib::idle_add_local_once(move || {
                let Some((browser, tab)) = upgrade(&weak, &weak_tab) else {
                    return;
                };
                let Some(view) = tab.view_for(&web).filter(|_| !web.is_loading()) else {
                    return;
                };
                let next = view.next_page.take();
                if let Some(uri) = next {
                    view.refresh_due.set(false);
                    browser.navigate(&tab, &view, &uri);
                    return;
                }
                // Going back within a page counts as loading until here.
                browser.follow_page_address(&tab, &view);
                if view.refresh_due.take() && !view.failed.get() {
                    browser.reload_internal_page(&tab, &view);
                }
            });
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_load_failed(move |web, _, uri, error| {
            let Some((browser, tab)) = upgrade(&weak, &weak_tab) else {
                return false;
            };
            let Some(view) = tab.view_for(web) else {
                return false;
            };
            let view = &*view;
            // A redirect away from the web, refused by the navigation
            // policy or by the engine. The tab keeps the address of the
            // page that redirected: showing, reloading or restoring the
            // refused one would open it as the user's own navigation.
            let redirected_away = *view.requested.borrow() != uri
                && !matches!(
                    crate::navigation::scheme(uri).as_deref(),
                    Some("http" | "https")
                );
            if view.redirect_refused.take() || redirected_away {
                let address = view.requested.borrow().clone();
                tab.update(&address, &address);
                view.show_problem(
                    crate::i18n::tr("This page was blocked"),
                    crate::i18n::tr("The site tried to send the browser to an address that web pages may not open."),
                    "action-unavailable-symbolic",
                );
                browser.display_active_address(&tab);
                browser.refresh_view(&tab, view);
                browser.save_snapshot();
                return true;
            }
            if error.matches(webkit6::NetworkError::Cancelled)
                || error.matches(webkit6::PolicyError::FrameLoadInterruptedByPolicyChange)
            {
                view.cancelled.set(true);
                return true;
            }
            if browser.secure_upgrade_failed(&tab, view, uri) {
                return true;
            }
            if !view.failed.get() {
                *view.requested.borrow_mut() = uri.to_owned();
                tab.update(uri, uri);
                if browser.online.get() {
                    view.show_problem(
                        crate::i18n::tr("Could not load this page"),
                        crate::i18n::tr("Check your connection and try again."),
                        "network-error-symbolic",
                    );
                } else {
                    view.show_problem(
                        crate::i18n::tr("You are offline"),
                        crate::i18n::tr("This page loads again when the connection returns."),
                        "network-offline-symbolic",
                    );
                    view.retry_online.set(true);
                }
                browser.display_active_address(&tab);
                browser.refresh_view(&tab, view);
                browser.save_snapshot();
            }
            true
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web
            .connect_load_failed_with_tls_errors(move |web, uri, _, errors| {
                let Some((browser, tab)) = upgrade(&weak, &weak_tab) else {
                    return false;
                };
                let Some(view) = tab.view_for(web) else {
                    return false;
                };
                let view = &*view;
                if browser.secure_upgrade_failed(&tab, view, uri) {
                    return true;
                }
                *view.requested.borrow_mut() = uri.to_owned();
                tab.update(uri, uri);
                view.certificate_failed.set(true);
                view.show_problem(
                    crate::i18n::tr("Secure connection failed"),
                    certificate_problem(errors),
                    "channel-insecure-symbolic",
                );
                browser.display_active_address(&tab);
                browser.refresh_view(&tab, view);
                browser.save_snapshot();
                true
            });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_web_process_terminated(move |web, _| {
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                && let Some(view) = tab.view_for(web)
            {
                let view = &*view;
                *view.requested.borrow_mut() = tab.uri();
                view.show_problem(
                    crate::i18n::tr("This tab stopped responding"),
                    crate::i18n::tr("Reload this tab to continue browsing."),
                    "dialog-warning-symbolic",
                );
                // The address bar may show where the page was going when
                // its process ended, such as a refused redirect target.
                browser.display_active_address(&tab);
                browser.refresh_view(&tab, view);
            }
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_uri_notify(move |web| {
            // A page whose process ended reports no address: the tab keeps
            // its own.
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                && let Some(uri) = web.uri().filter(|uri| !uri.is_empty())
            {
                // The filters follow the address the page is loading or
                // showing, and go back with it when a load fails.
                if let Some(view) = tab.view_for(web) {
                    browser.apply_filters(&view, &uri);
                }
                if browser.is_active(&tab)
                    && !browser.toolbar.omnibar().editing()
                    && tab
                        .view_for(web)
                        .is_none_or(|view| view.next_page.borrow().is_none())
                {
                    browser.toolbar.omnibar().set_text(address_text(&uri));
                }
                // Same-document changes have no load-changed signal.
                if tab.uri() != uri && !web.is_loading() {
                    let weak = Rc::downgrade(&browser);
                    let weak_tab = Rc::downgrade(&tab);
                    glib::idle_add_local_once(move || {
                        if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                            && let Some(view) = tab.view()
                            && !view.web.is_loading()
                        {
                            browser.follow_page_address(&tab, &view);
                        }
                    });
                }
            }
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_title_notify(move |web| {
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                && let Some(view) = tab.view()
                && !view.failed.get()
                && let uri = view.page_address()
                && let Some(title) = web.title().filter(|title| !title.trim().is_empty())
                && tab.uri() == uri
            {
                tab.update(&uri, &title);
                browser
                    .sidebar
                    .tab_list()
                    .update(&tab.id, &title, web.is_loading());
                if view.visited.get() && !tab.private {
                    // Local files are restored but never added to history.
                    // Their title can arrive after the Finished snapshot.
                    if is_recordable_uri(&uri) {
                        let result = browser.history.update_title(&uri, &title);
                        browser.report_history_write(result);
                        browser.save_snapshot();
                    } else if uri.starts_with("file:") {
                        browser.save_snapshot();
                    }
                }
            }
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_estimated_load_progress_notify(move |_| {
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                && let Some(view) = tab.view()
            {
                browser.refresh_toolbar(&tab, &view);
            }
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_is_loading_notify(move |_| {
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                && let Some(view) = tab.view()
            {
                browser.refresh_view(&tab, &view);
            }
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_favicon_notify(move |web| {
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab) {
                browser
                    .sidebar
                    .tab_list()
                    .set_favicon(&tab.id, web.favicon().as_ref());
                if !tab.private
                    && let Some(texture) = web.favicon()
                {
                    let uri = tab.uri();
                    for (index, _) in browser
                        .pins
                        .borrow()
                        .iter()
                        .enumerate()
                        .filter(|(_, pin)| pin.uri == uri)
                    {
                        browser.sidebar.pins().set_icon(index, &texture);
                    }
                }
            }
        });

        for muted in [false, true] {
            let weak = Rc::downgrade(self);
            let weak_tab = Rc::downgrade(tab);
            let update = move |_: &webkit6::WebView| {
                if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                    && let Some(view) = tab.view()
                {
                    browser.refresh_audio(&tab, &view);
                }
            };
            if muted {
                view.web.connect_is_muted_notify(update);
            } else {
                view.web.connect_is_playing_audio_notify(update);
            }
        }

        let weak = Rc::downgrade(self);
        view.web.connect_enter_fullscreen(move |_| {
            if let Some(browser) = weak.upgrade() {
                browser.set_page_fullscreen(true);
                browser.set_fullscreen(true);
            }
            false
        });
        let weak = Rc::downgrade(self);
        view.web.connect_leave_fullscreen(move |_| {
            if let Some(browser) = weak.upgrade() {
                browser.set_page_fullscreen(false);
                browser.set_fullscreen(false);
            }
            false
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_decide_policy(move |web, decision, kind| {
            use webkit6::PolicyDecisionType::*;
            if kind == Response {
                if decide_response(decision) {
                    return true;
                }
                // The page's document arrived: its filters are set before
                // the engine is told to show it, so they are in place for
                // everything it loads. Earlier, the address the view
                // reports can still be that of the page before. The
                // engine chose the document's element hiding when it asked
                // for the page; see BACKLOG.md.
                if let Some(uri) = main_document_uri(decision)
                    && let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                    && let Some(view) = tab.view_for(web)
                {
                    browser.apply_filters(&view, &uri);
                }
                return false;
            }
            if !matches!(kind, NavigationAction | NewWindowAction) {
                return false;
            }
            let Some(policy) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>() else {
                return false;
            };
            let Some(action) = policy.navigation_action() else {
                return false;
            };
            let Some((browser, tab)) = upgrade(&weak, &weak_tab) else {
                return false;
            };
            let request_uri = action.request().and_then(|request| request.uri());
            if let Some(uri) = request_uri.as_deref()
                && !browser.agent_may_load(uri)
            {
                tracing::warn!("Automation is limited to other hosts: refused a navigation");
                browser.agent.refused.set(browser.agent.refused.get() + 1);
                decision.ignore();
                return true;
            }
            if action.is_user_gesture()
                && let Some(uri) = request_uri.as_deref()
                && tab.uri() == InternalList::Bookmarks.page()
                && let Some(bookmark) = internal_edit_target(uri)
            {
                browser.edit_bookmark(&bookmark);
                decision.ignore();
                return true;
            }
            if action.is_user_gesture()
                && let Some(uri) = request_uri.as_deref()
                && let Some(changed) = browser.handle_new_tab_action(&tab.uri(), uri)
            {
                if changed {
                    browser.refresh_new_tab_pages();
                }
                decision.ignore();
                return true;
            }
            if action.is_user_gesture()
                && let Some(uri) = request_uri.as_deref()
                && let Some(changed) = browser.handle_internal_action(&tab.uri(), uri)
            {
                if changed && let Some(view) = tab.view() {
                    browser.reload_internal_page(&tab, &view);
                }
                decision.ignore();
                return true;
            }
            // What the page asks for must pass the navigation policy. Loads
            // the browser itself started, and moves through the tab's own
            // history, were decided when they were first made.
            if let Some(target) = request_uri.as_deref()
                && let Some(view) = tab.view()
                && *view.requested.borrow() != target
                && !matches!(
                    action.navigation_type(),
                    webkit6::NavigationType::BackForward | webkit6::NavigationType::Reload
                )
            {
                // During a redirect the view already reports the new
                // address; the page that redirected is the one loading.
                let source = if action.is_redirect() {
                    view.requested.borrow().clone()
                } else {
                    view.page_address()
                };
                let gesture = action.is_user_gesture();
                let verdict = if action.is_redirect() {
                    crate::navigation::decide_redirect(&source, target, gesture)
                } else {
                    crate::navigation::decide(&source, target, gesture)
                };
                match verdict {
                    crate::navigation::Decision::Allow => {}
                    crate::navigation::Decision::Refuse(refusal) => {
                        tracing::warn!("Refused a page navigation: {refusal:?}");
                        // Only the user's own click is answered; a script
                        // must not be able to fill the window with notices.
                        if gesture {
                            browser.toast(refusal.message());
                        }
                        browser.agent.refused.set(browser.agent.refused.get() + 1);
                        if action.is_redirect() {
                            view.redirect_refused.set(true);
                        }
                        decision.ignore();
                        return true;
                    }
                    crate::navigation::Decision::External => {
                        browser.confirm_external(&source, target);
                        decision.ignore();
                        return true;
                    }
                }
            }
            // HTTPS-only mode upgrades a page in the engine, before it is
            // asked for (see `https_only::filter_rules`); the browser notes
            // it to offer the plain page if the secure one fails. Redirects
            // are noted when the main frame follows them.
            if kind == NavigationAction
                && !action.is_redirect()
                && let Some(target) = request_uri.as_deref()
                && let Some(view) = tab.view()
            {
                browser.note_upgrade(&view, target);
            }
            let target = request_uri.as_deref();
            let Some((workspace, _)) = browser.tab_position(&tab.id) else {
                return browser.hold_for_https_filter(decision, target);
            };
            let modifiers = gtk4::gdk::ModifierType::from_bits_truncate(action.modifiers());
            let background = action.mouse_button() == 2
                || modifiers.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
            if kind != NewWindowAction && !background {
                return browser.hold_for_https_filter(decision, target);
            }
            if action.is_user_gesture()
                && action.navigation_type() == webkit6::NavigationType::LinkClicked
                && let Some(uri) = action.request().and_then(|request| request.uri())
                && is_recordable_uri(&uri)
            {
                let foreground =
                    !background || modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
                let weak = Rc::downgrade(&browser);
                let private = tab.private;
                glib::idle_add_local_once(move || {
                    if let Some(browser) = weak.upgrade() {
                        browser.new_tab_in(workspace, &uri, foreground, private);
                    }
                });
                decision.ignore();
                return true;
            }
            // Script-opened windows become tabs through the `create` signal,
            // keeping `window.opener` for sign-in and payment pop-ups.
            browser.hold_for_https_filter(decision, target)
        });
        self.connect_web_features(tab, view);
        if let Some(view) = tab.view() {
            self.connect_inspector(&view);
        }
    }

    /// Asks before handing an address such as `mailto:` to another
    /// application. One question at a time: a page cannot stack dialogs.
    fn confirm_external(self: &Rc<Self>, source: &str, target: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if window.visible_dialog().is_some() {
            return;
        }
        let kind = crate::navigation::scheme(target).unwrap_or_default();
        let site = url::Url::parse(source)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| crate::i18n::tr("This page").to_owned());
        let alert = adw::AlertDialog::builder()
            .heading(crate::i18n::tr("Open in another application?"))
            .body(
                crate::i18n::tr("{site} wants to open a “{kind}” link:\n{url}")
                    .replace("{site}", &site)
                    .replace("{kind}", &kind)
                    .replace("{url}", &crate::navigation::shortened(target, 200)),
            )
            .build();
        alert.add_response("cancel", crate::i18n::tr("Cancel"));
        alert.add_response("open", crate::i18n::tr("Open Link"));
        alert.set_close_response("cancel");
        alert.set_default_response(Some("cancel"));
        let weak = window.downgrade();
        let target = target.to_owned();
        alert.connect_response(Some("open"), move |_, _| {
            let launcher = gtk4::UriLauncher::new(&target);
            launcher.launch(weak.upgrade().as_ref(), gio::Cancellable::NONE, |result| {
                if let Err(error) = result {
                    tracing::warn!("No application opened the link: {error}");
                }
            });
        });
        self.with_view(|_, view| view.show_link(None));
        alert.present(Some(&window));
    }

    fn is_active(&self, tab: &Tab) -> bool {
        self.active().is_some_and(|active| active.id == tab.id)
    }

    fn display_address(&self, tab: &Tab) {
        let uri = tab.uri();
        let omnibar = self.toolbar.omnibar();
        omnibar.set_text(address_text(&uri));
        let (certificate_failed, failed) = tab.view().map_or((false, false), |view| {
            (view.certificate_failed.get(), view.failed.get())
        });
        // An error page shows no connection state of its own.
        let security = if failed && !certificate_failed {
            Security::Local
        } else {
            Security::for_address(&uri, certificate_failed)
        };
        omnibar.set_security(security);
        omnibar.set_private(tab.private);
        self.refresh_bookmark(&uri);
    }

    /// Shows the address bar star for web pages, filled when `uri` is a
    /// saved bookmark.
    fn refresh_bookmark(&self, uri: &str) {
        let bookmarked =
            is_recordable_uri(uri).then(|| self.bookmarks.is_bookmarked(uri).unwrap_or(false));
        self.toolbar.omnibar().set_bookmark(bookmarked);
    }

    fn display_active_address(&self, tab: &Tab) {
        if self.is_active(tab) && !self.toolbar.omnibar().editing() {
            self.display_address(tab);
        }
    }

    fn refresh_view(&self, tab: &Tab, view: &TabView) {
        let loading = view.web.is_loading() && !view.failed.get();
        self.sidebar
            .tab_list()
            .update(&tab.id, &tab.title(), loading);
        self.refresh_toolbar(tab, view);
    }

    fn refresh_toolbar(&self, tab: &Tab, view: &TabView) {
        if self.is_active(tab) {
            self.toolbar.refresh(
                view.web.can_go_back(),
                view.web.can_go_forward(),
                view.web.is_loading() && !view.failed.get(),
                view.web.estimated_load_progress(),
            );
        }
    }

    fn toggle_bookmark(&self) {
        let Some(tab) = self.active() else { return };
        let uri = tab.uri();
        if !is_recordable_uri(&uri) {
            self.toast(crate::i18n::tr("Open a web page to bookmark it."));
            return;
        }
        let result = match self.bookmarks.is_bookmarked(&uri) {
            Ok(true) => self
                .bookmarks
                .remove_bookmark(&uri)
                .map(|()| crate::i18n::tr("Bookmark removed")),
            Ok(false) => self
                .bookmarks
                .add_bookmark(&uri, Some(&tab.title()))
                .map(|()| crate::i18n::tr("Bookmark saved")),
            Err(error) => Err(error),
        };
        self.refresh_bookmark(&uri);
        match result {
            Ok(message) => self.toast(message),
            Err(error) => {
                tracing::warn!("Could not change bookmark: {error}");
                self.toast(crate::i18n::tr(
                    "Could not change bookmark. Check disk space and profile permissions.",
                ));
            }
        }
    }

    /// Opens the dialog that edits the title and address of the bookmark
    /// saved for `uri`.
    fn edit_bookmark(self: &Rc<Self>, uri: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if window.visible_dialog().is_some() {
            return;
        }
        let title = match self.bookmarks.title(uri) {
            Ok(Some(title)) => title,
            Ok(None) => {
                self.toast(crate::i18n::tr("Bookmark this page before editing it."));
                return;
            }
            Err(error) => {
                tracing::warn!("Could not read bookmark: {error}");
                self.toast(crate::i18n::tr("The saved bookmark could not be read."));
                return;
            }
        };
        let fields = adw::PreferencesGroup::new();
        crate::a11y::name_rows(&fields, crate::i18n::tr("Edit Bookmark"));
        let title_row = adw::EntryRow::builder()
            .name("bookmark-title")
            .title(crate::i18n::tr("Title"))
            .text(&title)
            .activates_default(true)
            .build();
        let address_row = adw::EntryRow::builder()
            .name("bookmark-address")
            .title(crate::i18n::tr("Address"))
            .text(uri)
            .input_purpose(gtk4::InputPurpose::Url)
            .activates_default(true)
            .build();
        fields.add(&title_row);
        fields.add(&address_row);
        let alert = adw::AlertDialog::builder()
            .heading(crate::i18n::tr("Edit Bookmark"))
            .extra_child(&fields)
            .build();
        alert.add_response("cancel", crate::i18n::tr("Cancel"));
        alert.add_response("save", crate::i18n::tr("Save"));
        alert.set_close_response("cancel");
        alert.set_default_response(Some("save"));
        alert.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        // Save needs a title and a web address without credentials.
        let validate = {
            let dialog = alert.downgrade();
            let (title_row, address_row) = (title_row.downgrade(), address_row.downgrade());
            move || {
                let (Some(dialog), Some(title_row), Some(address_row)) =
                    (dialog.upgrade(), title_row.upgrade(), address_row.upgrade())
                else {
                    return;
                };
                let address_ok = is_recordable_uri(address_row.text().trim());
                if address_ok {
                    address_row.remove_css_class("error");
                } else {
                    address_row.add_css_class("error");
                }
                dialog.set_response_enabled(
                    "save",
                    address_ok && !title_row.text().trim().is_empty(),
                );
            }
        };
        validate();
        for row in [&title_row, &address_row] {
            let validate = validate.clone();
            row.connect_changed(move |_| validate());
        }
        alert.set_focus(Some(&title_row));
        let browser = Rc::downgrade(self);
        let uri = uri.to_owned();
        alert.connect_response(Some("save"), move |_, _| {
            let Some(browser) = browser.upgrade() else {
                return;
            };
            let (title, address) = (title_row.text(), address_row.text());
            let (title, address) = (title.trim(), address.trim());
            if title.is_empty() || !is_recordable_uri(address) {
                return;
            }
            use bitter_core::bookmarks::BookmarkUpdate;
            match browser.bookmarks.update(&uri, address, title) {
                Ok(BookmarkUpdate::Updated) => browser.toast(crate::i18n::tr("Bookmark updated")),
                Ok(BookmarkUpdate::Missing) => {
                    browser.toast(crate::i18n::tr("This bookmark was removed."))
                }
                Ok(BookmarkUpdate::AddressTaken) => browser.toast(crate::i18n::tr(
                    "Another bookmark already has this address.",
                )),
                Err(error) => {
                    tracing::warn!("Could not update bookmark: {error}");
                    browser.toast(crate::i18n::tr(
                        "Could not update bookmark. Check disk space and profile permissions.",
                    ));
                }
            }
            // The star and an open Bookmarks page follow the change.
            if let Some(tab) = browser.active() {
                browser.refresh_bookmark(&tab.uri());
            }
            for tab in browser.loaded_tabs() {
                if tab.uri() == "bitter://bookmarks"
                    && let Some(view) = tab.view()
                {
                    browser.reload_internal_page(&tab, &view);
                }
            }
        });
        alert.present(Some(&window));
    }

    fn record_history(&self, uri: &str, title: Option<&str>) {
        if !is_recordable_uri(uri) {
            return;
        }
        self.report_history_write(self.history.add_visit(uri, title));
    }

    fn report_history_write(&self, result: Result<(), impl std::fmt::Display>) {
        match result {
            Ok(()) => self.history_failed.set(false),
            Err(error) if !self.history_failed.replace(true) => {
                tracing::warn!("Could not record a history visit: {error}");
                self.toast(crate::i18n::tr(
                    "History could not be saved. Check disk space and profile permissions.",
                ));
            }
            Err(_) => {}
        }
    }

    /// Runs an action link from an internal page. Only the history and
    /// bookmarks pages may trigger these, each for its own list: a web page
    /// linking to the same address must not be able to delete the user's
    /// history or bookmarks.
    fn handle_internal_action(&self, source: &str, uri: &str) -> Option<bool> {
        let (list, target) = internal_delete_target(uri)?;
        if !is_internal_action_source(source, list) {
            return None;
        }
        let result = match list {
            InternalList::History => self.history.remove(&target),
            InternalList::Bookmarks => self
                .bookmarks
                .is_bookmarked(&target)
                .and_then(|saved| self.bookmarks.remove_bookmark(&target).map(|()| saved)),
        };
        match result {
            Ok(changed) => Some(changed),
            Err(error) => {
                tracing::warn!("Could not remove an entry from {list:?}: {error}");
                self.toast(match list {
                    InternalList::History => crate::i18n::tr(
                        "Could not remove history entry. Check disk space and profile permissions.",
                    ),
                    InternalList::Bookmarks => crate::i18n::tr(
                        "Could not remove bookmark. Check disk space and profile permissions.",
                    ),
                });
                Some(false)
            }
        }
    }

    /// Writes an internal page again after its list changed. While a load
    /// is under way this waits for its end, once for any number of changes:
    /// of several loads started before the first one began, the engine can
    /// lose the last one and leave the page blank (two CI runs, 2026-12-22).
    fn reload_internal_page(&self, tab: &Tab, view: &TabView) {
        if view.web.is_loading() {
            view.refresh_due.set(true);
            return;
        }
        let uri = tab.uri();
        if uri.starts_with("bitter://") {
            self.navigate(tab, view, &uri);
        }
    }
}

fn upgrade(browser: &Weak<Browser>, tab: &Weak<Tab>) -> Option<(Rc<Browser>, Rc<Tab>)> {
    Some((browser.upgrade()?, tab.upgrade()?))
}

fn home_title(private: bool) -> &'static str {
    crate::i18n::tr(if private { "Private Tab" } else { "New Tab" })
}

/// The selected index to save when private tabs are left out of a
/// workspace: the same tab when it is saved, otherwise the saved tab before
/// it, or the first one.
fn saved_selection(private: &[bool], selected: usize) -> usize {
    let before = private
        .iter()
        .take(selected.min(private.len()))
        .filter(|private| !**private)
        .count();
    if private.get(selected).copied().unwrap_or(true) {
        before.saturating_sub(1)
    } else {
        before
    }
}

fn selection_after_close(selected: usize, removed: usize, remaining: usize) -> usize {
    (selected - usize::from(removed < selected)).min(remaining.saturating_sub(1))
}

/// Why the engine refused a site's certificate, for the blocking page.
/// The engine can report several problems; the one that most likely
/// explains the others comes first.
fn certificate_problem(errors: gio::TlsCertificateFlags) -> &'static str {
    use gio::TlsCertificateFlags as Flags;
    let reasons: [(Flags, &str); 6] = [
        (
            Flags::UNKNOWN_CA,
            crate::i18n::tr("The certificate is not from an authority this browser trusts."),
        ),
        (
            Flags::REVOKED,
            crate::i18n::tr("The certificate was revoked by its issuer."),
        ),
        (
            Flags::BAD_IDENTITY,
            crate::i18n::tr("The certificate was issued for another site."),
        ),
        (
            Flags::EXPIRED,
            crate::i18n::tr(
                "The certificate has expired. If your computer's date is wrong, correct it and try again.",
            ),
        ),
        (
            Flags::NOT_ACTIVATED,
            crate::i18n::tr(
                "The certificate is not valid yet. If your computer's date is wrong, correct it and try again.",
            ),
        ),
        (
            Flags::INSECURE,
            crate::i18n::tr("The certificate uses an algorithm that is no longer secure."),
        ),
    ];
    reasons
        .iter()
        .find(|(flag, _)| errors.contains(*flag))
        .map_or(
            crate::i18n::tr("The site's certificate could not be verified."),
            |(_, reason)| reason,
        )
}

fn address_text(uri: &str) -> &str {
    if matches!(uri, HOME_URI | "bitter://newtab/") {
        ""
    } else {
        uri
    }
}

fn is_recordable_uri(uri: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

#[derive(Debug, PartialEq, Eq)]
enum Target {
    Address(String),
    Search(String),
}

const ZOOM_LEVELS: [f64; 13] = [
    0.3, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];

/// The site key for remembered zoom: the host of web addresses only.
fn zoom_host(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri).ok()?;
    matches!(url.scheme(), "http" | "https")
        .then(|| url.host_str().map(str::to_ascii_lowercase))
        .flatten()
}

/// Returns the next preset zoom level above or below `current`.
fn next_zoom(current: f64, zoom_in: bool) -> f64 {
    const EPSILON: f64 = 0.001;
    if zoom_in {
        ZOOM_LEVELS
            .into_iter()
            .find(|level| *level > current + EPSILON)
            .unwrap_or(ZOOM_LEVELS[ZOOM_LEVELS.len() - 1])
    } else {
        ZOOM_LEVELS
            .into_iter()
            .rev()
            .find(|level| *level < current - EPSILON)
            .unwrap_or(ZOOM_LEVELS[0])
    }
}

/// Downloads main-frame responses the engine cannot display and those the
/// server marks as attachments. Other responses keep WebKit's default.
fn decide_response(decision: &webkit6::PolicyDecision) -> bool {
    let Some(policy) = decision.downcast_ref::<webkit6::ResponsePolicyDecision>() else {
        return false;
    };
    if !policy.is_main_frame_main_resource() {
        return false;
    }
    let attachment = policy
        .response()
        .and_then(|response| response.http_headers())
        .and_then(|headers| headers.content_disposition())
        .is_some_and(|(disposition, _)| is_attachment(&disposition));
    if attachment || !policy.is_mime_type_supported() {
        decision.download();
        return true;
    }
    false
}

/// The address of a page's document, after any redirects, when `decision`
/// is about one.
fn main_document_uri(decision: &webkit6::PolicyDecision) -> Option<String> {
    let policy = decision.downcast_ref::<webkit6::ResponsePolicyDecision>()?;
    if !policy.is_main_frame_main_resource() {
        return None;
    }
    policy
        .response()
        .and_then(|response| response.uri())
        .or_else(|| policy.request().and_then(|request| request.uri()))
        .map(|uri| uri.to_string())
        .filter(|uri| !uri.is_empty())
}

fn is_attachment(disposition: &str) -> bool {
    disposition.trim().eq_ignore_ascii_case("attachment")
}

/// Accepts addresses handed over by the desktop, such as links opened from
/// other applications, and rejects schemes the browser does not load.
fn external_uri(uri: &str) -> Option<String> {
    let parsed = url::Url::parse(uri.trim()).ok()?;
    let supported = match parsed.scheme() {
        "http" | "https" => parsed.host().is_some(),
        "file" => true,
        _ => false,
    };
    supported.then(|| parsed.into())
}

fn navigation_target(input: &str, engine: SearchEngine) -> Result<Option<Target>, &'static str> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    if matches!(
        input,
        HOME_URI | "bitter://history" | "bitter://bookmarks" | "bitter://settings" | "about:blank"
    ) {
        return Ok(Some(Target::Address(input.to_owned())));
    }

    let (first, remainder) = input.split_once(':').unwrap_or(("", ""));
    let in_authority =
        first.contains('.') || first.starts_with('[') || first.eq_ignore_ascii_case("localhost");
    let host_suffix = !remainder.is_empty()
        && remainder
            .split('/')
            .next()
            .is_some_and(|port| port.bytes().all(|byte| byte.is_ascii_digit()));
    let explicit = first
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic())
        && first
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte))
        && !(in_authority && host_suffix);
    if explicit && (remainder.starts_with("//") || !input.contains(char::is_whitespace)) {
        let scheme = first.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https" | "file") {
            return Err("This address scheme is unavailable.");
        }
        let authority = remainder
            .strip_prefix("//")
            .and_then(|rest| rest.split(['/', '?', '#']).next());
        if matches!(scheme.as_str(), "http" | "https") && authority.unwrap_or_default().is_empty() {
            return Err(crate::i18n::tr("Enter a complete web address."));
        }
        let uri = url::Url::parse(input).map_err(|_| crate::i18n::tr("Enter a valid address."))?;
        return Ok(Some(Target::Address(uri.into())));
    }

    let host = input.split(['/', '?', '#']).next().unwrap_or_default();
    if !input.contains(char::is_whitespace)
        && (host.starts_with('[')
            || host.contains('.')
            || host.eq_ignore_ascii_case("localhost")
            || host.to_ascii_lowercase().starts_with("localhost:"))
    {
        let uri = url::Url::parse(&format!("https://{input}"))
            .map_err(|_| crate::i18n::tr("Enter a valid address."))?;
        return Ok(Some(Target::Address(uri.into())));
    }
    Ok(Some(Target::Search(engine.search_url(input))))
}

/// The lists whose internal page can delete its own entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InternalList {
    History,
    Bookmarks,
}

impl InternalList {
    fn page(self) -> &'static str {
        match self {
            Self::History => "bitter://history",
            Self::Bookmarks => "bitter://bookmarks",
        }
    }
}

fn is_internal_action_source(source: &str, list: InternalList) -> bool {
    source == list.page()
}

/// Parses `bitter://history/delete?url=…` and its bookmarks counterpart.
fn internal_delete_target(uri: &str) -> Option<(InternalList, String)> {
    let parsed = url::Url::parse(uri).ok()?;
    if parsed.scheme() != "bitter" || parsed.path() != "/delete" {
        return None;
    }
    let list = match parsed.host_str()? {
        "history" => InternalList::History,
        "bookmarks" => InternalList::Bookmarks,
        _ => return None,
    };
    parsed
        .query_pairs()
        .find_map(|(name, value)| (name == "url").then(|| value.into_owned()))
        .map(|target| (list, target))
}

/// Parses `bitter://bookmarks/edit?url=…`, the Bookmarks page's edit link.
fn internal_edit_target(uri: &str) -> Option<String> {
    let parsed = url::Url::parse(uri).ok()?;
    (parsed.scheme() == "bitter"
        && parsed.host_str() == Some("bookmarks")
        && parsed.path() == "/edit")
        .then(|| {
            parsed
                .query_pairs()
                .find_map(|(name, value)| (name == "url").then(|| value.into_owned()))
        })
        .flatten()
}

/// Tab menu actions; each takes the tab id as its parameter.
const TAB_VERBS: [&str; 17] = [
    "tab_pin",
    "tab_new_folder",
    "tab_leave_folder",
    "tab_close",
    "tab_close_others",
    "tab_duplicate",
    "tab_move_workspace",
    "tab_move_1",
    "tab_move_2",
    "tab_move_3",
    "tab_move_4",
    "tab_move_5",
    "tab_reload",
    "tab_copy_address",
    "tab_toggle_mute",
    "tab_unload",
    "tab_split",
];

fn other_workspace(workspace: WorkspaceId) -> WorkspaceId {
    match workspace {
        WorkspaceId::Main => WorkspaceId::Second,
        WorkspaceId::Second | WorkspaceId::Fifth => WorkspaceId::Main,
        WorkspaceId::Third => WorkspaceId::Fourth,
        WorkspaceId::Fourth => WorkspaceId::Fifth,
    }
}

/// Maps Ctrl+1 … Ctrl+9 to a tab index: 9 is the last tab, and positions
/// past the end select nothing.
fn position_index(position: i32, count: usize) -> Option<usize> {
    match usize::try_from(position).ok()? {
        0 => None,
        _ if count == 0 => None,
        9 => Some(count - 1),
        position if position <= count => Some(position - 1),
        _ => None,
    }
}

/// The status of the page's answer, when it is an error.
fn error_status(web: &webkit6::WebView) -> Option<u32> {
    let status = web.main_resource()?.response()?.status_code();
    (400..600).contains(&status).then_some(status)
}

#[cfg(test)]
mod a11y_tests;
#[cfg(test)]
mod browser_tests;
#[cfg(test)]
mod clearing_tests;
#[cfg(test)]
mod content_blocking_tests;
#[cfg(test)]
mod https_only_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod sandbox_tests;
#[cfg(test)]
mod select_tests;
#[cfg(test)]
mod tab_tests;
#[cfg(test)]
mod tls_tests;
#[cfg(test)]
mod zoom_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_certificate_gives_the_reason_that_explains_the_rest() {
        use gio::TlsCertificateFlags as Flags;
        assert!(certificate_problem(Flags::UNKNOWN_CA | Flags::EXPIRED).contains("authority"));
        assert!(certificate_problem(Flags::REVOKED | Flags::BAD_IDENTITY).contains("revoked"));
        assert!(certificate_problem(Flags::BAD_IDENTITY | Flags::EXPIRED).contains("another site"));
        assert!(certificate_problem(Flags::EXPIRED).contains("expired"));
        assert!(certificate_problem(Flags::NOT_ACTIVATED).contains("not valid yet"));
        assert!(certificate_problem(Flags::INSECURE).contains("algorithm"));
        assert_eq!(
            certificate_problem(Flags::GENERIC_ERROR),
            "The site's certificate could not be verified."
        );
    }

    #[test]
    fn zoom_steps_through_presets_and_stops_at_the_limits() {
        assert_eq!(next_zoom(1.0, true), 1.1);
        assert_eq!(next_zoom(1.0, false), 0.9);
        assert_eq!(next_zoom(1.17, true), 1.25);
        assert_eq!(next_zoom(1.17, false), 1.1);
        assert_eq!(next_zoom(3.0, true), 3.0);
        assert_eq!(next_zoom(0.3, false), 0.3);
        assert_eq!(next_zoom(5.0, false), 3.0);
    }

    #[test]
    fn only_a_list_page_may_run_its_own_internal_actions() {
        use InternalList::*;
        assert!(is_internal_action_source("bitter://history", History));
        assert!(is_internal_action_source("bitter://bookmarks", Bookmarks));
        assert!(!is_internal_action_source("bitter://bookmarks", History));
        assert!(!is_internal_action_source("bitter://history", Bookmarks));
        for list in [History, Bookmarks] {
            assert!(!is_internal_action_source("bitter://newtab", list));
            assert!(!is_internal_action_source("https://evil.test/", list));
            assert!(!is_internal_action_source(
                "https://evil.test/bitter://history",
                list
            ));
        }
    }

    #[test]
    fn tab_positions_map_to_indexes_and_nine_is_last() {
        assert_eq!(position_index(1, 3), Some(0));
        assert_eq!(position_index(3, 3), Some(2));
        assert_eq!(position_index(4, 3), None);
        assert_eq!(position_index(9, 3), Some(2));
        assert_eq!(position_index(9, 12), Some(11));
        assert_eq!(position_index(8, 12), Some(7));
        assert_eq!(position_index(0, 3), None);
        assert_eq!(position_index(-1, 3), None);
        assert_eq!(position_index(1, 0), None);
        assert_eq!(position_index(9, 0), None);
    }

    #[test]
    fn only_bookmark_edit_links_name_a_bookmark_to_edit() {
        let encoded: String =
            url::form_urlencoded::byte_serialize(b"https://example.test/?q=a b").collect();
        assert_eq!(
            internal_edit_target(&format!("bitter://bookmarks/edit?url={encoded}")).as_deref(),
            Some("https://example.test/?q=a b")
        );
        for rejected in [
            "bitter://bookmarks/edit",
            "bitter://bookmarks/edit?other=x",
            "bitter://history/edit?url=x",
            "bitter://bookmarks/delete?url=x",
            "https://bookmarks/edit?url=x",
            "nonsense",
        ] {
            assert_eq!(internal_edit_target(rejected), None, "{rejected}");
        }
    }

    #[test]
    fn saved_selection_skips_private_tabs() {
        let (o, p) = (false, true);
        assert_eq!(saved_selection(&[o, o, o], 2), 2);
        assert_eq!(saved_selection(&[o, p, o], 2), 1);
        // A selected private tab saves the tab before it.
        assert_eq!(saved_selection(&[o, o, p], 2), 1);
        assert_eq!(saved_selection(&[o, p, p, o], 2), 0);
        assert_eq!(saved_selection(&[p, o, o], 0), 0);
        assert_eq!(saved_selection(&[p, p], 1), 0);
        assert_eq!(saved_selection(&[], 0), 0);
        assert_eq!(saved_selection(&[o], 5), 0);
        assert_eq!(home_title(true), "Private Tab");
        assert_eq!(home_title(false), "New Tab");
    }

    #[test]
    fn workspaces_alternate() {
        assert_eq!(other_workspace(WorkspaceId::Main), WorkspaceId::Second);
        assert_eq!(other_workspace(WorkspaceId::Second), WorkspaceId::Main);
    }

    #[test]
    fn internal_delete_target_accepts_only_list_delete_actions() {
        let encoded: String =
            url::form_urlencoded::byte_serialize(b"https://example.test/?q=a b").collect();
        let target = Some("https://example.test/?q=a b".to_owned());
        assert_eq!(
            internal_delete_target(&format!("bitter://history/delete?url={encoded}")),
            target.clone().map(|target| (InternalList::History, target))
        );
        assert_eq!(
            internal_delete_target(&format!("bitter://bookmarks/delete?url={encoded}")),
            target.map(|target| (InternalList::Bookmarks, target))
        );
        for rejected in [
            "bitter://history/delete",
            "bitter://history/delete?other=x",
            "bitter://history/remove?url=x",
            "bitter://newtab/delete?url=x",
            "https://history/delete?url=x",
            "not an address",
        ] {
            assert_eq!(internal_delete_target(rejected), None, "{rejected}");
        }
    }

    #[test]
    fn zoom_is_remembered_per_web_host_only() {
        assert_eq!(
            zoom_host("https://Docs.Example.test/a?b").as_deref(),
            Some("docs.example.test")
        );
        assert_eq!(
            zoom_host("http://127.0.0.1:8080/x").as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(zoom_host("bitter://history"), None);
        assert_eq!(zoom_host("file:///tmp/a.html"), None);
        assert_eq!(zoom_host("not a url"), None);
    }

    #[test]
    fn only_attachment_dispositions_force_downloads() {
        assert!(is_attachment("attachment"));
        assert!(is_attachment(" Attachment "));
        assert!(!is_attachment("inline"));
        assert!(!is_attachment(""));
    }

    #[test]
    fn external_addresses_keep_supported_schemes_only() {
        assert_eq!(
            external_uri("HTTPS://Example.test/a?b#c").as_deref(),
            Some("https://example.test/a?b#c")
        );
        assert_eq!(
            external_uri("file:///tmp/page%20one.html").as_deref(),
            Some("file:///tmp/page%20one.html")
        );
        for rejected in [
            "javascript:alert(1)",
            "data:text/html,hi",
            "bitter://settings",
            "https://",
            "ftp://example.test/",
            "not a uri",
        ] {
            assert_eq!(external_uri(rejected), None, "{rejected}");
        }
    }

    #[test]
    fn distinguishes_search_urls_hosts_and_unsupported_explicit_schemes() {
        for engine in SearchEngine::ALL {
            assert_eq!(
                navigation_target(" português café ", engine),
                Ok(Some(Target::Search(engine.search_url("português café"))))
            );
            assert_eq!(
                navigation_target(" HTTPS://example.test/route ", engine),
                Ok(Some(Target::Address("https://example.test/route".into())))
            );
            assert_eq!(
                navigation_target("example.test:8443", engine),
                Ok(Some(Target::Address("https://example.test:8443/".into())))
            );
            assert_eq!(
                navigation_target("localhost:8080/path", engine),
                Ok(Some(Target::Address("https://localhost:8080/path".into())))
            );
            assert_eq!(
                navigation_target("[::1]:8080", engine),
                Ok(Some(Target::Address("https://[::1]:8080/".into())))
            );
            assert_eq!(
                navigation_target("bitter://settings", engine),
                Ok(Some(Target::Address("bitter://settings".into())))
            );
            assert_eq!(navigation_target("  ", engine), Ok(None));
            for invalid in [
                "https://",
                "https:///path",
                "custom:destination",
                "bitter://unknown",
                "example.test:99999",
            ] {
                assert!(navigation_target(invalid, engine).is_err(), "{invalid}");
            }
        }
    }

    #[test]
    fn closing_uses_the_nearest_tab_and_keeps_other_selections() {
        assert_eq!(selection_after_close(2, 0, 3), 1);
        assert_eq!(selection_after_close(1, 1, 3), 1);
        assert_eq!(selection_after_close(3, 3, 3), 2);
        assert_eq!(selection_after_close(1, 2, 3), 1);
        assert_eq!(selection_after_close(0, 0, 0), 0);
    }

    #[test]
    fn address_text_hides_internal_and_blank_pages() {
        assert_eq!(address_text(HOME_URI), "");
        assert_eq!(address_text("bitter://newtab/"), "");
        assert_eq!(address_text("bitter://history"), "bitter://history");
        assert_eq!(
            address_text("https://example.test/"),
            "https://example.test/"
        );
    }

    #[test]
    fn recordable_uris_exclude_internal_pages_and_credentials() {
        assert!(is_recordable_uri("https://example.test/"));
        assert!(is_recordable_uri("http://127.0.0.1:8080/"));
        assert!(!is_recordable_uri("bitter://history"));
        assert!(!is_recordable_uri("file:///tmp/page"));
        assert!(!is_recordable_uri("not a url"));
        assert!(!is_recordable_uri("https://user@example.test/"));
        assert!(!is_recordable_uri("https://user:pass@example.test/"));
    }

    #[test]
    fn navigation_target_accepts_hosts_and_rejects_other_schemes() {
        for engine in SearchEngine::ALL {
            assert_eq!(
                navigation_target("Example.Test", engine),
                Ok(Some(Target::Address("https://example.test/".into())))
            );
            assert_eq!(
                navigation_target("HTTPS://EXAMPLE.TEST/", engine),
                Ok(Some(Target::Address("https://example.test/".into())))
            );
            assert_eq!(
                navigation_target("http://a.test", engine),
                Ok(Some(Target::Address("http://a.test/".into())))
            );
            assert_eq!(
                navigation_target("file:///tmp/x.html", engine),
                Ok(Some(Target::Address("file:///tmp/x.html".into())))
            );
            assert_eq!(
                navigation_target("about:blank", engine),
                Ok(Some(Target::Address("about:blank".into())))
            );
            assert_eq!(
                navigation_target("bitter://newtab", engine),
                Ok(Some(Target::Address("bitter://newtab".into())))
            );
            assert_eq!(
                navigation_target("ftp://example.test/", engine),
                Err("This address scheme is unavailable.")
            );
            assert_eq!(
                navigation_target("mailto:someone@example.test", engine),
                Err("This address scheme is unavailable.")
            );
            assert_eq!(navigation_target("", engine), Ok(None));
        }
    }
}
