//! Read-only, paged IndexedDB browser for the top document.
use super::super::storage_panel::StoragePage;
use super::*;
use crate::i18n::tr;
use std::cell::Cell;

const LIMIT: u32 = 25;
struct BrowserState {
    web: glib::WeakRef<webkit6::WebView>,
    db: gtk4::DropDown,
    store: gtk4::DropDown,
    text: gtk4::TextView,
    prev: gtk4::Button,
    next: gtk4::Button,
    offset: Cell<u32>,
    generation: Cell<u64>,
    updating: Cell<bool>,
}

fn selected(menu: &gtk4::DropDown) -> Option<String> {
    menu.selected_item()
        .and_downcast::<gtk4::StringObject>()
        .and_then(|s| serde_json::from_str(&s.string()).ok())
}
fn populate(menu: &gtk4::DropDown, items: &Value) {
    let old = selected(menu);
    let names: Vec<_> = items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let index = names
        .iter()
        .position(|s| Some(*s) == old.as_deref())
        .unwrap_or(0);
    // Keep arbitrary database names (including embedded NULs) out of GTK.
    let labels: Vec<_> = names.iter().map(|s| json!(s).to_string()).collect();
    menu.set_model(Some(&gtk4::StringList::new(
        &labels.iter().map(String::as_str).collect::<Vec<_>>(),
    )));
    menu.set_selected(index as u32);
}
impl BrowserState {
    fn reset(&self) {
        self.generation.set(self.generation.get() + 1);
        self.updating.set(true);
        for menu in [&self.db, &self.store] {
            menu.set_model(gio::ListModel::NONE);
        }
        self.updating.set(false);
        self.offset.set(0);
        self.prev.set_sensitive(false);
        self.next.set_sensitive(false);
        show(&self.text, "");
    }
    fn load(self: &Rc<Self>, offset: u32) {
        if self.updating.get() {
            return;
        }
        let Some(web) = self.web.upgrade() else {
            return;
        };
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.prev.set_sensitive(false);
        self.next.set_sensitive(false);
        show(&self.text, tr("Loading…"));
        let query = json!({"db":selected(&self.db),"store":selected(&self.store),"offset":offset,"limit":LIMIT});
        let body = format!("const query={query};\n{}", include_str!("indexed.js"));
        let future =
            web.call_async_javascript_function_future(&body, None, Some(INSPECTION_WORLD), None);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let reply = future.await;
            let Some(state) = weak.upgrade().filter(|s| s.generation.get() == generation) else {
                return;
            };
            let data = reply.map_err(|e| e.to_string()).and_then(|v| {
                serde_json::from_str::<Value>(&v.to_str()).map_err(|e| e.to_string())
            });
            let data = match data {
                Ok(v) => v,
                Err(e) => {
                    state.reset();
                    show(
                        &state.text,
                        &format!("{}\n{e}", tr("Cannot read IndexedDB")),
                    );
                    return;
                }
            };
            state.updating.set(true);
            populate(&state.db, &data["databases"]);
            populate(&state.store, &data["stores"]);
            state.updating.set(false);
            state.offset.set(offset);
            state.prev.set_sensitive(offset > 0);
            state.next.set_sensitive(data["more"] == true);
            let rows = data["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>();
            let heading = if selected(&state.db).is_none() {
                tr("No databases")
            } else if selected(&state.store).is_none() {
                tr("No object stores")
            } else if rows.is_empty() {
                tr("No records")
            } else {
                tr("Key → Value")
            };
            show(
                &state.text,
                &format!(
                    "{}   ·   {}   ·   {} {}\n\n{}",
                    data["origin"].as_str().unwrap_or_default(),
                    heading,
                    tr("Page"),
                    1 + offset / LIMIT,
                    rows.join("\n")
                ),
            );
        });
    }
}

/// Adds IndexedDB to the Storage panel, as one more of its areas.
pub(super) fn install(view: &Rc<TabView>, storage: &StoragePage) {
    let page = &storage.page;
    let toggle = gtk4::ToggleButton::with_label(tr("IndexedDB"));
    toggle.add_css_class("flat");
    toggle.set_widget_name("indexed-toggle");
    toggle.set_group(
        storage
            .areas
            .first_child()
            .and_downcast::<gtk4::ToggleButton>()
            .as_ref(),
    );
    storage.areas.append(&toggle);
    let controls = gtk4::Box::new(gtk4::Orientation::Horizontal, 3);
    storage
        .bar
        .insert_child_after(&controls, storage.areas.next_sibling().as_ref());
    let (scroll, text) = output("Records");
    text.set_widget_name("indexed-records");
    let state = Rc::new(BrowserState {
        web: view.web.downgrade(),
        db: gtk4::DropDown::from_strings(&[]),
        store: gtk4::DropDown::from_strings(&[]),
        text,
        prev: icon_button("go-previous-symbolic", "Previous page"),
        next: icon_button("go-next-symbolic", "Next page"),
        offset: Cell::new(0),
        generation: Cell::new(0),
        updating: Cell::new(false),
    });
    for (menu, label) in [
        (&state.db, tr("Database")),
        (&state.store, tr("Object store")),
    ] {
        menu.set_tooltip_text(Some(label));
        controls.append(menu);
        let weak = Rc::downgrade(&state);
        menu.connect_selected_notify(move |_| {
            if let Some(s) = weak.upgrade() {
                s.load(0)
            }
        });
    }
    let refresh = icon_button("view-refresh-symbolic", "Refresh");
    state.next.set_widget_name("indexed-next");
    for (button, delta) in [(&state.prev, -1), (&state.next, 1), (&refresh, 0)] {
        controls.append(button);
        let weak = Rc::downgrade(&state);
        button.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.load(s.offset.get().saturating_add_signed(delta * LIMIT as i32))
            }
        });
    }
    page.append(&scroll);
    controls.set_visible(false);
    scroll.set_visible(false);
    let weak = Rc::downgrade(&state);
    let handler = view.web.connect_load_changed(move |_, event| {
        if let Some(s) = weak.upgrade() {
            if event == webkit6::LoadEvent::Started {
                s.reset();
            }
            if event == webkit6::LoadEvent::Finished && s.text.is_mapped() {
                s.load(0);
            }
        }
    });
    let web = view.web.downgrade();
    let handler = Cell::new(Some(handler));
    page.connect_destroy(move |_| {
        if let (Some(web), Some(id)) = (web.upgrade(), handler.take()) {
            web.disconnect(id)
        }
    });
    let weak = Rc::downgrade(&state);
    state.text.connect_map(move |_| {
        if let Some(s) = weak.upgrade()
            && s.text.buffer().char_count() == 0
        {
            s.load(0);
        }
    });
    let own = storage.own.clone();
    toggle.connect_toggled(move |t| {
        for part in &own {
            part.set_visible(!t.is_active());
        }
        controls.set_visible(t.is_active());
        state.reset();
        scroll.set_visible(t.is_active());
    });
}
