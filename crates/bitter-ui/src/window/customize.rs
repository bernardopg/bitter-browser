//! What the person customizes in the window: keyboard shortcuts and the
//! New Tab page (its sites, or another start page), both kept in the
//! profile.

use super::*;
use crate::shortcut_editor;
use bitter_core::new_tab::{Site, StartPage, web_address};
use std::collections::BTreeMap;

/// The shortcuts a profile changed, as the command table reads them.
pub(super) fn changed_shortcuts(bindings: &KeyBindings) -> BTreeMap<String, Vec<String>> {
    bindings
        .changed()
        .map(|(id, shortcuts)| (id.to_owned(), shortcuts.to_vec()))
        .collect()
}

/// A New Tab page action: from a link of the page itself.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NewTabAction {
    Remove(String),
    Move(String, usize),
    Edit(String),
    Add,
    Reset,
    Settings,
}

/// Parses `bitter://newtab/remove?url=…` and the page's other links.
pub(super) fn new_tab_action(uri: &str) -> Option<NewTabAction> {
    let parsed = url::Url::parse(uri).ok()?;
    if parsed.scheme() != "bitter" || parsed.host_str() != Some("newtab") {
        return None;
    }
    let value = |key: &str| {
        parsed
            .query_pairs()
            .find_map(|(name, value)| (name == key).then(|| value.into_owned()))
    };
    Some(match parsed.path() {
        "/remove" => NewTabAction::Remove(value("url")?),
        "/move" => NewTabAction::Move(value("url")?, value("to")?.parse().ok()?),
        "/edit" => NewTabAction::Edit(value("url")?),
        "/add" => NewTabAction::Add,
        "/reset" => NewTabAction::Reset,
        "/settings" => NewTabAction::Settings,
        _ => return None,
    })
}

/// What a person types as a site's address: `github.com` becomes
/// `https://github.com/`. Only web addresses are kept.
pub(super) fn site_address(input: &str) -> Option<String> {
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
    // A bare word is a search, not a site.
    if !(host.contains('.')
        || host == "localhost"
        || parsed
            .host()
            .is_some_and(|host| matches!(host, url::Host::Ipv4(_) | url::Host::Ipv6(_))))
    {
        return None;
    }
    let address = parsed.to_string();
    web_address(&address).then_some(address)
}

struct ShortcutHooks(Weak<Browser>);

impl ShortcutHooks {
    fn with(
        &self,
        change: impl FnOnce(&mut KeyBindings) -> std::io::Result<()>,
    ) -> Result<(), String> {
        let browser = self
            .0
            .upgrade()
            .ok_or_else(|| crate::i18n::tr("the window is closed"))?;
        let result = change(&mut browser.key_bindings.borrow_mut());
        // What the table shows follows what is saved, also after a failure.
        commands::set_changed(changed_shortcuts(&browser.key_bindings.borrow()));
        result.map_err(|error| error.to_string())
    }
}

impl shortcut_editor::Bindings for ShortcutHooks {
    fn set(&self, id: &str, accelerators: Vec<String>) -> Result<(), String> {
        self.with(|bindings| bindings.set(id, accelerators))
    }

    fn reset(&self, id: &str) -> Result<(), String> {
        self.with(|bindings| bindings.reset(id))
    }

    fn reset_all(&self) -> Result<(), String> {
        self.with(KeyBindings::reset_all)
    }
}

impl Browser {
    /// Gives every window action the shortcuts in use.
    pub(super) fn apply_shortcuts(&self, app: &adw::Application) {
        for command in commands::COMMANDS {
            // The picker's key presses go to the inspector instead.
            if command.id == inspector::PICK {
                app.set_accels_for_action(&format!("win.{}", command.id), &[]);
                continue;
            }
            let accels = command.accels();
            let accels: Vec<&str> = accels.iter().map(String::as_str).collect();
            app.set_accels_for_action(&format!("win.{}", command.id), &accels);
        }
    }

    /// After the shortcuts changed: applies them and shows them everywhere.
    fn shortcuts_changed(&self) {
        if let Some(app) = self
            .window
            .upgrade()
            .and_then(|window| window.application())
            .and_then(|app| app.downcast::<adw::Application>().ok())
        {
            self.apply_shortcuts(&app);
        }
        self.toolbar.refresh_tooltips();
        self.sidebar
            .new_tab_button()
            .set_tooltip_text(Some(&commands::tooltip("New Tab", "new_tab")));
        self.downloads.refresh_tooltip();
        self.refresh_new_tab_pages();
    }

    /// The Keyboard Shortcuts dialog, over `parent` or the window.
    pub(super) fn show_shortcuts(self: &Rc<Self>, parent: Option<&gtk4::Widget>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if parent.is_none() && window.visible_dialog().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let dialog =
            shortcut_editor::dialog(Rc::new(ShortcutHooks(Rc::downgrade(self))), move || {
                if let Some(browser) = weak.upgrade() {
                    browser.shortcuts_changed();
                }
            });
        dialog.present(Some(parent.unwrap_or(window.upcast_ref())));
    }

    /// The address a new tab opens, when the person chose a page of the web
    /// instead of the browser's own.
    pub(super) fn start_address(&self) -> Option<String> {
        self.new_tab_page.borrow().address().map(str::to_owned)
    }

    /// Changes what new tabs open. Returns what to tell the person.
    pub(super) fn set_start_page(&self, page: StartPage) -> Result<(), String> {
        self.new_tab_page
            .borrow_mut()
            .set_page(page)
            .map_err(|error| error.to_string())
    }

    /// The most visited sites, one per host.
    fn frequent(&self) -> Vec<Site> {
        self.frequent_sites()
            .into_iter()
            .map(|(url, title)| Site { url, title })
            .collect()
    }

    /// The sites of the New Tab page and whether the person arranged them.
    pub(super) fn new_tab_sites(&self) -> (Vec<Site>, bool) {
        let page = self.new_tab_page.borrow();
        (page.sites(&self.frequent()), page.customized())
    }

    /// Runs a link of the New Tab page. Returns whether its sites changed,
    /// or `None` when `uri` is not such a link from the New Tab page.
    pub(super) fn handle_new_tab_action(self: &Rc<Self>, source: &str, uri: &str) -> Option<bool> {
        let action = new_tab_action(uri)?;
        if source != HOME_URI {
            return None;
        }
        let frequent = self.frequent();
        let result = match action {
            NewTabAction::Remove(url) => self.new_tab_page.borrow_mut().remove(&url, &frequent),
            NewTabAction::Move(url, index) => self
                .new_tab_page
                .borrow_mut()
                .move_to(&url, index, &frequent),
            NewTabAction::Reset => self.new_tab_page.borrow_mut().reset_sites(),
            NewTabAction::Edit(url) => {
                let site = self
                    .new_tab_page
                    .borrow()
                    .sites(&frequent)
                    .into_iter()
                    .find(|site| site.url == url);
                if let Some(site) = site {
                    self.site_dialog(Some(site));
                }
                return Some(false);
            }
            NewTabAction::Add => {
                self.site_dialog(None);
                return Some(false);
            }
            NewTabAction::Settings => {
                self.show_preferences_page(preferences::GENERAL);
                return Some(false);
            }
        };
        match result {
            Ok(()) => Some(true),
            Err(error) => {
                tracing::warn!("Could not change the New Tab page: {error}");
                self.toast(crate::i18n::tr("The New Tab page could not be changed. Check disk space and profile permissions."));
                Some(false)
            }
        }
    }

    /// Asks for a site's name and address, to add it to the New Tab page or
    /// change one that is there.
    fn site_dialog(self: &Rc<Self>, editing: Option<Site>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let dialog = adw::AlertDialog::builder()
            .heading(if editing.is_some() {
                crate::i18n::tr("Edit Site")
            } else {
                crate::i18n::tr("Add Site")
            })
            .body(crate::i18n::tr("The site appears on the New Tab page."))
            .build();
        let name = adw::EntryRow::builder()
            .title(crate::i18n::tr("Name"))
            .activates_default(true)
            .build();
        let address = adw::EntryRow::builder()
            .title(crate::i18n::tr("Address"))
            .input_purpose(gtk4::InputPurpose::Url)
            .activates_default(true)
            .build();
        if let Some(site) = &editing {
            name.set_text(&site.title);
            address.set_text(&site.url);
        }
        let list = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        crate::a11y::name(&list, crate::i18n::tr("Site"));
        list.append(&name);
        list.append(&address);
        dialog.set_extra_child(Some(&list));
        dialog.add_responses(&[
            ("cancel", crate::i18n::tr("Cancel")),
            ("save", crate::i18n::tr("Save")),
        ]);
        dialog.set_close_response("cancel");
        dialog.set_default_response(Some("save"));
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        let check = {
            let dialog = dialog.downgrade();
            move |entry: &adw::EntryRow| {
                let valid = site_address(&entry.text()).is_some();
                if valid || entry.text().is_empty() {
                    entry.remove_css_class("error");
                } else {
                    entry.add_css_class("error");
                }
                if let Some(dialog) = dialog.upgrade() {
                    dialog.set_response_enabled("save", valid);
                }
            }
        };
        check(&address);
        address.connect_changed(check);
        let weak = Rc::downgrade(self);
        dialog.connect_response(Some("save"), move |_, _| {
            let Some(browser) = weak.upgrade() else {
                return;
            };
            let Some(url) = site_address(&address.text()) else {
                return;
            };
            let title = match name.text().trim() {
                "" => url::Url::parse(&url)
                    .ok()
                    .and_then(|parsed| parsed.host_str().map(str::to_owned))
                    .unwrap_or_default(),
                title => title.to_owned(),
            };
            let site = Site { url, title };
            let frequent = browser.frequent();
            let result = match &editing {
                Some(old) => browser
                    .new_tab_page
                    .borrow_mut()
                    .replace(&old.url, site, &frequent),
                None => browser.new_tab_page.borrow_mut().add(site, &frequent),
            };
            match result {
                Ok(()) => browser.refresh_new_tab_pages(),
                Err(error) => browser.toast(
                    &crate::i18n::tr("The site could not be saved: {error}.")
                        .replace("{error}", &error.to_string()),
                ),
            }
        });
        dialog.present(Some(&window));
    }

    /// Puts the icons of the sites an internal page lists in place of their
    /// initials: the ones already known at once, the others when the icon
    /// database answers.
    pub(super) fn fill_favicons(self: &Rc<Self>, tab: &Rc<Tab>, view: &TabView, urls: Vec<String>) {
        if tab.private {
            return;
        }
        let page = tab.uri();
        let Some(database) = self
            .network
            .website_data_manager()
            .and_then(|data| data.favicon_database())
        else {
            return;
        };
        for url in urls {
            if self.favicons.borrow().contains_key(&url) {
                continue;
            }
            let weak = Rc::downgrade(self);
            let weak_tab = Rc::downgrade(tab);
            let wanted = page.clone();
            let site = url.clone();
            database.favicon(&url, gio::Cancellable::NONE, move |result| {
                let Ok(texture) = result else {
                    return;
                };
                let Some((browser, tab)) = upgrade(&weak, &weak_tab) else {
                    return;
                };
                let png = texture.save_to_png_bytes();
                let data = format!("data:image/png;base64,{}", glib::base64_encode(&png));
                browser.favicons.borrow_mut().insert(site, data);
                if tab.uri() == wanted
                    && let Some(view) = tab.view()
                {
                    browser.show_favicons(&view);
                }
            });
        }
        self.show_favicons(view);
    }

    /// Runs the page side of `fill_favicons` with the icons known now.
    pub(super) fn show_favicons(&self, view: &TabView) {
        let icons: serde_json::Map<String, serde_json::Value> = self
            .favicons
            .borrow()
            .iter()
            .map(|(url, data)| (url.clone(), serde_json::Value::String(data.clone())))
            .collect();
        if icons.is_empty() {
            return;
        }
        let script = format!(
            "(() => {{ const icons = {}; for (const avatar of document.querySelectorAll('[data-favicon]')) {{ const src = icons[avatar.dataset.favicon]; if (!src || avatar.dataset.filled) continue; const image = new Image(); image.alt = ''; image.src = src; avatar.replaceChildren(image); avatar.classList.add('has-icon'); avatar.dataset.filled = '1'; }} }})()",
            serde_json::Value::Object(icons)
        );
        view.web
            .evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
    }
}

#[cfg(test)]
mod tests {
    use super::super::browser_tests::Fixture;
    use super::*;
    use crate::shortcut_editor::Bindings;
    use crate::test_support::{Server, page, wait_until};
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(20);

    /// Runs a script in the active page and returns its value as text.
    fn script(f: &Fixture, source: &str) -> String {
        let view = f.active().view().unwrap();
        let value: Rc<RefCell<Option<String>>> = Rc::default();
        let slot = value.clone();
        view.web
            .evaluate_javascript(source, None, None, gio::Cancellable::NONE, move |result| {
                slot.replace(Some(
                    result
                        .map(|value| value.to_str().to_string())
                        .unwrap_or_default(),
                ));
            });
        assert!(wait_until(WAIT, || value.borrow().is_some()), "{source}");
        value.take().unwrap()
    }

    fn encoded(url: &str) -> String {
        url::form_urlencoded::byte_serialize(url.as_bytes()).collect()
    }

    #[gtk4::test]
    fn the_new_tab_grid_is_arranged_kept_in_the_profile_and_can_be_another_page() {
        let server = Server::start(|head| {
            let path = head.split(' ').nth(1).unwrap_or("/");
            page(&format!("Page {path}"), &[], "<p>text</p>")
        });
        let a = format!("{}/a", server.base);
        let b = format!("http://localhost:{}/b", server.port());
        let f = Fixture::new();
        f.load(&a, "Page /a");
        f.load(&b, "Page /b");
        f.browser.command("new_tab");
        assert_eq!(f.active().uri(), HOME_URI);
        let (sites, customized) = f.browser.new_tab_sites();
        assert_eq!(
            sites
                .iter()
                .map(|site| site.url.as_str())
                .collect::<Vec<_>>(),
            [b.as_str(), a.as_str()]
        );
        assert!(!customized);
        // The page shows them, centered in a grid, with their actions.
        assert!(wait_until(WAIT, || script(
            &f,
            "document.querySelectorAll('.tile[data-url]').length"
        ) == "2"));

        // Only the New Tab page may change its sites.
        let remove = format!("bitter://newtab/remove?url={}", encoded(&a));
        assert_eq!(f.browser.handle_new_tab_action(&b, &remove), None);
        assert_eq!(
            f.browser.handle_new_tab_action("bitter://history", &remove),
            None
        );
        assert_eq!(
            f.browser.handle_new_tab_action(HOME_URI, &remove),
            Some(true)
        );
        let (sites, customized) = f.browser.new_tab_sites();
        assert_eq!(sites.len(), 1);
        assert!(!customized, "a removed site is only hidden");
        f.browser.refresh_new_tab_pages();
        assert!(wait_until(WAIT, || script(
            &f,
            "document.querySelectorAll('.tile[data-url]').length"
        ) == "1"));

        // A site of the grid shows its icon once the browser knows it.
        f.browser.favicons.borrow_mut().insert(
            b.clone(),
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==".into(),
        );
        f.browser.show_favicons(&f.active().view().unwrap());
        assert!(wait_until(WAIT, || script(
            &f,
            "document.querySelectorAll('.avatar.has-icon img').length"
        ) == "1"));

        // Kept in the profile.
        let (saved, error) = NewTabPage::open(f.vault.store("new-tab.json"));
        assert!(error.is_none());
        assert_eq!(
            saved
                .sites(&[Site {
                    url: a.clone(),
                    title: String::new()
                }])
                .len(),
            0
        );

        // Another start page: new tabs open it, private ones do not.
        f.browser
            .set_start_page(StartPage::Address(a.clone()))
            .unwrap();
        f.browser.command("new_tab");
        assert!(wait_until(WAIT, || f.active().title() == "Page /a"));
        assert_eq!(f.active().uri(), a);
        f.browser.command("new_private_tab");
        assert_eq!(f.active().uri(), HOME_URI);
        f.browser.command("close_tab");
        f.browser.set_start_page(StartPage::Builtin).unwrap();
        f.browser.command("new_tab");
        assert_eq!(f.active().uri(), HOME_URI);
    }

    #[gtk4::test]
    fn changed_shortcuts_are_applied_kept_in_the_profile_and_restored() {
        let f = Fixture::new();
        let app = f.window.window.application().unwrap();
        let hooks = ShortcutHooks(Rc::downgrade(&f.browser));
        assert_eq!(app.accels_for_action("win.new_tab"), ["<Control>t"]);
        hooks
            .set("new_tab", vec!["<Control><Alt>t".into()])
            .unwrap();
        f.browser.shortcuts_changed();
        assert_eq!(app.accels_for_action("win.new_tab"), ["<Control><Alt>t"]);
        assert_eq!(commands::shortcut_of("new_tab"), "Ctrl+Alt+T");
        assert_eq!(
            f.browser.sidebar.new_tab_button().tooltip_text().as_deref(),
            Some("New Tab (Ctrl+Alt+T)")
        );
        let (saved, _) = KeyBindings::open(f.vault.store("shortcuts.json"));
        assert_eq!(
            saved.get("new_tab"),
            Some(&["<Control><Alt>t".to_owned()][..])
        );

        hooks.reset_all().unwrap();
        f.browser.shortcuts_changed();
        assert_eq!(app.accels_for_action("win.new_tab"), ["<Control>t"]);
        assert_eq!(commands::shortcut_of("new_tab"), "Ctrl+T");
    }

    #[test]
    fn new_tab_links_are_parsed_and_others_refused() {
        let encoded: String =
            url::form_urlencoded::byte_serialize("https://a.test/?x=1&y=2".as_bytes()).collect();
        assert_eq!(
            new_tab_action(&format!("bitter://newtab/remove?url={encoded}")),
            Some(NewTabAction::Remove("https://a.test/?x=1&y=2".into()))
        );
        assert_eq!(
            new_tab_action(&format!("bitter://newtab/move?url={encoded}&to=3")),
            Some(NewTabAction::Move("https://a.test/?x=1&y=2".into(), 3))
        );
        assert_eq!(
            new_tab_action("bitter://newtab/add"),
            Some(NewTabAction::Add)
        );
        assert_eq!(
            new_tab_action("bitter://newtab/reset"),
            Some(NewTabAction::Reset)
        );
        assert_eq!(
            new_tab_action("bitter://newtab/settings"),
            Some(NewTabAction::Settings)
        );
        for refused in [
            "bitter://newtab",
            "bitter://newtab/move?url=x&to=first",
            "bitter://newtab/remove",
            "bitter://history/remove?url=x",
            "https://newtab/add",
        ] {
            assert_eq!(new_tab_action(refused), None, "{refused}");
        }
    }

    #[test]
    fn typed_site_addresses_become_web_addresses() {
        assert_eq!(
            site_address("github.com").as_deref(),
            Some("https://github.com/")
        );
        assert_eq!(
            site_address(" http://localhost:8080/app ").as_deref(),
            Some("http://localhost:8080/app")
        );
        assert_eq!(
            site_address("192.168.0.1").as_deref(),
            Some("https://192.168.0.1/")
        );
        for refused in [
            "",
            "rust book",
            "news",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "bitter://history",
        ] {
            assert_eq!(site_address(refused), None, "{refused}");
        }
    }
}
