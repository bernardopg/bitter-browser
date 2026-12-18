//! The browser's commands: one table for the window actions, their
//! accelerators, the command palette and the keyboard shortcuts dialog.

/// Where a command is listed in the keyboard shortcuts dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Tabs,
    Navigation,
    Page,
    Library,
    Browser,
}

impl Group {
    pub const ALL: [Self; 5] = [
        Self::Tabs,
        Self::Navigation,
        Self::Page,
        Self::Library,
        Self::Browser,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Tabs => "Tabs and workspaces",
            Self::Navigation => "Navigation",
            Self::Page => "Page",
            Self::Library => "History, bookmarks and downloads",
            Self::Browser => "Browser",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Command {
    /// The window action name, without the `win.` prefix.
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    /// GTK accelerators; the first one is shown to the user.
    pub accelerators: &'static [&'static str],
    pub keywords: &'static [&'static str],
    pub group: Group,
    /// Listed in the command palette.
    pub palette: bool,
}

const fn command(
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    accelerators: &'static [&'static str],
    keywords: &'static [&'static str],
    group: Group,
) -> Command {
    Command {
        id,
        title,
        icon,
        accelerators,
        keywords,
        group,
        palette: true,
    }
}

const fn hidden(mut command: Command) -> Command {
    command.palette = false;
    command
}

pub const COMMANDS: &[Command] = &[
    command(
        "new_tab",
        "New Tab",
        "tab-new-symbolic",
        &["<Control>t"],
        &["open", "create", "tab"],
        Group::Tabs,
    ),
    command(
        "new_private_tab",
        "New Private Tab",
        "view-conceal-symbolic",
        &["<Control><Shift>n", "<Control><Shift>p"],
        &["incognito", "private", "anonymous", "tab"],
        Group::Tabs,
    ),
    command(
        "close_private_tabs",
        "Close All Private Tabs",
        "view-conceal-symbolic",
        &[],
        &["incognito", "private", "end", "session"],
        Group::Tabs,
    ),
    command(
        "close_tab",
        "Close Tab",
        "window-close-symbolic",
        &["<Control>w"],
        &["remove", "tab"],
        Group::Tabs,
    ),
    command(
        "close_other_tabs",
        "Close Other Tabs",
        "edit-clear-all-symbolic",
        &[],
        &["remove", "others", "workspace"],
        Group::Tabs,
    ),
    command(
        "reopen_tab",
        "Reopen Closed Tab",
        "edit-undo-symbolic",
        &["<Control><Shift>t"],
        &["restore", "closed", "undo"],
        Group::Tabs,
    ),
    command(
        "unload_tabs",
        "Unload Inactive Tabs",
        "media-playback-pause-symbolic",
        &[],
        &[
            "memory",
            "sleep",
            "discard",
            "free",
            "suspend",
            "performance",
        ],
        Group::Tabs,
    ),
    command(
        "duplicate_tab",
        "Duplicate Tab",
        "edit-copy-symbolic",
        &[],
        &["clone", "copy", "tab"],
        Group::Tabs,
    ),
    command(
        "next_tab",
        "Next Tab",
        "go-down-symbolic",
        &["<Control>Page_Down", "<Control>Tab"],
        &["switch", "cycle"],
        Group::Tabs,
    ),
    command(
        "previous_tab",
        "Previous Tab",
        "go-up-symbolic",
        &["<Control>Page_Up", "<Control><Shift>Tab"],
        &["switch", "cycle"],
        Group::Tabs,
    ),
    command(
        "move_left",
        "Move Tab Earlier",
        "go-up-symbolic",
        &["<Alt><Shift>Left"],
        &["reorder", "left", "previous"],
        Group::Tabs,
    ),
    command(
        "move_right",
        "Move Tab Later",
        "go-down-symbolic",
        &["<Alt><Shift>Right"],
        &["reorder", "right", "next"],
        Group::Tabs,
    ),
    command(
        "move_to_other_workspace",
        "Move Tab to Other Workspace",
        "send-to-symbolic",
        &[],
        &["workspace", "main", "second", "send"],
        Group::Tabs,
    ),
    command(
        "new_folder",
        "New Folder",
        "folder-new-symbolic",
        &[],
        &["group", "organize", "tabs", "sidebar"],
        Group::Tabs,
    ),
    command(
        "pin_tab",
        "Pin or Unpin Page in Quick Access",
        "view-pin-symbolic",
        &["<Control><Shift>b"],
        &["favorite", "shortcut", "speed dial", "sidebar"],
        Group::Tabs,
    ),
    command(
        "workspace_main",
        "Show Workspace 1",
        "view-paged-symbolic",
        &["<Alt>1"],
        &["workspace", "switch", "first"],
        Group::Tabs,
    ),
    command(
        "workspace_second",
        "Show Workspace 2",
        "view-paged-symbolic",
        &["<Alt>2"],
        &["workspace", "switch"],
        Group::Tabs,
    ),
    command(
        "workspace_third",
        "Show Workspace 3",
        "view-paged-symbolic",
        &["<Alt>3"],
        &["switch"],
        Group::Tabs,
    ),
    command(
        "workspace_fourth",
        "Show Workspace 4",
        "view-paged-symbolic",
        &["<Alt>4"],
        &["switch"],
        Group::Tabs,
    ),
    command(
        "workspace_fifth",
        "Show Workspace 5",
        "view-paged-symbolic",
        &["<Alt>5"],
        &["switch"],
        Group::Tabs,
    ),
    command(
        "toggle_mute",
        "Mute or Unmute Tab",
        "audio-volume-muted-symbolic",
        &["<Control>m"],
        &["sound", "audio", "silence"],
        Group::Tabs,
    ),
    command(
        "focus_omnibar",
        "Focus Address Bar",
        "edit-find-symbolic",
        &["<Control>l", "<Alt>d", "F6"],
        &["url", "address", "search", "omnibar"],
        Group::Navigation,
    ),
    command(
        "reload",
        "Reload Page",
        "view-refresh-symbolic",
        &[],
        &["refresh", "page", "stop"],
        Group::Navigation,
    ),
    hidden(command(
        "refresh",
        "Reload Page",
        "view-refresh-symbolic",
        &["<Control>r", "F5"],
        &[],
        Group::Navigation,
    )),
    command(
        "hard_reload",
        "Reload Without Cache",
        "view-refresh-symbolic",
        &["<Control><Shift>r", "<Control>F5"],
        &["refresh", "force", "cache"],
        Group::Navigation,
    ),
    command(
        "back",
        "Go Back",
        "go-previous-symbolic",
        &["<Alt>Left"],
        &["previous", "history"],
        Group::Navigation,
    ),
    command(
        "forward",
        "Go Forward",
        "go-next-symbolic",
        &["<Alt>Right"],
        &["next", "history"],
        Group::Navigation,
    ),
    command(
        "home",
        "Open New Tab Page Here",
        "go-home-symbolic",
        &["<Alt>Home"],
        &["home", "start"],
        Group::Navigation,
    ),
    command(
        "copy_url",
        "Copy Page Address",
        "edit-copy-symbolic",
        &[],
        &["url", "link", "clipboard"],
        Group::Navigation,
    ),
    command(
        "find",
        "Find in Page",
        "edit-find-symbolic",
        &["<Control>f"],
        &["search", "text"],
        Group::Page,
    ),
    hidden(command(
        "find_next",
        "Next Match",
        "go-down-symbolic",
        &["<Control>g"],
        &[],
        Group::Page,
    )),
    hidden(command(
        "find_previous",
        "Previous Match",
        "go-up-symbolic",
        &["<Control><Shift>g"],
        &[],
        Group::Page,
    )),
    command(
        "zoom_in",
        "Zoom In",
        "zoom-in-symbolic",
        &["<Control>plus", "<Control>equal", "<Control>KP_Add"],
        &["bigger", "larger"],
        Group::Page,
    ),
    command(
        "zoom_out",
        "Zoom Out",
        "zoom-out-symbolic",
        &["<Control>minus", "<Control>KP_Subtract"],
        &["smaller"],
        Group::Page,
    ),
    command(
        "zoom_reset",
        "Reset Zoom",
        "zoom-original-symbolic",
        &["<Control>0", "<Control>KP_0"],
        &["default", "actual size"],
        Group::Page,
    ),
    // F11 is handled by a capture-phase key controller, before the page.
    command(
        "fullscreen",
        "Toggle Full Screen",
        "view-fullscreen-symbolic",
        &[],
        &["fullscreen", "immersive"],
        Group::Page,
    ),
    command(
        "print",
        "Print Page",
        "printer-symbolic",
        &["<Control>p"],
        &["paper", "pdf"],
        Group::Page,
    ),
    command(
        "devtools",
        "Developer Tools",
        "applications-engineering-symbolic",
        &["F12", "<Control><Shift>i"],
        &["inspector", "debug", "console"],
        Group::Page,
    ),
    // Opens the panels on the one shown last. Ctrl+Shift+J, its key until
    // DEV-08.2, went to Show Console, what the key does in other browsers.
    command(
        "diagnostics",
        "Open Bitter DevTools",
        "applications-engineering-symbolic",
        &[],
        &[
            "console",
            "network",
            "storage",
            "performance",
            "css",
            "debug",
        ],
        Group::Page,
    ),
    // The keys of the panels conflict with no shortcut of the browser, of
    // GTK, of WebKit or of the Web Inspector; Network and Storage use the
    // keys Firefox gives its panels of the same name.
    command(
        "show_console",
        "Show Console",
        "utilities-terminal-symbolic",
        &["<Control><Shift>j"],
        &["devtools", "log", "javascript", "errors", "messages"],
        Group::Page,
    ),
    command(
        "show_network",
        "Show Network",
        "network-transmit-receive-symbolic",
        &["<Control><Shift>e"],
        &["devtools", "requests", "http", "traffic", "har"],
        Group::Page,
    ),
    command(
        "show_storage",
        "Show Storage",
        "drive-harddisk-symbolic",
        &["<Shift>F9"],
        &["devtools", "local storage", "session storage", "cookie"],
        Group::Page,
    ),
    command(
        "inspect_element",
        "Inspect Element",
        "find-location-symbolic",
        &["<Control><Shift>c"],
        &["inspector", "picker", "select element", "devtools"],
        Group::Page,
    ),
    command(
        "inspector_side",
        "Move Inspector to the Other Side",
        "sidebar-show-right-symbolic",
        &[],
        &["inspector", "dock", "devtools", "bottom", "right"],
        Group::Page,
    ),
    command(
        "history",
        "Open History",
        "document-open-recent-symbolic",
        &["<Control>h"],
        &["visited", "recent"],
        Group::Library,
    ),
    command(
        "bookmarks",
        "Open Bookmarks",
        "user-bookmarks-symbolic",
        &["<Control>b", "<Control><Shift>o"],
        &["saved", "favorites"],
        Group::Library,
    ),
    command(
        "bookmark_page",
        "Bookmark or Unbookmark Page",
        "starred-symbolic",
        &["<Control>d"],
        &["save", "favorite", "star"],
        Group::Library,
    ),
    command(
        "edit_bookmark",
        "Edit Bookmark Title",
        "document-edit-symbolic",
        &["<Control><Shift>d"],
        &["rename", "bookmark"],
        Group::Library,
    ),
    command(
        "downloads",
        "Show Downloads",
        "folder-download-symbolic",
        &["<Control>j"],
        &["files", "saved"],
        Group::Library,
    ),
    command(
        "clear_data",
        "Clear Browsing Data",
        "user-trash-symbolic",
        &["<Control><Shift>Delete"],
        &["privacy", "cookies", "cache", "delete"],
        Group::Library,
    ),
    hidden(command(
        "palette",
        "Command Palette",
        "system-run-symbolic",
        &["<Control>k"],
        &[],
        Group::Browser,
    )),
    command(
        "toggle_sidebar",
        "Show or Hide Sidebar",
        "sidebar-show-symbolic",
        &["F9"],
        &["tabs", "panel"],
        Group::Browser,
    ),
    command(
        "split_view",
        "Toggle Split View",
        "view-dual-symbolic",
        &["<Control><Alt>s"],
        &["side", "two", "panes", "tile", "compare", "dual"],
        Group::Browser,
    ),
    command(
        "split_focus",
        "Focus Other Split Pane",
        "go-next-symbolic",
        &["<Control>F6"],
        &["side", "switch", "panes", "split"],
        Group::Browser,
    ),
    command(
        "split_swap",
        "Swap Split Panes",
        "object-flip-horizontal-symbolic",
        &[],
        &["side", "exchange", "left", "right", "split"],
        Group::Browser,
    ),
    command(
        "zen_mode",
        "Toggle Zen Mode",
        "view-reveal-symbolic",
        &["<Control><Alt>z"],
        &[
            "focus",
            "compact",
            "slim",
            "hide",
            "distraction",
            "toolbar",
            "sidebar",
        ],
        Group::Browser,
    ),
    command(
        "site_permissions",
        "Site Permissions",
        "preferences-system-privacy-symbolic",
        &[],
        &["camera", "microphone", "location", "notifications"],
        Group::Browser,
    ),
    command(
        "profiles",
        "Profiles",
        "avatar-default-symbolic",
        &[],
        &["user", "account", "switch", "password", "people"],
        Group::Browser,
    ),
    command(
        "preferences",
        "Open Preferences",
        "emblem-system-symbolic",
        &["<Control>comma"],
        &["settings", "options", "configure"],
        Group::Browser,
    ),
    command(
        "shortcuts",
        "Keyboard Shortcuts",
        "preferences-desktop-keyboard-shortcuts-symbolic",
        &["<Control>question"],
        &["keys", "help", "hotkeys"],
        Group::Browser,
    ),
    command(
        "about",
        "About Bitter Browser",
        "help-about-symbolic",
        &[],
        &["version", "license", "credits"],
        Group::Browser,
    ),
];

thread_local! {
    /// The shortcuts the person changed, by command id, for the profile on
    /// screen. Set by the window when it opens and after each change.
    static CHANGED: std::cell::RefCell<std::collections::BTreeMap<String, Vec<String>>> =
        std::cell::RefCell::default();
}

/// Uses these changed shortcuts from now on; commands not listed have
/// their defaults.
pub fn set_changed(changed: std::collections::BTreeMap<String, Vec<String>>) {
    CHANGED.with(|current| *current.borrow_mut() = changed);
}

/// Shortcuts that cannot be changed: what they do and their accelerator.
pub const FIXED: &[(&str, &str)] = &[
    ("Switch to tab 1", "<Control>1"),
    ("Switch to tab 2", "<Control>2"),
    ("Switch to tab 3", "<Control>3"),
    ("Switch to tab 4", "<Control>4"),
    ("Switch to tab 5", "<Control>5"),
    ("Switch to tab 6", "<Control>6"),
    ("Switch to tab 7", "<Control>7"),
    ("Switch to tab 8", "<Control>8"),
    ("Switch to the last tab", "<Control>9"),
    ("Toggle Full Screen", "F11"),
    ("Main menu", "F10"),
    ("Quit", "<Control>q"),
];

impl Command {
    /// Whether the person may change this command's shortcuts. Full screen
    /// keeps F11, which the window handles before pages see it.
    pub fn editable(&self) -> bool {
        self.id != "fullscreen"
    }

    /// The accelerators in use: the person's, or the defaults.
    pub fn accels(&self) -> Vec<String> {
        CHANGED
            .with(|changed| changed.borrow().get(self.id).cloned())
            .unwrap_or_else(|| {
                self.accelerators
                    .iter()
                    .map(|accelerator| (*accelerator).to_owned())
                    .collect()
            })
    }

    /// Whether the person changed this command's shortcuts.
    pub fn changed(&self) -> bool {
        CHANGED.with(|changed| changed.borrow().contains_key(self.id))
    }

    /// The first accelerator as people read it, such as `Ctrl+Shift+T`.
    pub fn shortcut(&self) -> String {
        match self.id {
            "fullscreen" => "F11".into(),
            _ => self
                .accels()
                .first()
                .map(|accelerator| shortcut_label(accelerator))
                .unwrap_or_default(),
        }
    }

    /// Whether the title or a keyword contains `query` (lower case).
    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || crate::i18n::tr(self.title).to_lowercase().contains(query)
            || self.title.to_lowercase().contains(query)
            || self
                .keywords
                .iter()
                .any(|keyword| keyword.to_lowercase().contains(query))
    }
}

/// The commands the palette lists that match `query`, in table order.
pub fn search(query: &str) -> Vec<&'static Command> {
    let query = query.trim().to_lowercase();
    COMMANDS
        .iter()
        .filter(|command| command.palette && command.matches(&query))
        .collect()
}

pub fn find(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.id == id)
}

/// The shortcut of a command as people read it, or nothing.
pub fn shortcut_of(id: &str) -> String {
    find(id).map(Command::shortcut).unwrap_or_default()
}

/// A tooltip with the command's shortcut, such as `Downloads (Ctrl+J)`.
pub fn tooltip(text: &str, id: &str) -> String {
    let text = crate::i18n::tr(text);
    match shortcut_of(id) {
        shortcut if shortcut.is_empty() => text.to_owned(),
        shortcut => format!("{text} ({shortcut})"),
    }
}

/// The canonical form of an accelerator, so `<Ctrl>T` and `<Control>t`
/// compare equal; `None` when GTK cannot read it.
pub fn normalize(accelerator: &str) -> Option<String> {
    let (key, modifiers) = gtk4::accelerator_parse(accelerator)?;
    let key = key.to_lower();
    gtk4::accelerator_valid(key, modifiers)
        .then(|| gtk4::accelerator_name(key, modifiers).to_string())
}

/// Who else uses an accelerator: a command other than `except`, or a fixed
/// shortcut. Returns the title to show.
pub fn used_by(accelerator: &str, except: &str) -> Option<String> {
    let wanted = normalize(accelerator)?;
    let same = |other: &str| normalize(other).as_deref() == Some(wanted.as_str());
    COMMANDS
        .iter()
        .filter(|command| command.id != except)
        .find(|command| command.accels().iter().any(|other| same(other)))
        .map(|command| command.title.to_owned())
        .or_else(|| {
            FIXED
                .iter()
                .find(|(_, fixed)| same(fixed))
                .map(|(title, _)| (*title).to_owned())
        })
}

/// Whether an accelerator belongs to a shortcut that cannot be changed.
pub fn fixed(accelerator: &str) -> bool {
    let wanted = normalize(accelerator);
    wanted.is_some() && FIXED.iter().any(|(_, fixed)| normalize(fixed) == wanted)
}

/// The commands whose shortcuts clash with another command's or a fixed
/// one, each with what it clashes with.
pub fn conflicts() -> Vec<(&'static str, String)> {
    COMMANDS
        .iter()
        .filter_map(|command| {
            command
                .accels()
                .iter()
                .find_map(|accelerator| used_by(accelerator, command.id))
                .map(|other| (command.id, other))
        })
        .collect()
}

/// Whether a key may be a shortcut: with Ctrl, Alt or Super, or a function
/// key. A letter alone would take it from text fields and pages.
pub fn acceptable(key: gtk4::gdk::Key, modifiers: gtk4::gdk::ModifierType) -> bool {
    use gtk4::gdk::ModifierType;
    let strong = ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SUPER_MASK;
    use gtk4::glib::translate::IntoGlib;
    let function = (gtk4::gdk::Key::F1.into_glib()..=gtk4::gdk::Key::F35.into_glib())
        .contains(&key.into_glib());
    gtk4::accelerator_valid(key, modifiers) && (modifiers.intersects(strong) || function)
}

/// Turns a GTK accelerator such as `<Control><Shift>t` into `Ctrl+Shift+T`.
pub fn shortcut_label(accelerator: &str) -> String {
    let mut parts = Vec::new();
    let mut rest = accelerator;
    while let Some(stripped) = rest.strip_prefix('<') {
        let Some((modifier, after)) = stripped.split_once('>') else {
            break;
        };
        parts.push(match modifier {
            "Control" | "Primary" => "Ctrl".to_owned(),
            other => other.to_owned(),
        });
        rest = after;
    }
    parts.push(match rest {
        "plus" | "KP_Add" => "+".to_owned(),
        "minus" | "KP_Subtract" => "−".to_owned(),
        "equal" => "=".to_owned(),
        "comma" => ",".to_owned(),
        "question" => "?".to_owned(),
        "slash" => "/".to_owned(),
        "Page_Down" => "Page Down".to_owned(),
        "Page_Up" => "Page Up".to_owned(),
        "KP_0" => "0".to_owned(),
        key if key.chars().count() == 1 => key.to_uppercase(),
        key => key.to_owned(),
    });
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn command_ids_are_unique_and_titled() {
        let mut ids = HashSet::new();
        for command in COMMANDS {
            assert!(ids.insert(command.id), "duplicate id {}", command.id);
            assert!(!command.title.is_empty());
            assert!(!command.icon.is_empty());
        }
    }

    #[test]
    fn no_accelerator_is_bound_twice() {
        let mut bound: HashMap<&str, &str> = HashMap::new();
        for command in COMMANDS {
            for accelerator in command.accelerators {
                if let Some(other) = bound.insert(accelerator, command.id) {
                    panic!("{accelerator} is bound to {other} and {}", command.id);
                }
            }
        }
    }

    /// Keys the engine and the toolkit take for themselves, with who takes
    /// them: GTK's text fields and window, WebKit's editing, and the Web
    /// Inspector of WebKitGTK 2.54 (`WI.KeyboardShortcut` in its
    /// `Main.js`, where Command or Control is Control and Option is Alt).
    const TAKEN: &[(&str, &str)] = &[
        ("GTK: emoji", "<Control>period"),
        ("GTK: emoji", "<Control>semicolon"),
        ("GTK: Unicode input", "<Control><Shift>u"),
        ("GTK: select all, none", "<Control>a"),
        ("GTK: select none", "<Control><Shift>a"),
        ("GTK: undo, redo", "<Control>z"),
        ("GTK: redo", "<Control><Shift>z"),
        ("GTK: cut, copy, paste", "<Control>x"),
        ("GTK: cut, copy, paste", "<Control>c"),
        ("GTK: cut, copy, paste", "<Control>v"),
        ("GTK: context menu", "<Shift>F10"),
        ("GTK: context menu", "Menu"),
        ("GTK Inspector", "<Control><Shift>i"),
        ("GTK Inspector", "<Control><Shift>d"),
        ("WebKit: bold", "<Control>b"),
        ("WebKit: italic", "<Control>i"),
        ("WebKit: underline", "<Control>u"),
        ("Web Inspector: console tab", "<Control><Alt>c"),
        ("Web Inspector: reload from origin", "<Control><Alt>r"),
        ("Web Inspector: details sidebar", "<Control><Alt>0"),
        ("Web Inspector: tab 1", "<Control><Alt>1"),
        ("Web Inspector: tab 2", "<Control><Alt>2"),
        ("Web Inspector: tab 3", "<Control><Alt>3"),
        ("Web Inspector: tab 4", "<Control><Alt>4"),
        ("Web Inspector: tab 5", "<Control><Alt>5"),
        ("Web Inspector: tab 6", "<Control><Alt>6"),
        ("Web Inspector: tab 7", "<Control><Alt>7"),
        ("Web Inspector: tab 8", "<Control><Alt>8"),
        ("Web Inspector: tab 9", "<Control><Alt>9"),
        ("Web Inspector: save as", "<Control><Shift>s"),
        ("Web Inspector: save", "<Control>s"),
        ("Web Inspector: find previous", "<Control><Shift>g"),
        ("Web Inspector: open resource", "<Control><Shift>o"),
        ("Web Inspector: search", "<Control><Shift>f"),
        ("Web Inspector: dock", "<Control><Shift>d"),
        ("Web Inspector: inspect mode", "<Control><Shift>c"),
        ("Web Inspector: navigation sidebar", "<Control><Shift>0"),
        ("Web Inspector: zoom", "<Control><Shift>plus"),
        ("Web Inspector: zoom", "<Control><Shift>minus"),
        ("Web Inspector: step next", "<Control><Shift>apostrophe"),
        ("Web Inspector: step out", "<Control><Shift>semicolon"),
        ("Web Inspector: tabs", "<Control><Shift>braceleft"),
        ("Web Inspector: tabs", "<Control><Shift>braceright"),
        ("Web Inspector: tabs", "<Control><Shift>Left"),
        ("Web Inspector: tabs", "<Control><Shift>Right"),
        ("Web Inspector: pause", "<Control>y"),
        ("Web Inspector: pause", "<Control>backslash"),
        ("Web Inspector: step over", "<Control>apostrophe"),
        ("Web Inspector: step into", "<Control>semicolon"),
        ("Web Inspector: clear console", "<Control>k"),
        ("Web Inspector: clear console", "<Control>l"),
        ("Web Inspector: find", "<Control>e"),
        ("Web Inspector: comment", "<Control>slash"),
        ("Web Inspector: debugger", "F6"),
        ("Web Inspector: debugger", "F7"),
        ("Web Inspector: debugger", "F8"),
        ("Web Inspector: debugger", "F9"),
    ];

    /// DEV-08.2: no two default shortcuts are the same keys, whatever way
    /// they are written, and the panels' keys take none that GTK, WebKit or
    /// the Web Inspector use.
    #[gtk4::test]
    fn default_shortcuts_collide_with_nothing() {
        let _guard = crate::test_support::gtk_lock();
        // A window of another test may have left a profile's changes.
        set_changed(Default::default());
        let mut owner: HashMap<String, &str> = HashMap::new();
        let defaults = COMMANDS.iter().flat_map(|command| {
            command
                .accelerators
                .iter()
                .map(move |accelerator| (command.title, *accelerator))
        });
        for (title, accelerator) in defaults.chain(FIXED.iter().copied()) {
            // `normalize` refuses Tab, which GTK takes for focus but still
            // binds as an application accelerator.
            let key = gtk4::accelerator_parse(accelerator)
                .map(|(key, modifiers)| gtk4::accelerator_name(key.to_lower(), modifiers))
                .unwrap_or_else(|| panic!("GTK cannot read {accelerator} of {title}"))
                .to_string();
            if let Some(other) = owner.insert(key, title) {
                panic!("{accelerator} is the key of {other} and of {title}");
            }
        }
        let panels = ["show_console", "show_network", "show_storage"];
        for id in panels {
            let command = find(id).unwrap();
            assert!(command.palette && command.editable());
            for accelerator in command.accelerators {
                let key = normalize(accelerator);
                assert!(key.is_some());
                for (taker, taken) in TAKEN {
                    let taken = normalize(taken);
                    assert!(taken.is_some(), "{taker}");
                    assert_ne!(key, taken, "{} takes a key of {taker}", command.title);
                }
            }
        }
        // The usual key of the console belongs to it, not to Open Bitter
        // DevTools, which shows the panel shown last.
        assert_eq!(find("show_console").unwrap().shortcut(), "Ctrl+Shift+J");
        assert_eq!(find("show_network").unwrap().shortcut(), "Ctrl+Shift+E");
        assert_eq!(find("show_storage").unwrap().shortcut(), "Shift+F9");
        assert_eq!(find("diagnostics").unwrap().shortcut(), "");
        assert!(conflicts().is_empty(), "{:?}", conflicts());
    }

    #[test]
    fn accelerators_become_readable_shortcuts() {
        assert_eq!(shortcut_label("<Control>t"), "Ctrl+T");
        assert_eq!(
            shortcut_label("<Control><Shift>Delete"),
            "Ctrl+Shift+Delete"
        );
        assert_eq!(shortcut_label("<Alt><Shift>Left"), "Alt+Shift+Left");
        assert_eq!(shortcut_label("<Control>Page_Down"), "Ctrl+Page Down");
        assert_eq!(shortcut_label("<Control>plus"), "Ctrl++");
        assert_eq!(shortcut_label("<Control>minus"), "Ctrl+−");
        assert_eq!(shortcut_label("<Control>comma"), "Ctrl+,");
        assert_eq!(shortcut_label("<Primary>KP_0"), "Ctrl+0");
        assert_eq!(shortcut_label("F9"), "F9");
        assert_eq!(shortcut_label("<Broken"), "<Broken");
    }

    #[test]
    fn shortcuts_show_the_first_accelerator_and_f11_for_full_screen() {
        assert_eq!(find("new_tab").unwrap().shortcut(), "Ctrl+T");
        assert_eq!(find("fullscreen").unwrap().shortcut(), "F11");
        assert_eq!(find("about").unwrap().shortcut(), "");
        assert!(find("missing").is_none());
    }

    #[test]
    fn search_matches_titles_and_keywords_without_case() {
        let ids = |query| search(query).into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert!(ids("").len() > 30);
        assert!(ids("  ZOOM ").starts_with(&["zoom_in", "zoom_out", "zoom_reset"]));
        assert_eq!(ids("cookies"), ["clear_data"]);
        assert!(ids("no such command").is_empty());
        // Duplicates kept for their accelerators stay out of the palette.
        assert!(!ids("").contains(&"refresh"));
        assert!(!ids("").contains(&"palette"));
    }

    #[test]
    fn every_group_has_a_title_and_commands() {
        for group in Group::ALL {
            assert!(!group.title().is_empty());
            assert!(COMMANDS.iter().any(|command| command.group == group));
        }
    }
}
