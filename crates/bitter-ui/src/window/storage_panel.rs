//! The Storage panel of Bitter DevTools (DEV-06). Cookies come from the
//! engine's cookie store of the tab's network session, so `HttpOnly`
//! cookies show too. Local and session storage are read and changed by
//! `inspect.js` in an isolated script world, which keeps nothing between
//! calls. *Clear Site Data* removes what the preferences' *Cookies and site
//! data* removes, for the tab's site only.
use super::hooks::{SITE_DATA, covers};
use super::panels::{
    INSPECTION_WORLD, answer, empty_action, empty_state, icon_button, inspection, scrolling,
    toolbar,
};
use super::*;
use serde_json::json;
use webkit6::soup;

/// The most entries of one storage area the panel reads, and the longest
/// value, in characters.
const LIMIT: usize = 10_000;
const CLIP: usize = 1 << 20;
/// The characters of a value a cell and its tooltip show.
const CELL_CHARS: usize = 256;
const TOOLTIP_CHARS: usize = 2048;

/// The storage areas, in the order of the panel's buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Area {
    Cookies,
    Local,
    Session,
}

const AREAS: [(Area, &str); 3] = [
    (Area::Cookies, "Cookies"),
    (Area::Local, "Local storage"),
    (Area::Session, "Session storage"),
];

impl Area {
    fn script_name(self) -> &'static str {
        match self {
            Area::Cookies => "cookies",
            Area::Local => "local",
            Area::Session => "session",
        }
    }

    fn nothing_stored(self) -> &'static str {
        match self {
            Area::Cookies => "This site has no cookies.",
            Area::Local => "This site has no local storage.",
            Area::Session => "This tab has no session storage for this site.",
        }
    }
}

/// A cookie as the list shows it, with the engine's cookie to change it.
#[derive(Clone)]
struct CookieFacts {
    domain: String,
    path: String,
    expires: Option<glib::DateTime>,
    http_only: bool,
    secure: bool,
    same_site: &'static str,
    cookie: soup::Cookie,
}

/// A row of the list: a cookie, or an entry of local or session storage.
#[derive(Clone)]
struct Entry {
    name: String,
    value: String,
    cookie: Option<CookieFacts>,
}

/// The columns of the list; the ones after `Value` are the cookies' own.
const COLUMNS: [&str; 8] = [
    "Name", "Value", "Domain", "Path", "Expires", "HttpOnly", "Secure", "SameSite",
];

fn yes_no(flag: bool) -> String {
    crate::i18n::tr(if flag { "Yes" } else { "No" }).to_owned()
}

fn cell_text(column: usize, entry: &Entry) -> String {
    let Some(cookie) = entry.cookie.as_ref() else {
        return match column {
            0 => entry.name.clone(),
            1 => entry.value.clone(),
            _ => String::new(),
        };
    };
    match column {
        0 => entry.name.clone(),
        1 => entry.value.clone(),
        2 => cookie.domain.clone(),
        3 => cookie.path.clone(),
        4 => expiry_text(cookie.expires.as_ref()),
        5 => yes_no(cookie.http_only),
        6 => yes_no(cookie.secure),
        _ => cookie.same_site.to_owned(),
    }
}

/// The first `limit` characters of the first line of `text`.
fn shorten(text: &str, limit: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    match line.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None if line.len() < text.len() => format!("{line}…"),
        None => line.to_owned(),
    }
}

/// A cookie's expiry in local time, as the panel shows and reads it.
fn expiry_text(expires: Option<&glib::DateTime>) -> String {
    expires
        .and_then(|time| time.to_local().ok())
        .and_then(|time| time.format("%Y-%m-%d %H:%M:%S").ok())
        .map_or_else(|| crate::i18n::tr("Session").to_owned(), String::from)
}

/// Reads an expiry typed in the panel: `YYYY-MM-DD`, with `HH:MM` or
/// `HH:MM:SS` after a space or a `T`, in local time. Empty or *Session*
/// makes a session cookie.
fn parse_expiry(text: &str) -> Result<Option<glib::DateTime>, ()> {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("session") {
        return Ok(None);
    }
    let (date, time) = text.split_once([' ', 'T']).unwrap_or((text, "00:00"));
    let numbers = |part: &str, separator: char| {
        part.trim()
            .split(separator)
            .map(|number| number.parse::<i32>().map_err(|_| ()))
            .collect::<Result<Vec<_>, ()>>()
    };
    let [year, month, day] = numbers(date, '-')?[..] else {
        return Err(());
    };
    let (hour, minute, second) = match numbers(time, ':')?[..] {
        [hour, minute] => (hour, minute, 0),
        [hour, minute, second] => (hour, minute, second),
        _ => return Err(()),
    };
    glib::DateTime::from_local(year, month, day, hour, minute, f64::from(second))
        .map(Some)
        .map_err(|_| ())
}

fn same_site(policy: soup::SameSitePolicy) -> &'static str {
    match policy {
        soup::SameSitePolicy::Lax => "Lax",
        soup::SameSitePolicy::Strict => "Strict",
        _ => "None",
    }
}

/// The row of a cookie the site at `host` gets, if it gets it.
fn cookie_entry(mut cookie: soup::Cookie, host: &str) -> Option<Entry> {
    let domain = cookie.domain()?.to_string();
    if !covers(&domain, host) {
        return None;
    }
    Some(Entry {
        name: cookie.name().map(String::from).unwrap_or_default(),
        value: cookie.value().map(String::from).unwrap_or_default(),
        cookie: Some(CookieFacts {
            domain,
            path: cookie.path().map(String::from).unwrap_or_default(),
            expires: cookie.expires(),
            http_only: cookie.is_http_only(),
            secure: cookie.is_secure(),
            same_site: same_site(cookie.same_site_policy()),
            cookie,
        }),
    })
}

/// The entries in `inspect.js`'s answer for local or session storage.
fn storage_entries(reply: &str) -> Result<Vec<Entry>, String> {
    let reply = answer(reply)?;
    Ok(reply["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|pair| {
            Some(Entry {
                name: pair.get(0)?.as_str()?.to_owned(),
                value: pair.get(1)?.as_str().unwrap_or_default().to_owned(),
                cookie: None,
            })
        })
        .collect())
}

/// The panel's widgets and what it reads now.
struct StoragePanel {
    offline_refresh: gtk4::Button,
    web: glib::WeakRef<webkit6::WebView>,
    page: gtk4::Box,
    areas: [gtk4::ToggleButton; AREAS.len()],
    name: gtk4::Entry,
    value: gtk4::Entry,
    expiry: gtk4::Entry,
    store: gio::ListStore,
    selection: gtk4::SingleSelection,
    columns: Vec<gtk4::ColumnViewColumn>,
    content: gtk4::Stack,
    empty: adw::StatusPage,
    failed: adw::StatusPage,
    /// Each read or change counts up; an answer to an older one is
    /// dropped.
    generation: Cell<u64>,
}

impl StoragePanel {
    fn area(&self) -> Area {
        self.areas
            .iter()
            .zip(AREAS)
            .find(|(button, _)| button.is_active())
            .map_or(Area::Cookies, |(_, (area, _))| area)
    }

    /// Says on each area's button how much it holds, so an empty list
    /// does not hide what the site keeps elsewhere.
    fn count(self: &Rc<Self>) {
        let Some(web) = self.web.upgrade() else {
            return;
        };
        let uri = web.uri();
        let weak = Rc::downgrade(self);
        let same = move || {
            weak.upgrade()
                .filter(|panel| panel.web.upgrade().and_then(|web| web.uri()) == uri)
        };
        let label = |button: &gtk4::ToggleButton, (_, name): (Area, &str), count: u64| {
            button.set_label(&format!("{} ({count})", crate::i18n::tr(name)));
        };
        let check = same.clone();
        web.evaluate_javascript(
            "JSON.stringify([localStorage.length, sessionStorage.length])",
            Some(INSPECTION_WORLD),
            None,
            gio::Cancellable::NONE,
            move |reply| {
                let counts = reply
                    .ok()
                    .and_then(|value| serde_json::from_str::<[u64; 2]>(&value.to_str()).ok());
                if let (Some(panel), Some([local, session])) = (check(), counts) {
                    label(&panel.areas[1], AREAS[1], local);
                    label(&panel.areas[2], AREAS[2], session);
                }
            },
        );
        let (Some(host), Some(manager)) = (
            self.host(),
            self.session().and_then(|session| session.cookie_manager()),
        ) else {
            return;
        };
        manager.all_cookies(gio::Cancellable::NONE, move |result| {
            if let (Some(panel), Ok(cookies)) = (same(), result) {
                let count = cookies
                    .into_iter()
                    .filter(|cookie| {
                        cookie
                            .clone()
                            .domain()
                            .is_some_and(|domain| covers(&domain, &host))
                    })
                    .count();
                label(&panel.areas[0], AREAS[0], count as u64);
            }
        });
    }

    /// The host of the tab's page, if it shows a web page.
    fn host(&self) -> Option<String> {
        let uri = self.web.upgrade()?.uri()?;
        let address = url::Url::parse(&uri).ok()?;
        Some(address.host_str()?.to_ascii_lowercase())
    }

    fn session(&self) -> Option<webkit6::NetworkSession> {
        self.web.upgrade()?.network_session()
    }

    /// Starts a read or a change; the returned check says whether its
    /// answer is still the one to show.
    fn start(self: &Rc<Self>) -> impl Fn() -> Option<Rc<Self>> + 'static {
        let current = self.generation.get() + 1;
        self.generation.set(current);
        let uri = self.web.upgrade().and_then(|web| web.uri());
        let weak = Rc::downgrade(self);
        move || {
            weak.upgrade().filter(|panel| {
                panel.generation.get() == current
                    && panel.web.upgrade().and_then(|web| web.uri()) == uri
            })
        }
    }

    /// Shows what was read, or why it could not be read.
    fn show(&self, result: Result<Vec<Entry>, String>) {
        let entries = match result {
            Ok(entries) => entries,
            Err(error) => {
                self.failed
                    .set_description(Some(&glib::markup_escape_text(&error)));
                self.content.set_visible_child_name("failed");
                return;
            }
        };
        let selected = self
            .selection
            .selected_item()
            .and_downcast::<glib::BoxedAnyObject>()
            .map(|item| item.borrow::<Entry>().name.clone());
        let position = selected.and_then(|name| entries.iter().position(|e| e.name == name));
        let empty = entries.is_empty();
        let items: Vec<glib::BoxedAnyObject> =
            entries.into_iter().map(glib::BoxedAnyObject::new).collect();
        self.store.splice(0, self.store.n_items(), &items);
        if let Some(position) = position {
            self.selection.set_selected(position as u32);
        }
        self.empty
            .set_description(Some(crate::i18n::tr(self.area().nothing_stored())));
        self.content
            .set_visible_child_name(if empty { "empty" } else { "list" });
    }

    /// Reads the area shown.
    fn read(self: &Rc<Self>) {
        self.count();
        match self.area() {
            Area::Cookies => self.read_cookies(),
            area => self.run_script(area, "read"),
        }
    }

    fn read_cookies(self: &Rc<Self>) {
        let check = self.start();
        let Some(host) = self.host() else {
            self.show(Ok(Vec::new()));
            return;
        };
        let Some(manager) = self.session().and_then(|session| session.cookie_manager()) else {
            self.show(Err(crate::i18n::tr("This tab keeps no cookies.").to_owned()));
            return;
        };
        manager.all_cookies(gio::Cancellable::NONE, move |result| {
            let Some(panel) = check() else {
                return;
            };
            panel.show(
                result
                    .map(|cookies| {
                        let mut rows: Vec<Entry> = cookies
                            .into_iter()
                            .filter_map(|cookie| cookie_entry(cookie, &host))
                            .collect();
                        rows.sort_by(|a, b| a.name.cmp(&b.name));
                        rows
                    })
                    .map_err(|error| error.message().to_owned()),
            );
        });
    }

    /// Runs `inspect.js` on local or session storage in the isolated
    /// world, and shows every entry after the change.
    fn run_script(self: &Rc<Self>, area: Area, action: &str) {
        let check = self.start();
        let Some(web) = self.web.upgrade() else {
            return;
        };
        let changed = action != "read";
        let args = json!({
            "panel": "Storage",
            "area": area.script_name(),
            "action": action,
            "key": self.name.text().as_str(),
            "value": self.value.text().as_str(),
            "limit": LIMIT,
            "clip": CLIP,
            "list": true,
        });
        let script = inspection(&args, "");
        web.evaluate_javascript(
            &script,
            Some(INSPECTION_WORLD),
            None,
            gio::Cancellable::NONE,
            move |reply| {
                let Some(panel) = check() else {
                    return;
                };
                panel.show(
                    reply
                        .map_err(|error| error.message().to_owned())
                        .and_then(|value| storage_entries(&value.to_str())),
                );
                if changed {
                    panel.count();
                }
            },
        );
    }

    /// The cookie of the row named as the name field says: the selected
    /// row first.
    fn cookie_named(&self, name: &str) -> Option<soup::Cookie> {
        let selected = self
            .selection
            .selected_item()
            .and_downcast::<glib::BoxedAnyObject>();
        let rows = (0..self.store.n_items()).filter_map(|index| {
            self.store
                .item(index)
                .and_downcast::<glib::BoxedAnyObject>()
        });
        selected.into_iter().chain(rows).find_map(|item| {
            let entry = item.borrow::<Entry>();
            (entry.name == name)
                .then(|| entry.cookie.as_ref().map(|facts| facts.cookie.clone()))
                .flatten()
        })
    }

    /// Reads again after a change to the cookie store, or shows its error.
    fn after_change(self: &Rc<Self>) -> impl FnOnce(Result<(), glib::Error>) + 'static {
        let weak = Rc::downgrade(self);
        move |result| {
            let Some(panel) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(()) => panel.read(),
                Err(error) => panel.show(Err(error.message().to_owned())),
            }
        }
    }

    /// Stores the name and value fields: a new entry, or a new value and
    /// expiry of the entry with that name.
    fn save(self: &Rc<Self>) {
        let name = self.name.text().to_string();
        if name.is_empty() {
            self.name.add_css_class("error");
            return;
        }
        self.name.remove_css_class("error");
        let area = self.area();
        if area != Area::Cookies {
            self.run_script(area, "set");
            return;
        }
        let Ok(expires) = parse_expiry(&self.expiry.text()) else {
            self.expiry.add_css_class("error");
            return;
        };
        self.expiry.remove_css_class("error");
        let (Some(host), Some(manager)) = (
            self.host(),
            self.session().and_then(|session| session.cookie_manager()),
        ) else {
            return;
        };
        let mut cookie = self
            .cookie_named(&name)
            .unwrap_or_else(|| soup::Cookie::new(&name, "", &host, "/", -1));
        cookie.set_value(&self.value.text());
        match expires {
            Some(time) => cookie.set_expires(&time),
            None => cookie.set_max_age(-1),
        }
        manager.add_cookie(&cookie, gio::Cancellable::NONE, self.after_change());
    }

    /// Removes the entry the name field names.
    fn remove(self: &Rc<Self>) {
        let name = self.name.text().to_string();
        let area = self.area();
        if area != Area::Cookies {
            if !name.is_empty() {
                self.run_script(area, "remove");
            }
            return;
        }
        let (Some(cookie), Some(manager)) = (
            self.cookie_named(&name),
            self.session().and_then(|session| session.cookie_manager()),
        ) else {
            return;
        };
        manager.delete_cookie(&cookie, gio::Cancellable::NONE, self.after_change());
    }

    /// Removes every entry of the area shown.
    fn clear(self: &Rc<Self>) {
        let area = self.area();
        if area != Area::Cookies {
            self.run_script(area, "clear");
            return;
        }
        let Some(manager) = self.session().and_then(|session| session.cookie_manager()) else {
            return;
        };
        let cookies: Vec<soup::Cookie> = (0..self.store.n_items())
            .filter_map(|index| {
                self.store
                    .item(index)
                    .and_downcast::<glib::BoxedAnyObject>()
            })
            .filter_map(|item| {
                item.borrow::<Entry>()
                    .cookie
                    .as_ref()
                    .map(|f| f.cookie.clone())
            })
            .collect();
        if cookies.is_empty() {
            return;
        }
        // Read again once the last cookie is gone; the first error shows.
        let left = Rc::new(Cell::new(cookies.len()));
        let failure = Rc::new(RefCell::new(None::<glib::Error>));
        for cookie in cookies {
            let (left, failure, weak) = (left.clone(), failure.clone(), Rc::downgrade(self));
            manager.delete_cookie(&cookie, gio::Cancellable::NONE, move |result| {
                if let Err(error) = result {
                    failure.borrow_mut().get_or_insert(error);
                }
                left.set(left.get() - 1);
                if left.get() == 0
                    && let Some(panel) = weak.upgrade()
                {
                    match failure.take() {
                        Some(error) => panel.show(Err(error.message().to_owned())),
                        None => panel.read(),
                    }
                }
            });
        }
    }

    /// Asks before clearing the data of the tab's site.
    fn confirm_clear_site_data(self: &Rc<Self>) {
        let Some(host) = self.host() else {
            return;
        };
        let alert = adw::AlertDialog::builder()
            .heading(crate::i18n::tr("Clear Site Data?"))
            .body(crate::i18n::tr("Removes the cookies, local and session storage, databases and other data that {host} keeps in this profile. This signs you out of the site.").replace("{host}",&host))
            .build();
        alert.add_response("cancel", crate::i18n::tr("Cancel"));
        alert.add_response("clear", crate::i18n::tr("Clear Site Data"));
        alert.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some("cancel"));
        alert.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        alert.connect_response(Some("clear"), move |_, _| {
            if let Some(panel) = weak.upgrade() {
                panel.clear_site_data(host.clone());
            }
        });
        alert.present(Some(&self.page));
    }

    /// Removes the cookies and the site data of `host`, and of the domains
    /// above it that hold its cookies, as the preferences do for the sites
    /// visited in a time range.
    fn clear_site_data(self: &Rc<Self>, host: String) {
        let Some(manager) = self
            .session()
            .and_then(|session| session.website_data_manager())
        else {
            self.show(Err(
                crate::i18n::tr("This tab keeps no site data.").to_owned()
            ));
            return;
        };
        let types = SITE_DATA | webkit6::WebsiteDataTypes::COOKIES;
        let weak = Rc::downgrade(self);
        let remover = manager.clone();
        manager.fetch(types, gio::Cancellable::NONE, move |result| {
            let sites = match result {
                Ok(sites) => sites,
                Err(error) => {
                    if let Some(panel) = weak.upgrade() {
                        panel.show(Err(error.message().to_owned()));
                    }
                    return;
                }
            };
            let matching: Vec<&webkit6::WebsiteData> = sites
                .iter()
                .filter(|site| site.name().is_some_and(|name| covers(&name, &host)))
                .collect();
            if matching.is_empty() {
                if let Some(panel) = weak.upgrade() {
                    panel.read();
                }
                return;
            }
            // WebKit calls back on this thread; the guard only satisfies
            // `Send`.
            let after = glib::thread_guard::ThreadGuard::new(weak);
            remover.remove(types, &matching, gio::Cancellable::NONE, move |result| {
                let Some(panel) = after.into_inner().upgrade() else {
                    return;
                };
                match result {
                    Ok(()) => {
                        tracing::info!("Site data cleared");
                        panel.read();
                        panel.offline_refresh.emit_clicked();
                    }
                    Err(error) => panel.show(Err(error.message().to_owned())),
                }
            });
        });
    }

    /// Shows the columns and fields of the area chosen, and reads it.
    fn area_changed(self: &Rc<Self>) {
        let cookies = self.area() == Area::Cookies;
        for (index, column) in self.columns.iter().enumerate() {
            if index == 0 {
                column.set_title(Some(crate::i18n::tr(if cookies { "Name" } else { "Key" })));
            } else if index > 1 {
                column.set_visible(cookies);
            }
        }
        self.name
            .set_placeholder_text(Some(crate::i18n::tr(if cookies { "Name" } else { "Key" })));
        self.expiry.set_visible(cookies);
        self.selection.set_selected(gtk4::INVALID_LIST_POSITION);
        for field in [&self.name, &self.value, &self.expiry] {
            field.set_text("");
            field.remove_css_class("error");
        }
        self.store.remove_all();
        self.read();
    }
}

/// A text field of the panel, named for tests and screen readers.
fn field(name: &str, placeholder: &str, label: &str) -> gtk4::Entry {
    let entry = gtk4::Entry::builder()
        .placeholder_text(crate::i18n::tr(placeholder))
        .hexpand(true)
        .build();
    entry.set_width_chars(6);
    entry.set_widget_name(name);
    entry.add_css_class("monospace");
    entry.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(label))]);
    entry
}

/// The list: one column view for cookies and storage, where the cookies'
/// own columns hide for storage.
fn table(selection: &gtk4::SingleSelection) -> (gtk4::ColumnView, Vec<gtk4::ColumnViewColumn>) {
    let view = gtk4::ColumnView::builder()
        .model(selection)
        .show_column_separators(false)
        .build();
    view.add_css_class("data-table");
    view.add_css_class("devtools-list");
    view.set_widget_name("storage-list");
    let mut columns = Vec::new();
    for (index, title) in COLUMNS.iter().enumerate() {
        let factory = gtk4::SignalListItemFactory::new();
        factory.connect_setup(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let label = gtk4::Label::builder()
                .xalign(0.0)
                .single_line_mode(true)
                .ellipsize(if index == 2 {
                    gtk4::pango::EllipsizeMode::Middle
                } else {
                    gtk4::pango::EllipsizeMode::End
                })
                .build();
            label.add_css_class(if index < 4 { "monospace" } else { "caption" });
            item.set_child(Some(&label));
        });
        factory.connect_bind(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let (Some(label), Some(entry)) = (
                item.child().and_downcast::<gtk4::Label>(),
                item.item().and_downcast::<glib::BoxedAnyObject>(),
            ) else {
                return;
            };
            let text = cell_text(index, &entry.borrow::<Entry>());
            label.set_text(&shorten(&text, CELL_CHARS));
            label.set_tooltip_text(
                (index < 2 && !text.is_empty())
                    .then(|| match text.char_indices().nth(TOOLTIP_CHARS) {
                        Some((end, _)) => format!("{}…", &text[..end]),
                        None => text.clone(),
                    })
                    .as_deref(),
            );
        });
        let column = gtk4::ColumnViewColumn::builder()
            .title(crate::i18n::tr(title))
            .factory(&factory)
            .resizable(true)
            .expand(index == 1)
            .build();
        view.append_column(&column);
        columns.push(column);
    }
    (view, columns)
}

/// The panel's page and the parts the IndexedDB browser shares or takes
/// the place of.
pub(super) struct StoragePage {
    pub page: gtk4::Box,
    /// The one row of controls: the areas, then the tools of the area.
    pub bar: gtk4::Box,
    /// The buttons of the areas, one group.
    pub areas: gtk4::Box,
    /// What belongs to cookies, local and session storage only.
    pub own: Vec<gtk4::Widget>,
}

/// Builds the Storage panel of a tab.
pub(super) fn storage_panel(view: &Rc<TabView>) -> StoragePage {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let bar = toolbar();
    let group = gtk4::Box::builder()
        .spacing(2)
        .accessible_role(gtk4::AccessibleRole::Group)
        .build();
    group.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
        "Storage area",
    ))]);
    let areas = AREAS.map(|(area, label)| {
        let button = gtk4::ToggleButton::with_label(crate::i18n::tr(label));
        button.add_css_class("flat");
        button.set_widget_name(&format!("storage-area-{}", area.script_name()));
        group.append(&button);
        button
    });
    for button in &areas[1..] {
        button.set_group(Some(&areas[0]));
    }
    areas[0].set_active(true);
    bar.append(&group);
    bar.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    let refresh = icon_button("view-refresh-symbolic", "Refresh");
    refresh.set_widget_name("storage-refresh");
    bar.append(&refresh);
    let clear = icon_button("edit-clear-all-symbolic", "Clear All");
    clear.set_widget_name("storage-clear");
    bar.append(&clear);
    bar.append(&gtk4::Box::builder().hexpand(true).build());
    let clear_site = gtk4::Button::with_label(crate::i18n::tr("Clear Site Data…"));
    clear_site.add_css_class("flat");
    clear_site.set_widget_name("storage-clear-site");
    bar.append(&clear_site);

    let editor = toolbar();
    let name = field("storage-name", "Name", "Name or key");
    let value = field("storage-value", "Value", "Value");
    let expiry = field("storage-expiry", "YYYY-MM-DD HH:MM", "Expires");
    expiry.set_tooltip_text(Some(crate::i18n::tr(
        "Expires in local time. Leave empty for a session cookie.",
    )));
    let save = gtk4::Button::with_label(crate::i18n::tr("Save"));
    save.set_widget_name("storage-save");
    let remove = icon_button("user-trash-symbolic", "Remove");
    remove.set_widget_name("storage-remove");
    for widget in [
        name.upcast_ref::<gtk4::Widget>(),
        value.upcast_ref(),
        expiry.upcast_ref(),
        save.upcast_ref(),
        remove.upcast_ref(),
    ] {
        editor.append(widget);
    }

    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let selection = gtk4::SingleSelection::builder()
        .model(&store)
        .autoselect(false)
        .can_unselect(true)
        .build();
    let (list, columns) = table(&selection);
    let content = gtk4::Stack::new();
    content.set_widget_name("storage-content");
    content.add_named(
        &gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .child(&list)
            .build(),
        Some("list"),
    );
    let empty = empty_state("drive-harddisk-symbolic", "Nothing stored", "");
    content.add_named(&empty, Some("empty"));
    let failed = empty_state("dialog-warning-symbolic", "Storage not read", "");
    content.add_named(&failed, Some("failed"));
    let retry = empty_action(&failed, "Try Again");
    let strip = scrolling(&bar);
    page.append(&strip);
    page.append(&content);
    let editor = scrolling(&editor);
    editor.add_css_class("devtools-footer");
    page.append(&editor);
    let parts = StoragePage {
        page: page.clone(),
        bar,
        areas: group,
        own: vec![
            refresh.clone().upcast(),
            clear.clone().upcast(),
            content.clone().upcast(),
            editor.upcast(),
        ],
    };

    let panel = Rc::new(StoragePanel {
        offline_refresh: super::panels::offline::install(view, &parts, &strip.hadjustment()),
        web: view.web.downgrade(),
        page: page.clone(),
        areas: areas.clone(),
        name: name.clone(),
        value: value.clone(),
        expiry: expiry.clone(),
        store,
        selection: selection.clone(),
        columns,
        content,
        empty,
        failed,
        generation: Cell::new(0),
    });

    // Choosing a row puts it in the fields, to change it.
    let fields = Rc::downgrade(&panel);
    selection.connect_selected_item_notify(move |selection| {
        let (Some(panel), Some(item)) = (
            fields.upgrade(),
            selection
                .selected_item()
                .and_downcast::<glib::BoxedAnyObject>(),
        ) else {
            return;
        };
        let entry = item.borrow::<Entry>();
        panel.name.set_text(&entry.name);
        panel.value.set_text(&entry.value);
        panel.expiry.set_text(
            &entry
                .cookie
                .as_ref()
                .map(|facts| expiry_text(facts.expires.as_ref()))
                .unwrap_or_default(),
        );
    });
    let act = |button: &gtk4::Button, run: fn(&Rc<StoragePanel>)| {
        let weak = Rc::downgrade(&panel);
        button.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                run(&panel);
            }
        });
    };
    act(&refresh, StoragePanel::read);
    act(&retry, StoragePanel::read);
    act(&clear, StoragePanel::clear);
    act(&clear_site, StoragePanel::confirm_clear_site_data);
    act(&save, StoragePanel::save);
    act(&remove, StoragePanel::remove);
    for entry in [&name, &value, &expiry] {
        let weak = Rc::downgrade(&panel);
        entry.connect_activate(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.save();
            }
        });
    }
    for button in &areas {
        let weak = Rc::downgrade(&panel);
        button.connect_toggled(move |button| {
            if button.is_active()
                && let Some(panel) = weak.upgrade()
            {
                panel.area_changed();
            }
        });
    }
    panel.area_changed();
    let weak = Rc::downgrade(&panel);
    page.connect_map(move |_| {
        if let Some(panel) = weak.upgrade() {
            panel.read();
        }
    });

    // A new page: its storage is read again once it has loaded, so what
    // survives a reload shows.
    let weak = Rc::downgrade(&panel);
    let handler = view.web.connect_load_changed(move |_, event| {
        let Some(panel) = weak.upgrade() else {
            return;
        };
        match event {
            webkit6::LoadEvent::Started => {
                panel.generation.set(panel.generation.get() + 1);
            }
            webkit6::LoadEvent::Finished if panel.page.is_mapped() => panel.read(),
            _ => {}
        }
    });
    // The page holds the panel until it is destroyed.
    let keep = RefCell::new(Some(panel));
    let handler = Cell::new(Some(handler));
    let web = view.web.downgrade();
    page.connect_destroy(move |_| {
        keep.take();
        if let (Some(web), Some(id)) = (web.upgrade(), handler.take()) {
            web.disconnect(id);
        }
    });
    parts
}

#[cfg(test)]
mod tests {
    use super::super::browser_tests::{Fixture, WAIT, respond};
    use super::*;
    use crate::test_support::{Server, header, page, response, wait_until};

    /// The first widget below `widget` named `name`.
    fn named<T: IsA<gtk4::Widget>>(widget: &gtk4::Widget, name: &str) -> T {
        fn below(widget: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
            let mut child = widget.first_child();
            while let Some(current) = child {
                if current.widget_name() == name {
                    return Some(current);
                }
                if let Some(found) = below(&current, name) {
                    return Some(found);
                }
                child = current.next_sibling();
            }
            None
        }
        below(widget, name)
            .and_then(|found| found.downcast::<T>().ok())
            .unwrap_or_else(|| panic!("no {name}"))
    }

    /// Opens the Storage panel of the active tab, on `area`.
    fn open(f: &Fixture, area: Area) -> gtk4::Widget {
        let view = f.active().view().unwrap();
        f.browser.command("diagnostics");
        let stack = view.panels.borrow().as_ref().unwrap().stack.clone();
        stack.set_visible_child_name("storage");
        let page = stack.child_by_name("storage").unwrap();
        let button = format!("storage-area-{}", area.script_name());
        named::<gtk4::ToggleButton>(&page, &button).set_active(true);
        page
    }

    fn selection(page: &gtk4::Widget) -> gtk4::SingleSelection {
        named::<gtk4::ColumnView>(page, "storage-list")
            .model()
            .and_downcast()
            .unwrap()
    }

    /// The rows of the list, each as the text of its cells.
    fn rows(page: &gtk4::Widget) -> Vec<Vec<String>> {
        let model = selection(page);
        (0..model.n_items())
            .filter_map(|i| model.item(i).and_downcast::<glib::BoxedAnyObject>())
            .map(|item| {
                let entry = item.borrow::<Entry>();
                (0..COLUMNS.len()).map(|c| cell_text(c, &entry)).collect()
            })
            .collect()
    }

    fn row(page: &gtk4::Widget, name: &str) -> Option<Vec<String>> {
        rows(page).into_iter().find(|row| row[0] == name)
    }

    fn select(page: &gtk4::Widget, name: &str) {
        let position = rows(page).iter().position(|row| row[0] == name).unwrap();
        selection(page).set_selected(position as u32);
        assert_eq!(named::<gtk4::Entry>(page, "storage-name").text(), name);
    }

    /// Puts a value (and an expiry, for a cookie) in the fields and saves.
    fn save(page: &gtk4::Widget, name: &str, value: &str, expiry: &str) {
        named::<gtk4::Entry>(page, "storage-name").set_text(name);
        named::<gtk4::Entry>(page, "storage-value").set_text(value);
        named::<gtk4::Entry>(page, "storage-expiry").set_text(expiry);
        named::<gtk4::Button>(page, "storage-save").emit_clicked();
    }

    fn click(page: &gtk4::Widget, name: &str) {
        named::<gtk4::Button>(page, name).emit_clicked();
    }

    /// What a script in the page's own world gives back.
    fn js(f: &Fixture, script: &str) -> String {
        let web = f.active().view().unwrap().web.clone();
        let out = Rc::new(RefCell::new(None));
        let reply = out.clone();
        web.evaluate_javascript(script, None, None, gio::Cancellable::NONE, move |r| {
            reply.replace(Some(
                r.map(|v| v.to_str().to_string())
                    .unwrap_or_else(|e| format!("error: {e}")),
            ));
        });
        assert!(wait_until(WAIT, || out.borrow().is_some()));
        out.take().unwrap()
    }

    /// The names of the cookies in the tab's session whose domain is
    /// `host`.
    fn stored_cookies(f: &Fixture, host: &str) -> Vec<String> {
        let manager = f
            .active()
            .view()
            .unwrap()
            .web
            .network_session()
            .unwrap()
            .cookie_manager()
            .unwrap();
        let out = Rc::new(RefCell::new(None));
        let reply = out.clone();
        manager.all_cookies(gio::Cancellable::NONE, move |r| {
            reply.replace(Some(r.unwrap()));
        });
        assert!(wait_until(WAIT, || out.borrow().is_some()));
        let mut names: Vec<String> = out
            .take()
            .unwrap()
            .into_iter()
            .filter_map(|mut c| {
                (c.domain()?.as_str() == host).then(|| c.name().unwrap().to_string())
            })
            .collect();
        names.sort();
        names
    }

    fn reload(f: &Fixture, title: &str) {
        let tab = f.active();
        let web = tab.view().unwrap().web.clone();
        let loads = Rc::new(Cell::new(0));
        let count = loads.clone();
        let id = web.connect_load_changed(move |_, event| {
            if event == webkit6::LoadEvent::Finished {
                count.set(count.get() + 1);
            }
        });
        web.reload();
        assert!(wait_until(WAIT, || loads.get() > 0 && tab.title() == title));
        web.disconnect(id);
    }

    #[gtk4::test]
    fn cache_entries_and_workers_refresh_and_clear_only_for_this_site() {
        let f = Fixture::new();
        let server = Server::start(|head| {
            if head.starts_with("GET /worker.js ") {
                response(
                    "application/javascript",
                    &[],
                    "self.addEventListener('fetch', () => {});",
                )
            } else {
                page("Site", &[], "")
            }
        });
        let other = format!("http://localhost:{}/", server.port());
        let here = format!("{}/", server.base);
        for address in [&other, &here] {
            f.load(address, "Site");
            js(
                &f,
                r#"void (async () => {
                const c = await caches.open("assets");
                await c.put("/asset?secret=hidden", new Response("private body"));
                await navigator.serviceWorker.register("/worker.js");
                await navigator.serviceWorker.ready;
                document.title = "Ready";
            })()"#,
            );
            assert!(wait_until(WAIT, || f.active().title() == "Ready"));
        }
        let panel = open(&f, Area::Cookies);
        let toggle = named::<gtk4::ToggleButton>(&panel, "offline-toggle");
        toggle.set_active(true);
        let buffer = named::<gtk4::TextView>(&panel, "offline-records").buffer();
        let read = || buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
        let ready = || read().contains("/asset") && read().contains("/worker.js");
        assert!(wait_until(WAIT, ready), "{}", read());
        assert!(!read().contains("hidden") && !read().contains("private body"));
        screenshot("offline");
        let view = f.active().view().unwrap();
        f.browser.command("inspector_side");
        assert!(wait_until(WAIT, || view.dock.orientation()
            == gtk4::Orientation::Horizontal));
        view.dock.set_position(view.dock.width() - 460);
        let refresh = named::<gtk4::Button>(&panel, "offline-refresh");
        assert!(
            wait_until(WAIT, || {
                let Some(button) = refresh.compute_bounds(&panel) else {
                    return false;
                };
                let Some(label) = toggle.compute_bounds(&panel) else {
                    return false;
                };
                panel.width() > 0
                    && panel.width() <= 480
                    && label.x() >= 0.0
                    && button.x() + button.width() <= panel.width() as f32
            }),
            "active area and refresh should fit the side dock (width {}, label {:?}, refresh {:?})",
            panel.width(),
            toggle.compute_bounds(&panel),
            refresh.compute_bounds(&panel)
        );
        screenshot("offline-side");
        js(
            &f,
            r#"void caches.open("assets").then(c => c.put("/extra", new Response("")))
            .then(() => document.title = "Added")"#,
        );
        assert!(wait_until(WAIT, || f.active().title() == "Added"));
        click(&panel, "offline-refresh");
        assert!(wait_until(WAIT, || read().contains("/extra")));
        click(&panel, "storage-clear-site");
        let window = &f.window.window;
        assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
        let dialog = window
            .visible_dialog()
            .unwrap()
            .downcast::<adw::AlertDialog>()
            .unwrap();
        respond(&dialog, "clear");
        dialog.force_close();
        assert!(
            wait_until(WAIT, || read().matches("No records").count() == 2),
            "{}",
            read()
        );
        f.load(&other, "Site");
        assert!(wait_until(WAIT, ready), "{}", read());
        assert!(!read().contains("/extra"));
        f.load(&here, "Site");
        assert!(
            wait_until(WAIT, || read().matches("No records").count() == 2),
            "{}",
            read()
        );
        named::<gtk4::ToggleButton>(&panel, "indexed-toggle").set_active(true);
        assert!(!toggle.is_active());
        assert!(!named::<gtk4::Entry>(&panel, "storage-name").is_mapped());
        super::super::panels::close_panels(&f.active().view().unwrap());
    }

    fn screenshot(label: &str) {
        if let Ok(folder) = std::env::var("BITTER_PANEL_SHOTS") {
            // The browser's own style, as the application loads it.
            crate::style::load();
            for (scheme, style) in [
                ("light", adw::ColorScheme::ForceLight),
                ("dark", adw::ColorScheme::ForceDark),
            ] {
                adw::StyleManager::default().set_color_scheme(style);
                let _ = wait_until(Duration::from_millis(400), || false);
                assert!(
                    std::process::Command::new("import")
                        .args(["-window", "root", &format!("{folder}/{label}-{scheme}.png")])
                        .status()
                        .unwrap()
                        .success()
                );
            }
            adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        }
    }

    /// An empty list does not hide what the other areas hold.
    #[gtk4::test]
    fn each_storage_area_says_how_much_it_holds() {
        let f = Fixture::new();
        let site = Server::start(|_| {
            page(
                "Counts",
                &[],
                "<script>localStorage.a = 1; localStorage.b = 2; sessionStorage.c = 3</script>",
            )
        });
        f.load(&site.base, "Counts");
        let panel = open(&f, Area::Cookies);
        let label = |area: &str| {
            named::<gtk4::ToggleButton>(&panel, &format!("storage-area-{area}"))
                .label()
                .unwrap_or_default()
                .to_string()
        };
        assert!(wait_until(WAIT, || label("cookies") == "Cookies (0)"
            && label("local") == "Local storage (2)"
            && label("session") == "Session storage (1)"));
        open(&f, Area::Local);
        save(&panel, "new", "value", "");
        assert!(wait_until(WAIT, || label("local") == "Local storage (3)"));
        // IndexedDB takes the place of the list and of the fields.
        let fields = named::<gtk4::Entry>(&panel, "storage-name");
        let _ = wait_until(Duration::from_millis(200), || fields.is_mapped());
        named::<gtk4::ToggleButton>(&panel, "indexed-toggle").set_active(true);
        assert!(!fields.is_mapped());
        open(&f, Area::Session);
        assert!(wait_until(WAIT, || rows(&panel).len() == 1));
    }

    /// DEV-06.1: the site's cookies come from the engine's store, with
    /// `HttpOnly` ones and every flag; a value and an expiry changed in the
    /// panel reach the page and the next request; one is deleted, then all.
    #[gtk4::test]
    fn the_storage_panel_lists_edits_deletes_and_clears_the_sites_cookies() {
        let f = Fixture::new();
        f.window.window.set_size_request(1400, 900);
        let site = Server::start(|head| {
            if head.starts_with("GET /echo") {
                let cookies = header(head, "cookie").unwrap_or("none").to_owned();
                response("text/plain", &["Access-Control-Allow-Origin: *"], &cookies)
            } else if head.starts_with("GET / ") {
                page(
                    "Cookies",
                    &[
                        "Set-Cookie: hidden=secret; HttpOnly; SameSite=Strict; Path=/",
                        "Set-Cookie: shown=visible; Max-Age=3600; SameSite=Lax; Path=/",
                    ],
                    "<p>cookies</p>",
                )
            } else {
                response("text/plain", &[], "")
            }
        });
        f.load(&format!("{}/", site.base), "Cookies");
        // The page sees only the cookie scripts may read.
        assert_eq!(js(&f, "document.cookie"), "shown=visible");
        // A Secure cookie, as a site on HTTPS would set it.
        let view = f.active().view().unwrap();
        let manager = view
            .web
            .network_session()
            .unwrap()
            .cookie_manager()
            .unwrap();
        let mut secure = soup::Cookie::new("locked", "1", "127.0.0.1", "/", 3600);
        secure.set_secure(true);
        let added = Rc::new(Cell::new(false));
        let done = added.clone();
        manager.add_cookie(&secure, gio::Cancellable::NONE, move |r| {
            r.unwrap();
            done.set(true);
        });
        assert!(wait_until(WAIT, || added.get()));

        let page = open(&f, Area::Cookies);
        assert!(
            wait_until(WAIT, || rows(&page).len() == 3),
            "{:?}",
            rows(&page)
        );
        let hidden = row(&page, "hidden").unwrap();
        assert_eq!(
            hidden[1..],
            ["secret", "127.0.0.1", "/", "Session", "Yes", "No", "Strict"]
        );
        let shown = row(&page, "shown").unwrap();
        assert_eq!(shown[5..], ["No", "No", "Lax"]);
        assert_ne!(shown[4], "Session");
        assert_eq!(row(&page, "locked").unwrap()[6], "Yes");
        screenshot("storage-cookies");

        // A new value and expiry reach the page at once.
        select(&page, "shown");
        save(&page, "shown", "edited", "2031-02-03 04:05");
        assert!(wait_until(WAIT, || js(&f, "document.cookie") == "shown=edited"));
        assert!(wait_until(WAIT, || row(&page, "shown")
            .is_some_and(
                |r| r[1] == "edited" && r[4] == "2031-02-03 04:05:00"
            )));
        // An HttpOnly cookie's new value goes with the next request.
        select(&page, "hidden");
        save(&page, "hidden", "changed", "");
        assert!(wait_until(WAIT, || row(&page, "hidden")
            .is_some_and(|r| r[1] == "changed")));
        assert!(row(&page, "hidden").unwrap()[5] == "Yes");
        js(&f, "fetch('/echo?first'); 0");
        assert!(wait_until(WAIT, || site
            .requests_for("/echo?first")
            .first()
            .is_some_and(|head| header(head, "cookie").is_some_and(|c| c
                .contains("hidden=changed")
                && c.contains("shown=edited")))));
        // An expiry in the past ends a cookie.
        save(&page, "shown", "edited", "2001-01-01 00:00");
        assert!(wait_until(WAIT, || js(&f, "document.cookie").is_empty()));
        assert!(wait_until(WAIT, || row(&page, "shown").is_none()));
        // A new one is a session cookie of the page's host.
        save(&page, "added", "1", "");
        assert!(wait_until(WAIT, || js(&f, "document.cookie") == "added=1"));
        assert!(wait_until(WAIT, || row(&page, "added")
            .is_some_and(|r| r[2] == "127.0.0.1" && r[4] == "Session")));
        // Deleting one.
        select(&page, "hidden");
        click(&page, "storage-remove");
        assert!(wait_until(WAIT, || row(&page, "hidden").is_none()));
        assert_eq!(stored_cookies(&f, "127.0.0.1"), ["added", "locked"]);
        // And all of them.
        click(&page, "storage-clear");
        assert!(wait_until(WAIT, || rows(&page).is_empty()));
        assert!(stored_cookies(&f, "127.0.0.1").is_empty());
        let content = named::<gtk4::Stack>(&page, "storage-content");
        assert_eq!(content.visible_child_name().as_deref(), Some("empty"));
        js(&f, "fetch('/echo?second'); 0");
        assert!(wait_until(WAIT, || site
            .requests_for("/echo?second")
            .first()
            .is_some_and(|head| header(head, "cookie").is_none())));
        super::super::panels::close_panels(&view);
    }

    /// DEV-06.2: local and session storage changed in the panel change
    /// in the page at once and survive a reload, as the storage does.
    #[gtk4::test]
    fn local_and_session_storage_edits_show_in_the_page_and_survive_a_reload() {
        let f = Fixture::new();
        f.window.window.set_size_request(1400, 900);
        let site = Server::start(|_| page("Storage", &[], "<p>storage</p>"));
        f.load(&site.base, "Storage");
        js(
            &f,
            "localStorage.setItem('seed','1'); sessionStorage.setItem('kept','1'); 0",
        );
        let page = open(&f, Area::Local);
        assert!(wait_until(WAIT, || row(&page, "seed").is_some_and(|r| r[1] == "1")));
        let content = named::<gtk4::Stack>(&page, "storage-content");
        assert_eq!(content.visible_child_name().as_deref(), Some("list"));
        save(&page, "fresh", "made", "");
        assert!(wait_until(WAIT, || row(&page, "fresh").is_some()));
        assert_eq!(js(&f, "localStorage.getItem('fresh')"), "made");
        select(&page, "seed");
        save(&page, "seed", "changed", "");
        assert!(wait_until(WAIT, || js(&f, "localStorage.getItem('seed')") == "changed"));
        screenshot("storage-local");
        reload(&f, "Storage");
        assert!(wait_until(WAIT, || row(&page, "fresh").is_some()
            && row(&page, "seed").is_some_and(|r| r[1] == "changed")));
        assert_eq!(js(&f, "localStorage.getItem('fresh')"), "made");
        select(&page, "seed");
        click(&page, "storage-remove");
        assert!(wait_until(WAIT, || row(&page, "seed").is_none()));
        assert_eq!(js(&f, "String(localStorage.getItem('seed'))"), "null");
        click(&page, "storage-clear");
        assert!(wait_until(WAIT, || rows(&page).is_empty()));
        assert_eq!(js(&f, "String(localStorage.length)"), "0");
        assert!(wait_until(WAIT, || content.visible_child_name().as_deref()
            == Some("empty")));

        // Session storage: the tab's own, kept over a reload.
        named::<gtk4::ToggleButton>(&page, "storage-area-session").set_active(true);
        assert!(wait_until(WAIT, || row(&page, "kept").is_some()));
        save(&page, "tab", "only", "");
        assert!(wait_until(WAIT, || row(&page, "tab").is_some()));
        assert_eq!(js(&f, "sessionStorage.getItem('tab')"), "only");
        reload(&f, "Storage");
        assert!(wait_until(WAIT, || row(&page, "tab").is_some()));
        assert_eq!(js(&f, "sessionStorage.getItem('tab')"), "only");
        select(&page, "kept");
        click(&page, "storage-remove");
        assert!(wait_until(WAIT, || row(&page, "kept").is_none()));
        assert_eq!(js(&f, "String(sessionStorage.getItem('kept'))"), "null");
        click(&page, "storage-clear");
        assert!(wait_until(WAIT, || rows(&page).is_empty()));
        assert_eq!(js(&f, "String(sessionStorage.length)"), "0");
        super::super::panels::close_panels(&f.active().view().unwrap());
    }

    /// DEV-06.3: *Clear Site Data* asks first, then empties the cookies
    /// and storage of the tab's site, and another site keeps its own.
    #[gtk4::test]
    fn clear_site_data_asks_and_empties_this_site_only() {
        let f = Fixture::new();
        f.window.window.set_size_request(1400, 900);
        let serve = |title: &'static str| {
            Server::start(move |head| {
                if head.starts_with("GET / ") {
                    page(
                        title,
                        &["Set-Cookie: kept=1; Max-Age=3600; Path=/"],
                        "<p>site</p>",
                    )
                } else {
                    response("text/plain", &[], "")
                }
            })
        };
        let (this, other) = (serve("This"), serve("Other"));
        let other_base = format!("http://localhost:{}/", other.port());
        f.load(&other_base, "Other");
        js(&f, "localStorage.setItem('other','1'); 0");
        f.load(&format!("{}/", this.base), "This");
        js(
            &f,
            "localStorage.setItem('this','1'); sessionStorage.setItem('tab','1'); 0",
        );
        assert_eq!(stored_cookies(&f, "127.0.0.1"), ["kept"]);
        assert_eq!(stored_cookies(&f, "localhost"), ["kept"]);

        let page = open(&f, Area::Cookies);
        assert!(wait_until(WAIT, || row(&page, "kept").is_some()));
        let window = &f.window.window;
        let dialog = || {
            assert!(wait_until(WAIT, || window.visible_dialog().is_some()));
            window
                .visible_dialog()
                .unwrap()
                .downcast::<adw::AlertDialog>()
                .unwrap()
        };
        // Cancel keeps everything.
        click(&page, "storage-clear-site");
        let ask = dialog();
        assert_eq!(ask.heading().as_deref(), Some("Clear Site Data?"));
        assert!(ask.body().contains("127.0.0.1"));
        respond(&ask, "cancel");
        ask.force_close();
        assert!(wait_until(WAIT, || window.visible_dialog().is_none()));
        assert_eq!(stored_cookies(&f, "127.0.0.1"), ["kept"]);

        click(&page, "storage-clear-site");
        let ask = dialog();
        respond(&ask, "clear");
        ask.force_close();
        assert!(wait_until(WAIT, || window.visible_dialog().is_none()));
        assert!(wait_until(WAIT, || stored_cookies(&f, "127.0.0.1").is_empty()));
        assert!(wait_until(WAIT, || rows(&page).is_empty()));
        assert_eq!(stored_cookies(&f, "localhost"), ["kept"]);
        reload(&f, "This");
        // The page's reload sets its cookie again; its storage stays empty.
        assert_eq!(js(&f, "String(localStorage.getItem('this'))"), "null");
        assert_eq!(js(&f, "String(sessionStorage.getItem('tab'))"), "null");

        f.load(&other_base, "Other");
        assert_eq!(js(&f, "localStorage.getItem('other')"), "1");
        assert_eq!(js(&f, "document.cookie"), "kept=1");
        super::super::panels::close_panels(&f.active().view().unwrap());
    }

    #[test]
    fn expiries_are_read_in_local_time_or_as_the_session() {
        assert!(parse_expiry("").unwrap().is_none());
        assert!(parse_expiry(" Session ").unwrap().is_none());
        let time = parse_expiry("2030-01-02 03:04").unwrap().unwrap();
        assert_eq!(expiry_text(Some(&time)), "2030-01-02 03:04:00");
        let time = parse_expiry("2030-01-02T03:04:05").unwrap().unwrap();
        assert_eq!(expiry_text(Some(&time)), "2030-01-02 03:04:05");
        let time = parse_expiry("2030-01-02").unwrap().unwrap();
        assert_eq!(expiry_text(Some(&time)), "2030-01-02 00:00:00");
        assert_eq!(expiry_text(None), "Session");
        for wrong in [
            "tomorrow",
            "2030-13-01",
            "2030-01-02 25:00",
            "2030-01",
            "2030-01-02 3",
        ] {
            assert!(parse_expiry(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn cells_show_the_first_line_shortened() {
        assert_eq!(shorten("short", 10), "short");
        assert_eq!(shorten("one\ntwo", 10), "one…");
        assert_eq!(shorten("abcdef", 3), "abc…");
        assert_eq!(shorten("", 3), "");
    }

    #[test]
    fn storage_answers_become_rows() {
        let rows = storage_entries(r#"{"entries":[["a","1"],["b",null],[3,"x"]]}"#).unwrap();
        let rows: Vec<_> = rows
            .iter()
            .map(|r| (r.name.as_str(), r.value.as_str()))
            .collect();
        assert_eq!(rows, [("a", "1"), ("b", "")]);
        assert!(storage_entries("not json").is_err());
        assert!(storage_entries("{}").unwrap().is_empty());
    }
}
