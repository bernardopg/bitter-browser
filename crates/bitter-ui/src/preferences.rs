use bitter_core::config::{
    ConfigError, ConfigStore, Density, ManualProxy, Preferences, ProxyMode, SaveOutcome,
    SearchEngine, Theme, UnloadDelay, ZOOM_PERCENTS,
};
use bitter_core::records::{Permission, SitePermission};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

pub type PreferenceState = Rc<RefCell<Result<ConfigStore, ConfigError>>>;

/// Rebuilds the permission list after a change.
type Refill = RefCell<Option<Box<dyn Fn()>>>;

/// Settings pages, by name.
pub const GENERAL: &str = "general";
pub const APPEARANCE: &str = "appearance";
pub const PRIVACY: &str = "privacy";
pub const PERMISSIONS: &str = "permissions";
pub const ADVANCED: &str = "advanced";

/// What to remove when clearing browsing data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearRequest {
    /// Unix seconds; `None` clears everything.
    pub since: Option<i64>,
    pub history: bool,
    pub site_data: bool,
    pub cache: bool,
    pub downloads: bool,
}

/// A file the user can export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    /// Bookmarks in the HTML format every browser imports.
    Bookmarks,
    /// Bookmarks and history in Bitter Browser's JSON backup format.
    Backup,
}

impl ExportKind {
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Bookmarks => "bitter-browser-bookmarks.html",
            Self::Backup => "bitter-browser-backup.json",
        }
    }
}

/// What a backup file holds, shown before anything is imported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackupPreview {
    pub bookmarks: usize,
    pub history: usize,
    /// Entries left out: not web addresses, duplicates or over a limit.
    pub skipped: usize,
}

fn counted(count: usize, one: &str, many: &str) -> String {
    match count {
        1 => format!("1 {}", crate::i18n::tr(one)),
        count => format!("{count} {}", crate::i18n::tr(many)),
    }
}

/// The question asked before an import, or `None` when the file has
/// nothing that can be imported.
pub fn import_question(preview: BackupPreview) -> Option<String> {
    let mut parts = Vec::new();
    if preview.bookmarks > 0 {
        parts.push(counted(preview.bookmarks, "bookmark", "bookmarks"));
    }
    if preview.history > 0 {
        parts.push(counted(preview.history, "history entry", "history entries"));
    }
    if parts.is_empty() {
        return None;
    }
    let mut question = crate::i18n::tr(
        "The file holds {items}. Bookmarks and history you already have are kept as they are.",
    )
    .replace("{items}", &parts.join(crate::i18n::tr(" and ")));
    if preview.skipped > 0 {
        let skipped = if preview.skipped == 1 {
            crate::i18n::tr(" 1 entry is left out because it is not a web address or is repeated.")
                .to_owned()
        } else {
            crate::i18n::tr(
                " {count} entries are left out because they are not a web address or are repeated.",
            )
            .replace("{count}", &preview.skipped.to_string())
        };
        question.push_str(&skipped);
    }
    Some(question)
}

/// The browser state the settings show and change, besides the config file.
pub trait Hooks {
    /// Called after preferences were saved, to apply them.
    fn applied(&self, preferences: Preferences);
    fn site_permissions(&self) -> Vec<SitePermission>;
    /// Remembers an answer, or forgets it with `None`.
    fn set_permission(&self, origin: &str, permission: Permission, allowed: Option<bool>);
    fn reset_permissions(&self);
    fn unblocked_sites(&self) -> Vec<String>;
    fn set_unblocked(&self, host: &str, unblocked: bool);
    fn blocking_status(&self) -> String;
    fn update_filter_lists(&self);
    fn clear_data(&self, request: ClearRequest, done: Box<dyn FnOnce(Result<(), String>)>);
    /// Writes an export to `path`. Returns what to tell the user.
    fn export(&self, kind: ExportKind, path: &Path) -> Result<String, String>;
    /// Reads a backup or bookmark file without importing it.
    fn preview_backup(&self, path: &Path) -> Result<BackupPreview, String>;
    /// Imports a backup or bookmark file. Returns what to tell the user.
    fn import_backup(&self, path: &Path) -> Result<String, String>;
    /// The web address new tabs open instead of the browser's page.
    fn start_address(&self) -> Option<String>;
    /// Makes new tabs open `address`, or the browser's page with `None`.
    fn set_start_address(&self, address: Option<String>) -> Result<(), String>;
    /// Opens the Keyboard Shortcuts dialog over the preferences.
    fn show_shortcuts(&self, parent: &adw::PreferencesDialog);
}

pub fn current(state: &PreferenceState) -> Preferences {
    state
        .borrow()
        .as_ref()
        .map_or_else(|_| Preferences::default(), ConfigStore::current)
}

pub fn apply_theme(theme: Theme) {
    let scheme = match theme {
        Theme::System => adw::ColorScheme::Default,
        Theme::Light => adw::ColorScheme::ForceLight,
        Theme::Dark => adw::ColorScheme::ForceDark,
    };
    adw::StyleManager::default().set_color_scheme(scheme);
}

pub fn present(
    parent: &impl IsA<gtk4::Widget>,
    state: &PreferenceState,
    hooks: Rc<dyn Hooks>,
    page: &str,
) {
    let dialog = build_dialog(state, hooks);
    dialog.set_visible_page_name(page);
    dialog.present(Some(parent));
}

/// Banners on every page that report the last save problem.
#[derive(Clone)]
struct Feedback(Rc<Vec<adw::Banner>>);

impl Feedback {
    fn show(&self, title: &str) {
        for banner in self.0.iter() {
            banner.set_title(title);
            banner.set_revealed(true);
        }
    }

    fn hide(&self) {
        for banner in self.0.iter() {
            banner.set_revealed(false);
        }
    }
}

struct Context {
    dialog: glib::WeakRef<adw::PreferencesDialog>,
    state: PreferenceState,
    hooks: Rc<dyn Hooks>,
    feedback: Feedback,
    editable: bool,
    /// Messages shown as toasts or error dialogs, so tests can read them.
    #[cfg(test)]
    notices: RefCell<Vec<String>>,
}

impl Context {
    /// Confirms something that worked with a toast in the dialog.
    fn notify(&self, message: &str) {
        #[cfg(test)]
        self.notices.borrow_mut().push(message.to_owned());
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.add_toast(adw::Toast::new(message));
        }
    }

    /// Reports a failure the user has to read.
    fn report(&self, heading: &str, detail: &str) {
        #[cfg(test)]
        self.notices
            .borrow_mut()
            .push(format!("{heading}: {detail}"));
        if let Some(dialog) = self.dialog.upgrade() {
            message(heading, detail).present(Some(&dialog));
        }
    }
}

fn build_dialog(state: &PreferenceState, hooks: Rc<dyn Hooks>) -> adw::PreferencesDialog {
    build(state, hooks).0
}

fn build(state: &PreferenceState, hooks: Rc<dyn Hooks>) -> (adw::PreferencesDialog, Rc<Context>) {
    let dialog = adw::PreferencesDialog::builder()
        .title(crate::i18n::tr("Bitter Browser Preferences"))
        .search_enabled(true)
        .content_width(880)
        .content_height(680)
        .build();
    let load_issue = state.borrow().as_ref().err().map(ToString::to_string);
    let pages = [
        (GENERAL, "General", "preferences-system-symbolic"),
        (
            APPEARANCE,
            "Appearance",
            "preferences-desktop-appearance-symbolic",
        ),
        (PRIVACY, "Privacy", "preferences-system-privacy-symbolic"),
        (PERMISSIONS, "Permissions", "system-lock-screen-symbolic"),
        (ADVANCED, "Advanced", "applications-engineering-symbolic"),
    ]
    .map(|(name, title, icon)| {
        let page = adw::PreferencesPage::builder()
            .name(name)
            .title(crate::i18n::tr(title))
            .icon_name(icon)
            .build();
        dialog.add(&page);
        page
    });
    let mut banners = Vec::new();
    for page in &pages {
        let group = adw::PreferencesGroup::new();
        if let Some(error) = &load_issue {
            group.set_title(crate::i18n::tr("Settings could not be loaded"));
            group.set_description(Some(crate::i18n::tr("Defaults are active.")));
            group.add(
                &adw::ActionRow::builder()
                    .title(crate::i18n::tr("Configuration file"))
                    .subtitle(
                        crate::i18n::tr(
                            "{error}\nCorrect the file or move it to a backup, then restart.",
                        )
                        .replace("{error}", &error.to_string()),
                    )
                    .subtitle_selectable(true)
                    .use_markup(false)
                    .build(),
            );
        } else {
            let banner = adw::Banner::new("");
            banner.set_use_markup(false);
            group.add(&banner);
            banners.push(banner);
        }
        page.add(&group);
    }
    let context = Rc::new(Context {
        dialog: dialog.downgrade(),
        state: state.clone(),
        hooks,
        feedback: Feedback(Rc::new(banners)),
        editable: load_issue.is_none(),
        #[cfg(test)]
        notices: RefCell::default(),
    });
    let [general, appearance, privacy, permissions, advanced] = &pages;
    general_page(&context, general);
    appearance_page(&context, appearance);
    privacy_page(&context, privacy);
    permissions_page(&context, permissions);
    advanced_page(&context, advanced);
    // Rows hold the context weakly; the dialog keeps it for its lifetime.
    let kept = context.clone();
    dialog.connect_closed(move |_| {
        let _ = &kept;
    });
    (dialog, context)
}

fn group(
    page: &adw::PreferencesPage,
    title: &str,
    description: Option<&str>,
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(crate::i18n::tr(title))
        .build();
    group.set_description(description.map(crate::i18n::tr));
    page.add(&group);
    group
}

fn switch(
    context: &Rc<Context>,
    group: &adw::PreferencesGroup,
    title: &str,
    subtitle: &str,
    get: fn(&Preferences) -> bool,
    set: fn(&mut Preferences, bool),
) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder()
        .title(crate::i18n::tr(title))
        .subtitle(crate::i18n::tr(subtitle))
        .active(get(&current(&context.state)))
        .sensitive(context.editable)
        .build();
    group.add(&row);
    if context.editable {
        let weak = Rc::downgrade(context);
        row.connect_active_notify(move |row| {
            let Some(context) = weak.upgrade() else {
                return;
            };
            let previous = current(&context.state);
            if row.is_active() == get(&previous) {
                return;
            }
            let mut next = previous;
            set(&mut next, row.is_active());
            if !save(&context, next) {
                row.set_active(get(&previous));
            }
        });
    }
    row
}

fn choice<T: Copy + PartialEq + 'static>(
    context: &Rc<Context>,
    group: &adw::PreferencesGroup,
    title: &str,
    subtitle: &str,
    choices: Vec<(T, String)>,
    get: fn(&Preferences) -> T,
    set: fn(&mut Preferences, T),
) -> adw::ComboRow {
    let labels: Vec<&str> = choices
        .iter()
        .map(|(_, label)| crate::i18n::tr(label))
        .collect();
    let selected = index_of(&choices, get(&current(&context.state)));
    let row = adw::ComboRow::builder()
        .title(crate::i18n::tr(title))
        .subtitle(crate::i18n::tr(subtitle))
        .model(&gtk4::StringList::new(&labels))
        .selected(selected)
        .sensitive(context.editable)
        .build();
    group.add(&row);
    if context.editable {
        let weak = Rc::downgrade(context);
        row.connect_selected_notify(move |row| {
            let Some(context) = weak.upgrade() else {
                return;
            };
            let Some(&(value, _)) = choices.get(row.selected() as usize) else {
                return;
            };
            let previous = current(&context.state);
            if value == get(&previous) {
                return;
            }
            let mut next = previous;
            set(&mut next, value);
            if !save(&context, next) {
                row.set_selected(index_of(&choices, get(&previous)));
            }
        });
    }
    row
}

fn index_of<T: PartialEq>(choices: &[(T, String)], value: T) -> u32 {
    choices
        .iter()
        .position(|(candidate, _)| *candidate == value)
        .unwrap_or_default() as u32
}

fn default_browser_row(group: &adw::PreferencesGroup) {
    use crate::default_browser::{self, RowState};
    let row = adw::ActionRow::builder()
        .title(crate::i18n::tr("Default browser"))
        .use_markup(false)
        .build();
    group.add(&row);
    match default_browser::row_state(default_browser::support(), default_browser::is_default) {
        RowState::SystemSettings => {
            row.set_subtitle(crate::i18n::tr(
                "Choose Bitter Browser under Default Applications in your system settings",
            ));
            return;
        }
        RowState::IsDefault => {
            row.set_subtitle(crate::i18n::tr(
                "Bitter Browser opens web links on this computer",
            ));
            return;
        }
        RowState::CanMakeDefault => {}
    }
    row.set_subtitle(crate::i18n::tr(
        "Another application opens web links on this computer",
    ));
    let button = gtk4::Button::builder()
        .label(crate::i18n::tr("Make Default"))
        .valign(gtk4::Align::Center)
        .css_classes(vec!["suggested-action"])
        .build();
    row.add_suffix(&button);
    button.connect_clicked(glib::clone!(
        #[weak]
        row,
        move |button| match default_browser::make_default() {
            Ok(()) => {
                row.set_subtitle(crate::i18n::tr(
                    "Bitter Browser opens web links on this computer",
                ));
                button.set_visible(false);
            }
            Err(error) => row.set_subtitle(
                &crate::i18n::tr("Could not change the default browser: {error}")
                    .replace("{error}", &error.to_string())
            ),
        }
    ));
}

fn general_page(context: &Rc<Context>, page: &adw::PreferencesPage) {
    let system = group(page, "System", None);
    default_browser_row(&system);
    let startup = group(page, "Startup", None);
    switch(
        context,
        &startup,
        "Restore previous tabs",
        "Pinned folders and quick-access pins are always kept",
        |prefs| prefs.restore_session,
        |prefs, value| prefs.restore_session = value,
    );
    start_page_rows(context, &startup);
    let keyboard = group(page, "Keyboard", None);
    let shortcuts = adw::ButtonRow::builder()
        .title(crate::i18n::tr("Customize Keyboard Shortcuts"))
        .end_icon_name("go-next-symbolic")
        .build();
    let weak = Rc::downgrade(context);
    shortcuts.connect_activated(move |_| {
        if let Some(context) = weak.upgrade()
            && let Some(dialog) = context.dialog.upgrade()
        {
            context.hooks.show_shortcuts(&dialog);
        }
    });
    keyboard.add(&shortcuts);
    let memory = group(page, "Memory", None);
    choice(
        context,
        &memory,
        "Unload inactive tabs",
        "Frees the memory of tabs you have not looked at. Tabs with typed text, sound or a call stay loaded",
        UnloadDelay::ALL
            .map(|delay| (delay, delay.label().to_owned()))
            .to_vec(),
        |prefs| prefs.unload_tabs,
        |prefs, value| prefs.unload_tabs = value,
    );
    let search = group(page, "Search", None);
    choice(
        context,
        &search,
        "Address bar search",
        "Search provider for text entered in the address bar",
        SearchEngine::ALL
            .map(|engine| (engine, engine.label().to_owned()))
            .to_vec(),
        |prefs| prefs.search,
        |prefs, value| prefs.search = value,
    );
    let downloads = group(page, "Downloads", None);
    switch(
        context,
        &downloads,
        "Ask where to save each file",
        "Otherwise files go to your downloads folder",
        |prefs| prefs.ask_download_location,
        |prefs, value| prefs.ask_download_location = value,
    );
    let writing = group(page, "Writing", None);
    switch(
        context,
        &writing,
        "Check spelling",
        "Underline misspelled words in text fields, in your system languages",
        |prefs| prefs.spell_check,
        |prefs, value| prefs.spell_check = value,
    );
}

/// What a new tab opens: the browser's page, or a web address.
fn start_page_rows(context: &Rc<Context>, group: &adw::PreferencesGroup) {
    let current = context.hooks.start_address();
    let choice = adw::ComboRow::builder()
        .title(crate::i18n::tr("New tabs open"))
        .subtitle(crate::i18n::tr(
            "The start page with your sites, or a page of the web",
        ))
        .model(&gtk4::StringList::new(
            &["Start page", "A web address"].map(crate::i18n::tr),
        ))
        .selected(u32::from(current.is_some()))
        .sensitive(context.editable)
        .build();
    let address = adw::EntryRow::builder()
        .title(crate::i18n::tr("Address, such as google.com"))
        .input_purpose(gtk4::InputPurpose::Url)
        .show_apply_button(true)
        .text(current.as_deref().unwrap_or_default())
        .visible(current.is_some())
        .build();
    group.add(&choice);
    group.add(&address);
    let weak = Rc::downgrade(context);
    let field = address.clone();
    choice.connect_selected_notify(move |choice| {
        let Some(context) = weak.upgrade() else {
            return;
        };
        let web = choice.selected() == 1;
        field.set_visible(web);
        if web {
            // The address is saved once it is applied.
            field.grab_focus();
        } else if let Err(error) = context.hooks.set_start_address(None) {
            context.report(crate::i18n::tr("The start page could not be saved"), &error);
        }
    });
    let weak = Rc::downgrade(context);
    address.connect_apply(move |row| {
        let Some(context) = weak.upgrade() else {
            return;
        };
        match start_address(&row.text()) {
            Some(address) => match context.hooks.set_start_address(Some(address.clone())) {
                Ok(()) => {
                    row.set_text(&address);
                    row.remove_css_class("error");
                    context.notify(crate::i18n::tr("New tabs open this address."));
                }
                Err(error) => {
                    context.report(crate::i18n::tr("The start page could not be saved"), &error)
                }
            },
            None => row.add_css_class("error"),
        }
    });
}

/// A typed start page as a web address: `google.com` becomes
/// `https://google.com/`.
fn start_address(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() || input.chars().any(char::is_whitespace) {
        return None;
    }
    let candidate = if input.contains("://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    let parsed = url::Url::parse(&candidate).ok()?;
    let host = parsed.host_str()?;
    if !(host.contains('.') || host == "localhost") {
        return None;
    }
    let address = parsed.to_string();
    bitter_core::new_tab::web_address(&address).then_some(address)
}

fn appearance_page(context: &Rc<Context>, page: &adw::PreferencesPage) {
    let style = group(page, "Style", None);
    let language = adw::ComboRow::builder()
        .title(crate::i18n::tr("Language"))
        .subtitle(crate::i18n::tr("Restart Bitter Browser to apply"))
        .model(&gtk4::StringList::new(&[
            "English (US)",
            "Português (Brasil)",
        ]))
        .sensitive(context.editable)
        .selected(crate::i18n::configured() as u32)
        .build();
    let weak = Rc::downgrade(context);
    language.connect_selected_notify(move |row| {
        if crate::i18n::save(row.selected() as usize).is_err()
            && let Some(context) = weak.upgrade()
        {
            context.notify(crate::i18n::tr("Could not save language"));
        }
    });
    style.add(&language);
    choice(
        context,
        &style,
        "Color scheme",
        "Changes the browser controls and dialogs",
        Theme::ALL
            .map(|theme| (theme, theme.label().to_owned()))
            .to_vec(),
        |prefs| prefs.theme,
        |prefs, value| prefs.theme = value,
    );
    choice(
        context,
        &style,
        "Default zoom",
        "For sites without their own zoom level",
        ZOOM_PERCENTS
            .map(|percent| (percent, format!("{percent}%")))
            .to_vec(),
        |prefs| prefs.default_zoom,
        |prefs, value| prefs.default_zoom = value,
    );
    let layout = group(
        page,
        "Layout",
        Some("Zen Mode (Ctrl+Alt+Z) hides the sidebar and the toolbar together"),
    );
    choice(
        context,
        &layout,
        "Density",
        "Height of tabs, folders and the toolbar",
        Density::ALL
            .map(|density| (density, density.label().to_owned()))
            .to_vec(),
        |prefs| prefs.density,
        |prefs, value| prefs.density = value,
    );
    switch(
        context,
        &layout,
        "Hide sidebar automatically",
        "Point at the left edge of the window to show it",
        |prefs| prefs.auto_hide_sidebar,
        |prefs, value| prefs.auto_hide_sidebar = value,
    );
    switch(
        context,
        &layout,
        "Hide toolbar automatically",
        "Point at the top edge of the page or press Ctrl+L to show it",
        |prefs| prefs.auto_hide_toolbar,
        |prefs, value| prefs.auto_hide_toolbar = value,
    );
    let buttons = group(
        page,
        "Toolbar Buttons",
        Some("Their keyboard shortcuts keep working when they are hidden"),
    );
    switch(
        context,
        &buttons,
        "Back and Forward",
        crate::i18n::tr("Alt+Left and Alt+Right"),
        |prefs| prefs.toolbar.navigation,
        |prefs, value| prefs.toolbar.navigation = value,
    );
    switch(
        context,
        &buttons,
        "Reload",
        "Ctrl+R, or Escape to stop loading",
        |prefs| prefs.toolbar.reload,
        |prefs, value| prefs.toolbar.reload = value,
    );
    switch(
        context,
        &buttons,
        "Sidebar",
        "F9",
        |prefs| prefs.toolbar.sidebar,
        |prefs, value| prefs.toolbar.sidebar = value,
    );
}

fn privacy_page(context: &Rc<Context>, page: &adw::PreferencesPage) {
    let blocking = group(
        page,
        "Content Blocking",
        Some("Uses the EasyList and EasyPrivacy filter lists, refreshed every few days."),
    );
    let block = switch(
        context,
        &blocking,
        "Block ads and trackers",
        "",
        |prefs| prefs.block_ads,
        |prefs, value| prefs.block_ads = value,
    );
    block.set_subtitle(&context.hooks.blocking_status());
    let weak_row = block.downgrade();
    let hooks = context.hooks.clone();
    glib::timeout_add_local(Duration::from_secs(1), move || {
        let Some(row) = weak_row.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let status = hooks.blocking_status();
        if row.subtitle().as_deref() != Some(status.as_str()) {
            row.set_subtitle(&status);
        }
        glib::ControlFlow::Continue
    });
    let update = gtk4::Button::builder()
        .label(crate::i18n::tr("Update Now"))
        .valign(gtk4::Align::Center)
        .build();
    let update_row = adw::ActionRow::builder()
        .title(crate::i18n::tr("Filter lists"))
        .subtitle(crate::i18n::tr("Download the latest versions"))
        .build();
    update_row.add_suffix(&update);
    update_row.set_activatable_widget(Some(&update));
    let hooks = context.hooks.clone();
    update.connect_clicked(move |_| hooks.update_filter_lists());
    blocking.add(&update_row);
    let exceptions = adw::ExpanderRow::builder()
        .title(crate::i18n::tr("Sites with blocking off"))
        .subtitle(crate::i18n::tr(
            "Turn blocking off for a site from its address bar icon",
        ))
        .build();
    crate::a11y::name(&exceptions, &exceptions.title());
    blocking.add(&exceptions);
    fill_exceptions(context, &exceptions);

    let tracking = group(page, "Tracking", None);
    switch(
        context,
        &tracking,
        "Prevent cross-site tracking",
        "Limits cookies and storage of sites that follow you across the web",
        |prefs| prefs.prevent_tracking,
        |prefs, value| prefs.prevent_tracking = value,
    );
    switch(
        context,
        &tracking,
        "Block third-party cookies",
        "Some sign-in and payment pages embedded in other sites may stop working",
        |prefs| prefs.block_third_party_cookies,
        |prefs, value| prefs.block_third_party_cookies = value,
    );

    let security = group(page, "Security", None);
    switch(
        context,
        &security,
        "HTTPS-only mode",
        "Load sites over a secure connection and ask before opening insecure ones",
        |prefs| prefs.https_only,
        |prefs, value| prefs.https_only = value,
    );

    let data = group(page, "Browsing Data", None);
    let clear = adw::ButtonRow::builder()
        .title(crate::i18n::tr("Clear Browsing Data…"))
        .start_icon_name("user-trash-symbolic")
        .build();
    let weak = Rc::downgrade(context);
    clear.connect_activated(move |_| {
        if let Some(context) = weak.upgrade()
            && let Some(dialog) = context.dialog.upgrade()
        {
            let weak_dialog = dialog.downgrade();
            present_clear_data(&dialog, context.hooks.clone(), move |message| {
                if let Some(dialog) = weak_dialog.upgrade() {
                    dialog.add_toast(adw::Toast::new(&message));
                }
            });
        }
    });
    data.add(&clear);
}

fn fill_exceptions(context: &Rc<Context>, expander: &adw::ExpanderRow) {
    let sites = context.hooks.unblocked_sites();
    expander.set_subtitle(&match sites.len() {
        0 => crate::i18n::tr("None. Turn blocking off for a site from its address bar icon")
            .to_owned(),
        1 => crate::i18n::tr("1 site").to_owned(),
        count => crate::i18n::tr("{count} sites").replace("{count}", &count.to_string()),
    });
    expander.set_enable_expansion(!sites.is_empty());
    for host in sites {
        let row = adw::ActionRow::builder().title(&host).build();
        let remove = gtk4::Button::builder()
            .icon_name("edit-delete-symbolic")
            .tooltip_text(crate::i18n::tr("Block ads on this site again"))
            .valign(gtk4::Align::Center)
            .css_classes(["flat"])
            .build();
        row.add_suffix(&remove);
        expander.add_row(&row);
        let weak = Rc::downgrade(context);
        let weak_expander = expander.downgrade();
        let weak_row = row.downgrade();
        remove.connect_clicked(move |_| {
            if let (Some(context), Some(expander), Some(row)) =
                (weak.upgrade(), weak_expander.upgrade(), weak_row.upgrade())
            {
                context.hooks.set_unblocked(&host, false);
                expander.remove(&row);
                let remaining = context.hooks.unblocked_sites().len();
                expander.set_subtitle(&match remaining {
                    0 => crate::i18n::tr("None").to_owned(),
                    1 => crate::i18n::tr("1 site").to_owned(),
                    count => {
                        crate::i18n::tr("{count} sites").replace("{count}", &count.to_string())
                    }
                });
            }
        });
    }
}

fn permissions_page(context: &Rc<Context>, page: &adw::PreferencesPage) {
    let list = group(
        page,
        "Site Permissions",
        Some(
            "Answers you gave when sites asked for access. Sites ask again after you forget an answer.",
        ),
    );
    let reset = gtk4::Button::builder()
        .label(crate::i18n::tr("Forget All"))
        .valign(gtk4::Align::Center)
        .css_classes(["destructive-action"])
        .build();
    list.set_header_suffix(Some(&reset));
    let rows: Rc<RefCell<Vec<gtk4::Widget>>> = Rc::default();
    let refill: Rc<Refill> = Rc::default();
    let fill = {
        let weak = Rc::downgrade(context);
        let list = list.downgrade();
        let rows = rows.clone();
        let refill = Rc::downgrade(&refill);
        let reset = reset.downgrade();
        move || {
            let (Some(context), Some(list), Some(reset)) =
                (weak.upgrade(), list.upgrade(), reset.upgrade())
            else {
                return;
            };
            for row in rows.borrow_mut().drain(..) {
                list.remove(&row);
            }
            let entries = context.hooks.site_permissions();
            reset.set_sensitive(!entries.is_empty());
            if entries.is_empty() {
                let empty = adw::ActionRow::builder()
                    .title(crate::i18n::tr("No site has asked for access yet"))
                    .css_classes(["secondary-text"])
                    .build();
                list.add(&empty);
                rows.borrow_mut().push(empty.upcast());
                return;
            }
            let mut origins: Vec<String> = Vec::new();
            for entry in &entries {
                if !origins.contains(&entry.origin) {
                    origins.push(entry.origin.clone());
                }
            }
            origins.sort();
            for origin in origins {
                let site = adw::ExpanderRow::builder()
                    .title(display_origin(&origin))
                    .subtitle(&origin)
                    .build();
                crate::a11y::name(&site, &site.title());
                for entry in entries.iter().filter(|entry| entry.origin == origin) {
                    site.add_row(&permission_row(&context, entry, refill.clone()));
                }
                list.add(&site);
                rows.borrow_mut().push(site.upcast());
            }
        }
    };
    fill();
    refill.replace(Some(Box::new(fill)));
    let weak = Rc::downgrade(context);
    // The button owns the list builder, so it lives as long as the page.
    reset.connect_clicked(move |_| {
        if let Some(context) = weak.upgrade() {
            context.hooks.reset_permissions();
            if let Some(fill) = refill.borrow().as_ref() {
                fill();
            }
        }
    });
}

fn permission_row(
    context: &Rc<Context>,
    entry: &SitePermission,
    refill: std::rc::Weak<Refill>,
) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .title(crate::i18n::tr(entry.permission.label()))
        .model(&gtk4::StringList::new(
            &["Allow", "Block"].map(crate::i18n::tr),
        ))
        .selected(if entry.allowed { 0 } else { 1 })
        .build();
    if let Some(days) = entry.days_left(glib::real_time() / 1_000_000) {
        row.set_subtitle(&expiry_note(days));
    }
    let forget = gtk4::Button::builder()
        .icon_name("edit-delete-symbolic")
        .tooltip_text(crate::i18n::tr("Forget, so the site asks again"))
        .valign(gtk4::Align::Center)
        .css_classes(["flat"])
        .build();
    row.add_suffix(&forget);
    let origin = entry.origin.clone();
    let permission = entry.permission;
    let hooks = context.hooks.clone();
    row.connect_selected_notify(move |row| {
        hooks.set_permission(&origin, permission, Some(row.selected() == 0));
    });
    let origin = entry.origin.clone();
    let hooks = context.hooks.clone();
    forget.connect_clicked(move |_| {
        hooks.set_permission(&origin, permission, None);
        // Rebuild after the click handler returns; it removes this row.
        let refill = refill.clone();
        glib::idle_add_local_once(move || {
            if let Some(refill) = refill.upgrade()
                && let Some(fill) = refill.borrow().as_ref()
            {
                fill();
            }
        });
    });
    row
}

/// When an unused grant is forgotten, in words.
fn expiry_note(days: i64) -> String {
    match days {
        ..=1 => crate::i18n::tr("Forgotten tomorrow unless the site uses it").to_owned(),
        days => crate::i18n::tr("Forgotten in {days} days unless the site uses it")
            .replace("{days}", &days.to_string()),
    }
}

fn display_origin(origin: &str) -> String {
    url::Url::parse(origin)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| origin.to_owned())
}

fn advanced_page(context: &Rc<Context>, page: &adw::PreferencesPage) {
    let developer = group(page, "Developers", None);
    switch(
        context,
        &developer,
        "Developer tools",
        "Bitter DevTools with F12, Ctrl+Shift+I or Inspect Element",
        |prefs| prefs.developer_tools,
        |prefs, value| prefs.developer_tools = value,
    );
    network_group(context, page);
    backup_group(context, page);
    page.add(
        &adw::PreferencesGroup::builder()
            .title(crate::i18n::tr("About"))
            .description(format!(
                "Bitter Browser {} · WebKitGTK {}.{}.{}",
                env!("CARGO_PKG_VERSION"),
                webkit6::functions::major_version(),
                webkit6::functions::minor_version(),
                webkit6::functions::micro_version(),
            ))
            .build(),
    );
}

/// The proxy mode, and the address and exceptions of a manual proxy.
fn network_group(context: &Rc<Context>, page: &adw::PreferencesPage) {
    let network = group(
        page,
        "Network",
        Some("How Bitter Browser reaches the internet. Private tabs use the same proxy."),
    );
    let stored = context
        .state
        .borrow()
        .as_ref()
        .map(|store| store.manual_proxy().clone())
        .unwrap_or_default();
    let labels = ProxyMode::ALL.map(ProxyMode::label).map(crate::i18n::tr);
    let mode = adw::ComboRow::builder()
        .title(crate::i18n::tr("Proxy"))
        .subtitle(crate::i18n::tr(
            "System settings follow your desktop and environment",
        ))
        .model(&gtk4::StringList::new(&labels))
        .selected(proxy_index(current(&context.state).proxy))
        .sensitive(context.editable)
        .build();
    let address = adw::EntryRow::builder()
        .title(crate::i18n::tr(
            "Proxy address, such as http://proxy.example:8080",
        ))
        .text(&stored.url)
        .show_apply_button(true)
        .input_purpose(gtk4::InputPurpose::Url)
        .sensitive(context.editable)
        .build();
    let exceptions = adw::EntryRow::builder()
        .title(crate::i18n::tr("No proxy for (hosts separated by commas)"))
        .text(stored.ignore_text())
        .show_apply_button(true)
        .sensitive(context.editable)
        .build();
    network.add(&mode);
    network.add(&address);
    network.add(&exceptions);
    let manual = current(&context.state).proxy == ProxyMode::Manual;
    address.set_visible(manual);
    exceptions.set_visible(manual);
    if !context.editable {
        return;
    }
    let apply = {
        let weak = Rc::downgrade(context);
        let (mode, address, exceptions) = (
            mode.downgrade(),
            address.downgrade(),
            exceptions.downgrade(),
        );
        Rc::new(move || {
            if let (Some(context), Some(mode), Some(address), Some(exceptions)) = (
                weak.upgrade(),
                mode.upgrade(),
                address.upgrade(),
                exceptions.upgrade(),
            ) {
                apply_proxy_rows(&context, &mode, &address, &exceptions);
            }
        })
    };
    let run = apply.clone();
    mode.connect_selected_notify(move |_| run());
    for row in [&address, &exceptions] {
        let run = apply.clone();
        row.connect_apply(move |_| run());
        let run = apply.clone();
        row.connect_entry_activated(move |_| run());
    }
}

fn proxy_index(mode: ProxyMode) -> u32 {
    ProxyMode::ALL
        .iter()
        .position(|candidate| *candidate == mode)
        .unwrap_or_default() as u32
}

/// Saves what the proxy rows show. A manual proxy is saved only once its
/// address is valid; until then the previous mode stays in effect.
fn apply_proxy_rows(
    context: &Rc<Context>,
    mode: &adw::ComboRow,
    address: &adw::EntryRow,
    exceptions: &adw::EntryRow,
) {
    let chosen = ProxyMode::ALL
        .get(mode.selected() as usize)
        .copied()
        .unwrap_or_default();
    let manual = chosen == ProxyMode::Manual;
    address.set_visible(manual);
    exceptions.set_visible(manual);
    for row in [address, exceptions] {
        row.remove_css_class("error");
    }
    let previous = current(&context.state);
    let mut next = previous;
    next.proxy = chosen;
    if !manual {
        if previous.proxy != chosen && !save(context, next) {
            mode.set_selected(proxy_index(previous.proxy));
        }
        return;
    }
    // Choosing "Manual" before typing an address is not a mistake yet.
    if address.text().trim().is_empty() && previous.proxy != ProxyMode::Manual {
        context.feedback.show(crate::i18n::tr(
            "Enter the proxy address, then press Enter to use it.",
        ));
        address.grab_focus();
        return;
    }
    match ManualProxy::parse(&address.text(), &exceptions.text()) {
        Ok(proxy) => {
            let unchanged = previous.proxy == chosen
                && context
                    .state
                    .borrow()
                    .as_ref()
                    .is_ok_and(|store| *store.manual_proxy() == proxy);
            if !unchanged {
                save_with_proxy(context, next, Some(proxy));
            }
        }
        Err(message) => {
            let row = if message.contains("hosts") {
                exceptions
            } else {
                address
            };
            row.add_css_class("error");
            context.feedback.show(crate::i18n::tr(message));
        }
    }
}

/// Export and import of bookmarks and history.
fn backup_group(context: &Rc<Context>, page: &adw::PreferencesPage) {
    let backup = group(
        page,
        "Backup",
        Some("Take your bookmarks and history to another browser or computer, or bring them in."),
    );
    let row = |title: &str, subtitle: &str, label: &str| {
        let button = gtk4::Button::builder()
            .label(crate::i18n::tr(label))
            .valign(gtk4::Align::Center)
            .build();
        let row = adw::ActionRow::builder()
            .title(crate::i18n::tr(title))
            .subtitle(crate::i18n::tr(subtitle))
            .activatable_widget(&button)
            .build();
        row.add_suffix(&button);
        backup.add(&row);
        button
    };
    for (kind, title, subtitle) in [
        (
            ExportKind::Bookmarks,
            "Export bookmarks",
            "An HTML file that Firefox, Chrome and other browsers can import",
        ),
        (
            ExportKind::Backup,
            "Export bookmarks and history",
            "A Bitter Browser backup file, with visit times and counts",
        ),
    ] {
        let button = row(title, subtitle, "Export…");
        let weak = Rc::downgrade(context);
        button.connect_clicked(move |_| {
            if let Some(context) = weak.upgrade() {
                choose_export(&context, kind);
            }
        });
    }
    let button = row(
        "Import",
        "A bookmark file from any browser, or a Bitter Browser backup",
        "Import…",
    );
    let weak = Rc::downgrade(context);
    button.connect_clicked(move |_| {
        if let Some(context) = weak.upgrade() {
            choose_import(&context);
        }
    });
}

fn parent_window(context: &Context) -> Option<gtk4::Window> {
    context
        .dialog
        .upgrade()
        .and_then(|dialog| dialog.root())
        .and_then(|root| root.downcast::<gtk4::Window>().ok())
}

fn choose_export(context: &Rc<Context>, kind: ExportKind) {
    let chooser = gtk4::FileDialog::builder()
        .title(crate::i18n::tr("Export"))
        .accept_label(crate::i18n::tr("Export"))
        .modal(true)
        .initial_name(kind.file_name())
        .build();
    let weak = Rc::downgrade(context);
    chooser.save(
        parent_window(context).as_ref(),
        gtk4::gio::Cancellable::NONE,
        move |result| {
            if let (Some(context), Some(path)) =
                (weak.upgrade(), result.ok().and_then(|file| file.path()))
            {
                export_to(&context, kind, &path);
            }
        },
    );
}

fn export_to(context: &Context, kind: ExportKind, path: &Path) {
    match context.hooks.export(kind, path) {
        Ok(message) => context.notify(&message),
        Err(error) => context.report(crate::i18n::tr("Could not export"), &error),
    }
}

fn choose_import(context: &Rc<Context>) {
    let filter = gtk4::FileFilter::new();
    filter.set_name(Some(crate::i18n::tr("Bookmark files and backups")));
    for pattern in ["*.html", "*.htm", "*.json"] {
        filter.add_pattern(pattern);
    }
    let filters = gtk4::gio::ListStore::new::<gtk4::FileFilter>();
    filters.append(&filter);
    let chooser = gtk4::FileDialog::builder()
        .title(crate::i18n::tr("Import"))
        .accept_label(crate::i18n::tr("Open"))
        .modal(true)
        .filters(&filters)
        .build();
    let weak = Rc::downgrade(context);
    chooser.open(
        parent_window(context).as_ref(),
        gtk4::gio::Cancellable::NONE,
        move |result| {
            if let (Some(context), Some(path)) =
                (weak.upgrade(), result.ok().and_then(|file| file.path()))
            {
                import_from(&context, &path);
            }
        },
    );
}

/// Reads the file and asks before importing it.
fn import_from(context: &Rc<Context>, path: &Path) {
    if let Some(question) = import_dialog(context, path)
        && let Some(dialog) = context.dialog.upgrade()
    {
        question.present(Some(&dialog));
    }
}

/// The confirmation for importing `path`, or `None` after reporting why
/// the file cannot be imported.
fn import_dialog(context: &Rc<Context>, path: &Path) -> Option<adw::AlertDialog> {
    let preview = match context.hooks.preview_backup(path) {
        Ok(preview) => preview,
        Err(error) => {
            context.report(crate::i18n::tr("Could not read the file"), &error);
            return None;
        }
    };
    let Some(question) = import_question(preview) else {
        context.report(
            crate::i18n::tr("Nothing to import"),
            crate::i18n::tr("The file has no bookmarks or history entries with web addresses."),
        );
        return None;
    };
    let alert = import_alert(&question);
    let weak = Rc::downgrade(context);
    let path = path.to_owned();
    alert.connect_response(Some("import"), move |_, _| {
        if let Some(context) = weak.upgrade() {
            match context.hooks.import_backup(&path) {
                Ok(message) => context.notify(&message),
                Err(error) => context.report(crate::i18n::tr("Could not import"), &error),
            }
        }
    });
    Some(alert)
}

pub(crate) fn import_alert(question: &str) -> adw::AlertDialog {
    let alert = adw::AlertDialog::builder()
        .heading(crate::i18n::tr("Import this file?"))
        .body(question)
        .build();
    alert.add_response("cancel", crate::i18n::tr("Cancel"));
    alert.add_response("import", crate::i18n::tr("Import"));
    alert.set_close_response("cancel");
    alert.set_default_response(Some("import"));
    alert.set_response_appearance("import", adw::ResponseAppearance::Suggested);
    alert
}

fn save(context: &Context, next: Preferences) -> bool {
    save_with_proxy(context, next, None)
}

/// Saves preferences, with a new manual proxy when one is given.
fn save_with_proxy(context: &Context, next: Preferences, proxy: Option<ManualProxy>) -> bool {
    let outcome = {
        let mut state = context.state.borrow_mut();
        let Ok(store) = state.as_mut() else {
            return false;
        };
        match proxy {
            Some(proxy) => store.save_with_proxy(next, proxy),
            None => store.save(next),
        }
    };
    match outcome {
        Ok(SaveOutcome::Durable) => {
            apply_theme(next.theme);
            context.feedback.hide();
            context.hooks.applied(next);
            true
        }
        Ok(SaveOutcome::DirectorySyncFailed(error)) => {
            apply_theme(next.theme);
            context.feedback.show(crate::i18n::tr(
                "Change applied. The filesystem could not confirm it will survive a crash.",
            ));
            tracing::warn!("Could not sync configuration directory: {error}");
            context.hooks.applied(next);
            true
        }
        Err(error) => {
            context.feedback.show(crate::i18n::tr(
                "Could not save preferences. Your previous settings are still active.",
            ));
            if let Some(dialog) = context.dialog.upgrade() {
                show_error(&dialog, &error.to_string());
            }
            false
        }
    }
}

fn show_error(dialog: &adw::PreferencesDialog, error: &str) {
    message(crate::i18n::tr("Preferences could not be saved"), error).present(Some(dialog));
}

/// A failure the person has to read, with a button that closes it.
pub(crate) fn message(heading: &str, detail: &str) -> adw::AlertDialog {
    let alert = adw::AlertDialog::builder()
        .heading(heading)
        .body(detail)
        .build();
    alert.add_response("close", crate::i18n::tr("Close"));
    alert.set_close_response("close");
    alert.set_default_response(Some("close"));
    alert
}

/// Time ranges offered when clearing data, in seconds back from now.
const CLEAR_RANGES: [(&str, Option<i64>); 5] = [
    ("Last hour", Some(60 * 60)),
    ("Last 24 hours", Some(24 * 60 * 60)),
    ("Last 7 days", Some(7 * 24 * 60 * 60)),
    ("Last 4 weeks", Some(28 * 24 * 60 * 60)),
    ("All time", None),
];

/// Asks what to clear, clears it and reports the outcome to `done`.
pub fn present_clear_data(
    parent: &impl IsA<gtk4::Widget>,
    hooks: Rc<dyn Hooks>,
    done: impl Fn(String) + 'static,
) {
    let alert = adw::AlertDialog::builder()
        .heading(crate::i18n::tr("Clear Browsing Data"))
        .body(crate::i18n::tr(
            "Removes the selected data from this device.",
        ))
        .build();
    let content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(6)
        .build();
    let range =
        gtk4::DropDown::from_strings(&CLEAR_RANGES.map(|(label, _)| crate::i18n::tr(label)));
    range.set_selected(1);
    range.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
        "Time range",
    ))]);
    content.append(&range);
    let check = |label: &str, active: bool| {
        let check = gtk4::CheckButton::builder()
            .label(label)
            .active(active)
            .build();
        content.append(&check);
        check
    };
    let history = check(crate::i18n::tr("Browsing history"), true);
    let site_data = check(
        crate::i18n::tr("Cookies and site data (signs you out of these sites)"),
        true,
    );
    let cache = check(crate::i18n::tr("Cached images and files"), true);
    let downloads = check(
        crate::i18n::tr("Download list (all finished downloads)"),
        false,
    );
    alert.set_extra_child(Some(&content));
    alert.add_response("cancel", crate::i18n::tr("Cancel"));
    alert.add_response("clear", crate::i18n::tr("Clear Data"));
    alert.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
    alert.set_default_response(Some("cancel"));
    alert.set_close_response("cancel");
    let done: Rc<dyn Fn(String)> = Rc::new(done);
    alert.connect_response(Some("clear"), move |_, _| {
        let since = CLEAR_RANGES[range.selected() as usize]
            .1
            .map(|seconds| glib::real_time() / 1_000_000 - seconds);
        let request = ClearRequest {
            since,
            history: history.is_active(),
            site_data: site_data.is_active(),
            cache: cache.is_active(),
            downloads: downloads.is_active(),
        };
        if !(request.history || request.site_data || request.cache || request.downloads) {
            return;
        }
        let done = done.clone();
        hooks.clear_data(
            request,
            Box::new(move |result| {
                done(match result {
                    Ok(()) => crate::i18n::tr("Browsing data cleared").to_owned(),
                    Err(error) => crate::i18n::tr("Some data could not be cleared: {error}")
                        .replace("{error}", &error.to_string()),
                })
            }),
        );
    });
    alert.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitter_core::config::ToolbarButtons;
    use std::cell::Cell;

    fn children_of<T: IsA<gtk4::Widget> + glib::object::IsClass>(widget: &gtk4::Widget) -> Vec<T> {
        let mut matches = Vec::new();
        if let Ok(widget) = widget.clone().downcast::<T>() {
            matches.push(widget);
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            matches.extend(children_of(&widget));
        }
        matches
    }

    #[derive(Default)]
    struct FakeHooks {
        start: RefCell<Option<String>>,
        applied: Cell<Option<Preferences>>,
        permissions: RefCell<Vec<SitePermission>>,
        files: RefCell<Vec<String>>,
    }

    impl Hooks for FakeHooks {
        fn applied(&self, preferences: Preferences) {
            self.applied.set(Some(preferences));
        }
        fn site_permissions(&self) -> Vec<SitePermission> {
            self.permissions.borrow().clone()
        }
        fn set_permission(&self, origin: &str, permission: Permission, allowed: Option<bool>) {
            let mut permissions = self.permissions.borrow_mut();
            permissions.retain(|entry| !(entry.origin == origin && entry.permission == permission));
            if let Some(allowed) = allowed {
                permissions.push(SitePermission {
                    origin: origin.to_owned(),
                    permission,
                    allowed,
                    decided: 0,
                });
            }
        }
        fn reset_permissions(&self) {
            self.permissions.borrow_mut().clear();
        }
        fn unblocked_sites(&self) -> Vec<String> {
            Vec::new()
        }
        fn set_unblocked(&self, _: &str, _: bool) {}
        fn blocking_status(&self) -> String {
            "Ready".into()
        }
        fn update_filter_lists(&self) {}
        fn export(&self, kind: ExportKind, path: &Path) -> Result<String, String> {
            if path.file_name().is_some_and(|name| name == "denied") {
                return Err("Permission denied".into());
            }
            self.files
                .borrow_mut()
                .push(format!("export {kind:?} {}", path.display()));
            Ok(format!("Exported to {}", path.display()))
        }
        fn preview_backup(&self, path: &Path) -> Result<BackupPreview, String> {
            match path.file_name().and_then(|name| name.to_str()) {
                Some("empty.html") => Ok(BackupPreview::default()),
                Some("broken.json") => Err("the file is not text in UTF-8".into()),
                _ => Ok(BackupPreview {
                    bookmarks: 3,
                    history: 1,
                    skipped: 2,
                }),
            }
        }
        fn start_address(&self) -> Option<String> {
            self.start.borrow().clone()
        }
        fn set_start_address(&self, address: Option<String>) -> Result<(), String> {
            self.start.replace(address);
            Ok(())
        }
        fn show_shortcuts(&self, _: &adw::PreferencesDialog) {
            self.files.borrow_mut().push("shortcuts".into());
        }
        fn import_backup(&self, path: &Path) -> Result<String, String> {
            if path.file_name().is_some_and(|name| name == "locked.json") {
                return Err("database is locked".into());
            }
            self.files
                .borrow_mut()
                .push(format!("import {}", path.display()));
            Ok("Imported 3 bookmarks and 1 history entry".into())
        }
        fn clear_data(&self, _: ClearRequest, done: Box<dyn FnOnce(Result<(), String>)>) {
            done(Ok(()));
        }
    }

    #[gtk4::test]
    fn the_empty_permission_list_is_readable() {
        let _guard = crate::test_support::gtk_lock();
        // Colors do not depend on the display; popovers do not map on a
        // headless Weston without a seat, so the measure runs on X11.
        if crate::test_support::skipped_on_wayland("contrast is measured on X11") {
            return;
        }
        adw::init().unwrap();
        let profile = tempfile::tempdir().unwrap();
        let state = Rc::new(RefCell::new(ConfigStore::open(
            profile.path().join("config.toml"),
        )));
        let window = adw::Window::builder()
            .default_width(900)
            .default_height(700)
            .build();
        window.present();
        let dialog = build_dialog(&state, Rc::new(FakeHooks::default()));
        dialog.present(Some(&window));
        dialog.set_visible_page_name(PERMISSIONS);
        let page = dialog.visible_page().unwrap();
        crate::contrast::assert_secondary_text_readable("preferences, site permissions", &page);
        dialog.force_close();
        window.destroy();
    }

    fn switch_titled(dialog: &adw::PreferencesDialog, title: &str) -> adw::SwitchRow {
        children_of::<adw::SwitchRow>(dialog.upcast_ref())
            .into_iter()
            .find(|row| row.title() == title)
            .unwrap()
    }

    fn combo_titled(dialog: &adw::PreferencesDialog, title: &str) -> adw::ComboRow {
        children_of::<adw::ComboRow>(dialog.upcast_ref())
            .into_iter()
            .find(|row| row.title() == title)
            .unwrap()
    }

    #[gtk4::test]
    fn settings_widgets_save_restore_and_report_errors() {
        let _guard = crate::test_support::gtk_lock();
        adw::init().unwrap();
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("config.toml");
        let state = Rc::new(RefCell::new(ConfigStore::open(path.clone())));
        let hooks = Rc::new(FakeHooks::default());
        hooks.set_permission("https://meet.example.test", Permission::Camera, Some(true));
        let window = adw::Window::new();
        window.present();
        let dialog = build_dialog(&state, hooks.clone());
        dialog.present(Some(&window));

        combo_titled(&dialog, "Address bar search").set_selected(1);
        combo_titled(&dialog, "Color scheme").set_selected(2);
        combo_titled(&dialog, "Default zoom").set_selected(7);
        assert_eq!(
            adw::StyleManager::default().color_scheme(),
            adw::ColorScheme::ForceDark
        );
        switch_titled(&dialog, "Restore previous tabs").set_active(false);
        switch_titled(&dialog, "Ask where to save each file").set_active(true);
        switch_titled(&dialog, "HTTPS-only mode").set_active(true);
        switch_titled(&dialog, "Block ads and trackers").set_active(false);
        switch_titled(&dialog, "Developer tools").set_active(false);
        combo_titled(&dialog, "Density").set_selected(2);
        combo_titled(&dialog, "Unload inactive tabs").set_selected(3);
        switch_titled(&dialog, "Hide sidebar automatically").set_active(true);
        switch_titled(&dialog, "Hide toolbar automatically").set_active(true);
        switch_titled(&dialog, "Back and Forward").set_active(false);
        switch_titled(&dialog, "Sidebar").set_active(false);
        let expected = Preferences {
            search: SearchEngine::Brave,
            theme: Theme::Dark,
            default_zoom: 125,
            restore_session: false,
            ask_download_location: true,
            https_only: true,
            block_ads: false,
            developer_tools: false,
            density: Density::UltraCompact,
            auto_hide_sidebar: true,
            auto_hide_toolbar: true,
            toolbar: ToolbarButtons {
                navigation: false,
                reload: true,
                sidebar: false,
            },
            unload_tabs: UnloadDelay::Hour1,
            ..Preferences::default()
        };
        assert_eq!(ConfigStore::open(path.clone()).unwrap().current(), expected);
        assert_eq!(hooks.applied.get(), Some(expected));

        // The permission list shows the remembered answer and changes it.
        let camera = combo_titled(&dialog, "Camera");
        assert_eq!(camera.selected(), 0);
        camera.set_selected(1);
        assert!(
            !hooks.permissions.borrow()[0].allowed,
            "{:?}",
            hooks.permissions.borrow()
        );

        // Simulate an editor saving while the dialog is open.
        let edited = b"[appearance]\ntheme = 'light'";
        std::fs::write(&path, edited).unwrap();
        let theme = combo_titled(&dialog, "Color scheme");
        theme.set_selected(1);
        assert_eq!(theme.selected(), 2);
        assert_eq!(
            adw::StyleManager::default().color_scheme(),
            adw::ColorScheme::ForceDark
        );
        assert_eq!(std::fs::read(&path).unwrap(), edited);
        let banners = children_of::<adw::Banner>(dialog.upcast_ref());
        assert!(
            banners
                .iter()
                .any(|banner| banner.is_revealed() && banner.title().contains("Could not save"))
        );

        std::fs::write(&path, b"[broken configuration").unwrap();
        let invalid = Rc::new(RefCell::new(ConfigStore::open(path)));
        let recovery = adw::Window::new();
        recovery.present();
        let dialog = build_dialog(&invalid, hooks);
        dialog.present(Some(&recovery));
        assert_eq!(current(&invalid), Preferences::default());
        let rows = children_of::<adw::ComboRow>(dialog.upcast_ref());
        assert!(
            rows.iter()
                .filter(|row| row.title() != "Camera")
                .all(|row| !row.is_sensitive())
        );
        let groups = children_of::<adw::PreferencesGroup>(dialog.upcast_ref());
        assert!(
            groups
                .iter()
                .any(|group| group.title() == "Settings could not be loaded"
                    && group.description().as_deref() == Some("Defaults are active."))
        );
        apply_theme(Theme::System);
        recovery.close();
        window.close();
    }

    #[test]
    fn clear_ranges_cover_from_one_hour_to_all_time() {
        assert_eq!(CLEAR_RANGES[0], ("Last hour", Some(3600)));
        assert_eq!(CLEAR_RANGES[1], ("Last 24 hours", Some(24 * 3600)));
        assert_eq!(CLEAR_RANGES[2], ("Last 7 days", Some(7 * 24 * 3600)));
        assert_eq!(CLEAR_RANGES[3], ("Last 4 weeks", Some(28 * 24 * 3600)));
        assert_eq!(CLEAR_RANGES[4], ("All time", None));
        assert_eq!(CLEAR_RANGES.len(), 5);
    }

    #[test]
    fn displayed_origins_show_the_host_and_raw_fallback() {
        assert_eq!(display_origin("https://Example.test/a?b"), "example.test");
        assert_eq!(display_origin("http://localhost:8080"), "localhost");
        assert_eq!(display_origin("not an origin"), "not an origin");
    }

    #[test]
    fn current_returns_defaults_when_the_store_is_broken() {
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.toml");
        std::fs::write(&broken, "[broken configuration").unwrap();
        let state: PreferenceState = Rc::new(RefCell::new(ConfigStore::open(broken)));
        assert_eq!(current(&state), Preferences::default());
        let good = dir.path().join("good.toml");
        let state: PreferenceState = Rc::new(RefCell::new(ConfigStore::open(good)));
        assert_eq!(current(&state), Preferences::default());
    }

    #[test]
    fn index_of_falls_back_to_the_first_choice_when_missing() {
        let choices: [(u32, String); 3] = [
            (1, "DuckDuckGo".into()),
            (2, "Brave Search".into()),
            (3, "Google".into()),
        ];
        assert_eq!(index_of(&choices, 3), 2);
        assert_eq!(index_of(&choices, 9), 0);
    }

    fn entry_titled(dialog: &adw::PreferencesDialog, start: &str) -> adw::EntryRow {
        children_of::<adw::EntryRow>(dialog.upcast_ref())
            .into_iter()
            .find(|row| row.title().starts_with(start))
            .unwrap()
    }

    fn revealed_banner(dialog: &adw::PreferencesDialog) -> Option<String> {
        children_of::<adw::Banner>(dialog.upcast_ref())
            .into_iter()
            .find(|banner| banner.is_revealed())
            .map(|banner| banner.title().to_string())
    }

    #[gtk4::test]
    fn a_manual_proxy_is_saved_only_with_a_valid_address() {
        let _guard = crate::test_support::gtk_lock();
        adw::init().unwrap();
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("config.toml");
        let state = Rc::new(RefCell::new(ConfigStore::open(path.clone())));
        let hooks = Rc::new(FakeHooks::default());
        let window = adw::Window::new();
        window.present();
        let (dialog, _context) = build(&state, hooks.clone());
        dialog.present(Some(&window));
        let mode = combo_titled(&dialog, "Proxy");
        let address = entry_titled(&dialog, "Proxy address");
        let exceptions = entry_titled(&dialog, "No proxy for");
        assert_eq!(mode.selected(), 0);
        assert!(!address.is_visible() && !exceptions.is_visible());

        // "No proxy" needs nothing else.
        mode.set_selected(1);
        assert_eq!(current(&state).proxy, ProxyMode::Direct);
        assert_eq!(hooks.applied.get().unwrap().proxy, ProxyMode::Direct);

        // "Manual" shows the fields and waits for an address.
        mode.set_selected(2);
        assert!(address.is_visible() && exceptions.is_visible());
        assert_eq!(current(&state).proxy, ProxyMode::Direct);
        assert!(
            revealed_banner(&dialog)
                .unwrap()
                .starts_with("Enter the proxy address")
        );

        address.set_text("not a proxy");
        address.emit_by_name::<()>("apply", &[]);
        assert!(address.has_css_class("error"));
        assert_eq!(current(&state).proxy, ProxyMode::Direct);
        assert_eq!(
            revealed_banner(&dialog).as_deref(),
            Some("The proxy address is not valid.")
        );

        address.set_text("http://proxy.example.test:3128");
        exceptions.set_text("bad host!");
        exceptions.emit_by_name::<()>("apply", &[]);
        assert!(exceptions.has_css_class("error"));
        assert!(!address.has_css_class("error"));
        assert_eq!(current(&state).proxy, ProxyMode::Direct);

        exceptions.set_text("localhost, .lan");
        exceptions.emit_by_name::<()>("entry-activated", &[]);
        assert!(!exceptions.has_css_class("error"));
        assert_eq!(current(&state).proxy, ProxyMode::Manual);
        assert_eq!(hooks.applied.get().unwrap().proxy, ProxyMode::Manual);
        assert_eq!(revealed_banner(&dialog), None);
        let stored = ConfigStore::open(path.clone()).unwrap();
        assert_eq!(stored.current().proxy, ProxyMode::Manual);
        assert_eq!(stored.manual_proxy().url, "http://proxy.example.test:3128");
        assert_eq!(stored.manual_proxy().ignore, ["localhost", ".lan"]);

        // Back to the system settings: the fields hide, the address is kept.
        mode.set_selected(0);
        assert!(!address.is_visible());
        assert_eq!(current(&state).proxy, ProxyMode::System);
        dialog.force_close();
        let (dialog, _context) = build(&state, hooks);
        dialog.present(Some(&window));
        assert_eq!(
            entry_titled(&dialog, "Proxy address").text(),
            "http://proxy.example.test:3128"
        );
        assert_eq!(
            entry_titled(&dialog, "No proxy for").text(),
            "localhost, .lan"
        );
        // With an address stored, choosing "Manual" applies at once.
        combo_titled(&dialog, "Proxy").set_selected(2);
        assert_eq!(current(&state).proxy, ProxyMode::Manual);
        window.close();
    }

    #[gtk4::test]
    fn exports_and_imports_report_their_outcome() {
        let _guard = crate::test_support::gtk_lock();
        adw::init().unwrap();
        let profile = tempfile::tempdir().unwrap();
        let state = Rc::new(RefCell::new(ConfigStore::open(
            profile.path().join("config.toml"),
        )));
        let hooks = Rc::new(FakeHooks::default());
        let window = adw::Window::new();
        window.present();
        let (dialog, context) = build(&state, hooks.clone());
        dialog.present(Some(&window));
        let notices = || std::mem::take(&mut *context.notices.borrow_mut());
        let buttons = children_of::<gtk4::Button>(dialog.upcast_ref());
        assert_eq!(
            buttons
                .iter()
                .filter(|button| button.label().as_deref() == Some("Export…"))
                .count(),
            2
        );
        assert!(
            buttons
                .iter()
                .any(|button| button.label().as_deref() == Some("Import…"))
        );

        export_to(&context, ExportKind::Bookmarks, Path::new("/tmp/out.html"));
        assert_eq!(notices(), ["Exported to /tmp/out.html"]);
        export_to(&context, ExportKind::Backup, Path::new("/root/denied"));
        assert_eq!(notices(), ["Could not export: Permission denied"]);

        assert!(import_dialog(&context, Path::new("/tmp/broken.json")).is_none());
        assert_eq!(
            notices(),
            ["Could not read the file: the file is not text in UTF-8"]
        );
        assert!(import_dialog(&context, Path::new("/tmp/empty.html")).is_none());
        assert!(notices()[0].starts_with("Nothing to import: "));

        // Nothing is imported until the question is answered.
        let question = import_dialog(&context, Path::new("/tmp/backup.json")).unwrap();
        assert_eq!(question.heading().as_deref(), Some("Import this file?"));
        assert!(
            question
                .body()
                .starts_with("The file holds 3 bookmarks and 1 history entry.")
        );
        assert!(question.body().contains("2 entries are left out"));
        assert_eq!(question.close_response(), "cancel");
        assert_eq!(hooks.files.borrow().len(), 1);
        question.emit_by_name_with_details::<()>(
            "response",
            glib::Quark::from_str("import"),
            &[&"import"],
        );
        assert_eq!(notices(), ["Imported 3 bookmarks and 1 history entry"]);
        assert_eq!(
            hooks.files.borrow().last().unwrap(),
            "import /tmp/backup.json"
        );

        let question = import_dialog(&context, Path::new("/tmp/locked.json")).unwrap();
        question.emit_by_name_with_details::<()>(
            "response",
            glib::Quark::from_str("import"),
            &[&"import"],
        );
        assert_eq!(notices(), ["Could not import: database is locked"]);
        assert_eq!(
            *hooks.files.borrow(),
            ["export Bookmarks /tmp/out.html", "import /tmp/backup.json"]
        );
        window.close();
    }

    #[test]
    fn import_questions_count_what_a_file_holds() {
        let preview = |bookmarks, history, skipped| BackupPreview {
            bookmarks,
            history,
            skipped,
        };
        assert_eq!(import_question(preview(0, 0, 0)), None);
        assert_eq!(import_question(preview(0, 0, 9)), None);
        assert_eq!(
            import_question(preview(1, 0, 0)).unwrap(),
            "The file holds 1 bookmark. Bookmarks and history you already have are kept as they are."
        );
        assert!(
            import_question(preview(0, 2, 0))
                .unwrap()
                .starts_with("The file holds 2 history entries.")
        );
        let question = import_question(preview(12, 1, 1)).unwrap();
        assert!(question.starts_with("The file holds 12 bookmarks and 1 history entry."));
        assert!(
            question
                .ends_with("1 entry is left out because it is not a web address or is repeated.")
        );
        assert!(import_question(preview(1, 1, 3)).unwrap().ends_with(
            "3 entries are left out because they are not a web address or are repeated."
        ));
        assert_eq!(
            ExportKind::Bookmarks.file_name(),
            "bitter-browser-bookmarks.html"
        );
        assert_eq!(ExportKind::Backup.file_name(), "bitter-browser-backup.json");
        assert_eq!(
            expiry_note(90),
            "Forgotten in 90 days unless the site uses it"
        );
        assert_eq!(expiry_note(1), "Forgotten tomorrow unless the site uses it");
        assert_eq!(expiry_note(0), "Forgotten tomorrow unless the site uses it");
    }
}
