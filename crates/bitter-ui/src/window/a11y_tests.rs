//! Opens the window, its panels, popovers and dialogs one after another.
//! One walk reads the accessibility tree and fails on a control without a
//! name or a role (UI-06.5); another one fails on text that did not go
//! through the catalog (UI-06.2).

use super::browser_tests::*;
use super::*;
use crate::profile_session::testing::entry;
use crate::test_support::a11y::{Tree, problems};
use crate::test_support::{Server, page, settle, skipped_on_wayland, wait_until};
use bitter_core::i18n::marks;
use bitter_core::profiles::Protection;
use std::collections::BTreeMap;

const CHILD: &str = "BITTER_TEST_ACCESSIBILITY_TREE";

/// GTK takes its accessibility backend once, when it opens the display, and
/// the suite runs without one (`GTK_A11Y=none`). The test therefore runs
/// itself again in a process that talks to the accessibility bus. That one
/// gets a headless session of its own: the windows of the other tests would
/// cover its window, and Weston does not draw what is covered.
fn in_a_process_of_its_own(walk: &str) {
    let session = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/headless-session.sh"
    );
    let on_wayland = std::env::var("GDK_BACKEND").is_ok_and(|backend| backend == "wayland");
    let output = std::process::Command::new(session)
        .args(on_wayland.then_some("--wayland"))
        .arg("--")
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("window::a11y_tests::{walk}"),
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, "1")
        .env("GTK_A11Y", "atspi")
        // GTK and libadwaita take their own text from gettext.
        .env("LANGUAGE", "en")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(said.contains("1 passed"), "{said}");
}

#[test]
fn every_control_has_a_name_and_a_role() {
    in_a_process_of_its_own("the_accessibility_tree");
}

/// `scripts/check-locales.py` finds text that is not in the catalog. This
/// finds text that is there and is shown without being looked up: the
/// catalog marks what it returns, and the rest has to be data.
#[test]
fn every_text_comes_from_the_catalog() {
    in_a_process_of_its_own("the_text_on_the_screen");
}

/// What the walk found, by the part of the interface it was found in.
struct Audit {
    /// Looks for text without the catalog's marks instead of for controls
    /// without a name.
    text: bool,
    tree: Tree,
    seen: BTreeMap<String, usize>,
    found: Vec<String>,
}

impl Audit {
    /// Reads the tree with `part` open. `shows` is the name of something in
    /// that part: without it the part was not on the screen, and a walk that
    /// saw nothing would prove nothing.
    fn check(&mut self, part: &str, shows: &str) {
        set_library_widgets_aside();
        let began = std::time::Instant::now();
        let mut nodes = Vec::new();
        let there = (0..40).any(|_| {
            nodes = self.tree.read();
            let there = nodes.iter().any(|node| node.name.contains(shows));
            if !there {
                wait_until(Duration::from_millis(100), || false);
            }
            there
        });
        if !there {
            self.found
                .push(format!("{part}: {shows:?} is not on the screen"));
        }
        if self.text {
            self.check_text(
                part,
                nodes.iter().map(|node| node.name.clone()).chain(texts()),
            );
        } else {
            for (problem, count) in problems(&nodes) {
                self.found.push(format!("{part}: {problem} ({count})"));
            }
        }
        // Says how far a run came that does not end.
        eprintln!("{part}: {} objects, {:?}", nodes.len(), began.elapsed());
        self.seen.insert(part.to_owned(), nodes.len());
    }

    /// Notes each text that is not from the catalog once, with the first part
    /// that shows it.
    fn check_text(&mut self, part: &str, said: impl Iterator<Item = String>) {
        for text in said.filter(|text| !unmarked(text).is_empty()) {
            let text = format!("{text:?}");
            if !self.found.iter().any(|known| known.ends_with(&text)) {
                self.found.push(format!("{part}: {text}"));
            }
        }
    }

    /// The same for the page of the active tab.
    fn page(&mut self, browser: &Browser, part: &str) {
        let view = browser.active().unwrap().view().unwrap();
        let mut said = String::new();
        // A page has a heading once it is there.
        assert!(
            wait_until(WAIT, || {
                said = evaluated(&view.web, PAGE_TEXT);
                said.contains(marks::OPEN)
            }),
            "{part}: {said:?}"
        );
        self.check_text(part, said.lines().map(str::to_owned));
        self.seen.insert(part.to_owned(), said.lines().count());
    }
}

/// Sets aside what the libraries build and the browser cannot reach, so that
/// it does not hide a gap of the browser's (BACKLOG.md, Engine limits). Every
/// WebKitWebView holds an empty text view without a name. The scrolled windows
/// of libadwaita's questions and status pages take the focus, and GTK gives
/// no name to their role.
fn set_library_widgets_aside() {
    for window in gtk4::Window::list_toplevels() {
        for widget in widgets(&window) {
            if widget.is::<gtk4::TextView>()
                && widget
                    .parent()
                    .is_some_and(|parent| parent.is::<webkit6::WebView>())
            {
                crate::a11y::name(&widget, "WebKit");
            }
            // Content that the browser puts into a question is checked.
            let in_question = widget
                .ancestor(adw::AlertDialog::static_type())
                .and_downcast::<adw::AlertDialog>()
                .is_some_and(|question| {
                    question
                        .extra_child()
                        .is_none_or(|content| widget != content && !widget.is_ancestor(&content))
                });
            let in_status = widget.ancestor(adw::StatusPage::static_type()).is_some();
            if widget.is::<gtk4::ScrolledWindow>() && (in_question || in_status) {
                widget.set_focusable(false);
            }
        }
    }
}

fn widgets(root: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut all = vec![root.clone()];
    let mut child = root.first_child();
    while let Some(widget) = child {
        all.extend(widgets(&widget));
        child = widget.next_sibling();
    }
    all
}

/// The text of a page: what it shows and what its elements are called.
const PAGE_TEXT: &str = r#"
(() => {
  if (document.readyState !== "complete" || !document.querySelector("h1")) return "";
  const said = [document.title];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    if (!walker.currentNode.parentElement.closest("script, style"))
      said.push(walker.currentNode.data);
  }
  for (const element of document.querySelectorAll("[title], [aria-label], [placeholder]"))
    for (const name of ["title", "aria-label", "placeholder"])
      said.push(element.getAttribute(name) ?? "");
  return said.map(text => text.trim()).filter(Boolean).join("\n");
})()"#;

/// The text of the shown widgets that the accessibility tree may leave out.
fn texts() -> Vec<String> {
    let mut all = Vec::new();
    for window in gtk4::Window::list_toplevels() {
        all.extend(
            window
                .downcast_ref::<gtk4::Window>()
                .and_then(|window| window.title()),
        );
        for widget in widgets(&window) {
            if !widget.is_mapped() {
                continue;
            }
            all.extend(widget.tooltip_text());
            if let Some(label) = widget.downcast_ref::<gtk4::Label>() {
                all.push(label.text());
            }
            if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
                all.extend(entry.placeholder_text());
            }
            if let Some(entry) = widget.downcast_ref::<gtk4::SearchEntry>() {
                all.extend(entry.placeholder_text());
            }
        }
    }
    all.into_iter().map(String::from).collect()
}

/// Text that does not come from the catalog.
const DATA: &[&str] = &[
    // Names, the same in every language.
    "Bitter Browser",
    "WebKit",
    "WebKitGTK",
    "JavaScript",
    "DOM",
    "DuckDuckGo",
    "Brave Search",
    "Google",
    "English (US)",
    "Português (Brasil)",
    // Keys, after the one they are pressed with, and units.
    "Ctrl",
    "Shift",
    "Down",
    "bytes",
    // A request: its method and what kind the engine says it is.
    "GET",
    "document",
    // What the web platform calls an entry of a page's timing.
    "navigation",
    "paint",
    "first-contentful-paint",
    "resource",
    // What GTK and libadwaita say themselves.
    "About",
    "Avatar of Default",
    "Avatar of Work",
    "Close",
    "Details",
    "Dismiss",
    "Legal",
    "Maximize",
    "Minimize",
    "Report an Issue",
    "Search",
    "Show Password",
    "Troubleshooting",
    // What this walk put on the screen.
    "Fixture",
    "Reading",
    "Default",
    "Work",
    "Full",
    "fixt",
    "meet.example.test",
    "example.test",
    "favicon.ico",
    "page",
];

/// The words of `text` that are not between the catalog's marks and are not
/// data. A text put into another one has marks inside marks.
fn unmarked(text: &str) -> Vec<String> {
    let mut depth = 0;
    let outside: String = text
        .chars()
        .map(|character| match character {
            marks::OPEN => {
                depth += 1;
                ' '
            }
            marks::CLOSE => {
                depth -= 1;
                ' '
            }
            other if depth == 0 => other,
            _ => ' ',
        })
        .collect();
    // Addresses, tags, shortcuts and numbers go first. Between separators,
    // the rest may be a name of its own.
    outside
        .replace('\n', " · ")
        .split_whitespace()
        .filter(|word| !word.contains(['/', '@', '<', '>', '+']))
        .filter(|word| {
            *word == "·" || word.contains(|letter: char| !letter.is_numeric() && letter != '.')
        })
        .collect::<Vec<_>>()
        .join(" ")
        .split(['·', ':', ',', '“', '”'])
        .map(str::trim)
        .filter(|part| !DATA.contains(part))
        .flat_map(str::split_whitespace)
        .filter(|word| word.chars().filter(|letter| letter.is_alphabetic()).count() > 2)
        .filter(|word| !DATA.contains(word))
        .map(str::to_owned)
        .collect()
}

#[test]
fn only_words_outside_the_marks_count() {
    assert!(unmarked("⟦Zoom ⟦in⟧ here⟧, 12 ms · http://127.0.0.1:9/page").is_empty());
    assert_eq!(unmarked("⟦Folder⟧ Reading, collapsed"), ["collapsed"]);
}

/// The first shown widget of a type for which `wanted` holds.
fn shown<T: IsA<gtk4::Widget>>(
    root: &impl IsA<gtk4::Widget>,
    what: &str,
    wanted: impl Fn(&T) -> bool,
) -> T {
    widgets(root.upcast_ref())
        .into_iter()
        .filter(|widget| widget.is_mapped())
        .filter_map(|widget| widget.downcast::<T>().ok())
        .find(|widget| wanted(widget))
        .unwrap_or_else(|| panic!("{what} is not shown"))
}

/// Presses the button with this label or tooltip.
fn press(root: &impl IsA<gtk4::Widget>, text: &str) {
    shown::<gtk4::Button>(root, text, |button| {
        [button.label(), button.tooltip_text()]
            .into_iter()
            .flatten()
            .any(|shown| shown.trim_matches([marks::OPEN, marks::CLOSE]) == text)
    })
    .emit_clicked();
    settle();
}

/// The dialog on top, once there are `count` of them.
fn dialogs(window: &adw::ApplicationWindow, count: usize) -> adw::Dialog {
    assert!(
        wait_until(WAIT, || window.dialogs().n_items() as usize == count),
        "{} dialogs instead of {count}",
        window.dialogs().n_items()
    );
    window.visible_dialog().unwrap()
}

/// Closes the question on top of a dialog.
fn close_question(window: &adw::ApplicationWindow) {
    dialogs(window, 2).force_close();
    dialogs(window, 1);
}

fn close_popovers(window: &adw::ApplicationWindow) {
    for widget in widgets(window.upcast_ref()) {
        if let Ok(popover) = widget.downcast::<gtk4::Popover>() {
            popover.popdown();
        }
    }
    settle();
}

/// Opens a widget's menu the way a right click does.
fn right_click(widget: &gtk4::Widget) {
    let controllers = widget.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|position| controllers.item(position))
        .filter_map(|item| item.downcast::<gtk4::GestureClick>().ok())
        .find(|gesture| gesture.button() == gtk4::gdk::BUTTON_SECONDARY)
        .expect("a right click handler")
        .emit_by_name::<()>("pressed", &[&1i32, &0f64, &0f64]);
}

#[gtk4::test]
#[ignore = "started by every_control_has_a_name_and_a_role in a process of its own"]
fn the_accessibility_tree() {
    walk(false);
}

#[gtk4::test]
#[ignore = "started by every_text_comes_from_the_catalog in a process of its own"]
fn the_text_on_the_screen() {
    marks::start();
    walk(true);
}

fn walk(text: bool) {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    // A popover does not open on a headless Weston without a seat.
    let popovers = !skipped_on_wayland("the popovers of the accessibility check");
    let mut audit = Audit {
        text,
        tree: Tree::start(),
        seen: BTreeMap::new(),
        found: Vec::new(),
    };
    let host = crate::profiles_dialog::testing::FakeHost::new(
        vec![
            entry("default", "Default", Some(Protection::Keyring)),
            entry("p-work", "Work", Some(Protection::Password)),
        ],
        "default",
    );
    let f = Fixture::with_host(|_| {}, Some(host));
    let browser = &f.browser;
    let window = &f.window.window;
    let main = WorkspaceId::Main;

    // The window: tabs, a folder, pins, a private tab and a split.
    let server = Server::start(|_| page("Fixture", &[], "<h1>Fixture</h1>"));
    let address = format!("{}/page", server.base);
    browser.navigate_active(&address);
    let tab = f.active();
    assert!(wait_until(WAIT, || tab.title() == "Fixture"));
    browser.command("pin_tab");
    let folder = browser
        .add_folder(main, "Reading", None, session::FolderColor::ALL[0])
        .unwrap();
    browser.new_tab(main, HISTORY, true);
    let inside = f.active().id.clone();
    browser.move_tab_to_folder(&inside, Some(&folder));
    browser.command("new_private_tab");
    browser.select_id(&tab.id);
    settle();
    audit.check("window", "Fixture");
    browser.command("find");
    audit.check("find bar", "Find in page");
    browser.command("split_view");
    settle();
    audit.check("split view", "Fixture");
    browser.command("split_view");

    // Bitter DevTools, each panel with something in it.
    let view = tab.view().unwrap();
    for (panel, shows) in [
        ("console", "Filter by message or source"),
        ("network", "Requests"),
        ("storage", "Storage"),
        ("elements", "Elements"),
        ("performance", "Performance"),
        ("debug", "Debug"),
    ] {
        browser.show_panels(&view, Some(panel));
        settle();
        wait_until(Duration::from_millis(500), || false);
        audit.check(&format!("{panel} panel"), shows);
        if panel == "network" && popovers {
            let export = shown::<gtk4::MenuButton>(window, "the export menu", |button| {
                button.widget_name() == "network-export"
            });
            export.popup();
            audit.check("network export", "Copy as HAR");
            export.popdown();
            browser.command("reload");
            // The list takes the place of the empty panel with the first request.
            let requests = || {
                widgets(window.upcast_ref()).into_iter().find_map(|widget| {
                    let list = widget.downcast::<gtk4::ColumnView>().ok()?;
                    (list.is_mapped() && list.model()?.n_items() > 0).then_some(list)
                })
            };
            assert!(wait_until(WAIT, || requests().is_some()), "no request");
            let list = requests().unwrap();
            list.model().unwrap().select_item(0, true);
            list.activate_action("network.menu", None).unwrap();
            audit.check("request menu", "Block Request Address");
            close_popovers(window);
        }
        if panel == "storage" {
            press(window, "Clear Site Data…");
            dialogs(window, 1);
            audit.check("clear site data", "Clear Site Data?");
            f.close_dialog();
        }
    }
    super::panels::close_panels(&view);

    if popovers {
        let menu = shown::<gtk4::MenuButton>(window, "the main menu", |button| button.is_primary());
        menu.popup();
        audit.check("main menu", "New Private Tab");
        menu.popdown();
        f.entry()
            .emit_by_name::<()>("icon-press", &[&gtk4::EntryIconPosition::Primary]);
        audit.check("site panel", "Connection is not secure");
        close_popovers(window);
        browser.command("downloads");
        audit.check("downloads", "No downloads");
        close_popovers(window);
        f.entry().grab_focus();
        f.entry().set_text("fixt");
        audit.check("suggestions", "Search DuckDuckGo for “fixt”");
        close_popovers(window);
        browser.sidebar.pins().open_menu(0);
        audit.check("pin menu", "Customize");
        close_popovers(window);
        let row = shown::<gtk4::ListBoxRow>(window, "the tab", |row| {
            widgets(row.upcast_ref()).iter().any(|widget| {
                widget
                    .downcast_ref::<gtk4::Label>()
                    .is_some_and(|label| label.label() == "Fixture")
            })
        });
        right_click(row.upcast_ref());
        audit.check("tab menu", "Duplicate");
        close_popovers(window);
        let footer = shown::<gtk4::Box>(window, "the shortcuts of the sidebar", |area| {
            area.has_css_class("quick-access")
        });
        right_click(footer.upcast_ref());
        audit.check("sidebar shortcuts", "Pin shortcuts to the sidebar");
        close_popovers(window);
    }

    // Each dialog, opened as a person opens it.
    let web = "http://127.0.0.1:9/";
    browser
        .bookmarks
        .add_bookmark(&address, Some("Fixture"))
        .unwrap();
    for (command, shows) in [
        ("palette", "Search browser commands"),
        ("about", "Bitter Browser"),
        ("clear_data", "Clear Browsing Data"),
        ("edit_bookmark", "Edit Bookmark"),
        ("new_folder", "New Folder"),
    ] {
        browser.command(command);
        dialogs(window, 1);
        audit.check(command, shows);
        f.close_dialog();
    }
    browser.folder_command("folder_customize", &folder);
    dialogs(window, 1);
    audit.check("customize folder", "Color");
    f.close_dialog();
    browser.pin_command("pin_customize", 0);
    dialogs(window, 1);
    audit.check("customize pin", "Customize Pin");
    f.close_dialog();
    browser.handle_new_tab_action(HOME_URI, "bitter://newtab/add");
    dialogs(window, 1);
    audit.check("add site", "Add Site");
    f.close_dialog();
    browser.confirm_external(web, "mailto:someone@example.test");
    dialogs(window, 1);
    audit.check("external link", "Open in another application?");
    f.close_dialog();

    browser.command("shortcuts");
    let shortcuts = dialogs(window, 1);
    audit.check("shortcuts", "Keyboard Shortcuts");
    press(&shortcuts, "Restore All");
    dialogs(window, 2);
    audit.check("restore shortcuts", "Restore Every Shortcut?");
    close_question(window);
    shown::<adw::ActionRow>(&shortcuts, "a command", |row| {
        row.is_activatable() && row.is::<adw::ActionRow>()
    })
    .emit_by_name::<()>("activated", &[]);
    dialogs(window, 2);
    audit.check("set a shortcut", "Set Shortcut");
    close_question(window);
    f.close_dialog();

    browser.set_site_permission("https://meet.example.test", Permission::Camera, Some(true));
    for page in [
        preferences::GENERAL,
        preferences::APPEARANCE,
        preferences::PRIVACY,
        preferences::PERMISSIONS,
        preferences::ADVANCED,
    ] {
        browser.show_preferences_page(page);
        dialogs(window, 1);
        audit.check(
            &format!("preferences, {page}"),
            "Bitter Browser Preferences",
        );
        f.close_dialog();
    }

    browser.command("profiles");
    let profiles = dialogs(window, 1);
    audit.check("profiles", "Password for “Default”");
    for (button, shows) in [
        ("Rename", "Rename Profile"),
        ("Remove this profile and its data", "Remove “Work”?"),
    ] {
        press(&profiles, button);
        dialogs(window, 2);
        audit.check(button, shows);
        close_question(window);
    }
    f.close_dialog();

    // Questions that a program or a file leads to.
    for (part, question) in [
        ("attach", crate::app::attach_question()),
        (
            "sign-ins",
            crate::app::sign_ins_question(&["example.test".into()], "Default"),
        ),
        ("import", preferences::import_alert("127.0.0.1")),
        (
            "failure",
            preferences::message(crate::i18n::tr("Could not export"), "Full"),
        ),
    ] {
        f.window.ask(&question);
        dialogs(window, 1);
        audit.check(part, question.heading().unwrap().as_str());
        f.close_dialog();
    }

    // The windows before a profile is open.
    let app = crate::test_support::app();
    for (part, shows, gate) in [
        (
            "password",
            "Unlock “Work”",
            crate::profile_gate::ask_password(&app, "Work", |_| Ok(()), || {}),
        ),
        (
            "protection",
            "Protect “Work”",
            crate::profile_gate::choose_protection(&app, "Work", |_| Ok(()), || {}),
        ),
    ] {
        audit.check(part, shows);
        gate.window.destroy();
    }

    if text {
        for address in ["bitter://newtab", HISTORY, BOOKMARKS] {
            browser.new_tab(main, address, true);
            audit.page(browser, address);
        }
        browser.command("new_private_tab");
        audit.page(browser, "private tab");
    }

    println!("{:?}", audit.seen);
    assert!(audit.found.is_empty(), "{}", audit.found.join("\n"));
}
