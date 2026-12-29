//! A read-only view of Cache Storage and service workers in the top frame.
use super::super::storage_panel::StoragePage;
use super::*;
use crate::i18n::tr;
use std::cell::Cell;

fn rows(value: &Value) -> String {
    match value.as_array() {
        None => tr("Storage not read").to_owned(),
        Some(items) if items.is_empty() => tr("No records").to_owned(),
        Some(items) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

pub(in crate::window) fn install(
    view: &Rc<TabView>,
    storage: &StoragePage,
    position: &gtk4::Adjustment,
) -> gtk4::Button {
    let toggle = gtk4::ToggleButton::with_label(tr("Caches and workers"));
    toggle.add_css_class("flat");
    toggle.set_widget_name("offline-toggle");
    toggle.set_group(
        storage
            .areas
            .first_child()
            .and_downcast::<gtk4::ToggleButton>()
            .as_ref(),
    );
    storage.areas.append(&toggle);
    let refresh = icon_button("view-refresh-symbolic", "Refresh");
    refresh.set_widget_name("offline-refresh");
    storage
        .bar
        .insert_child_after(&refresh, Some(&storage.areas));
    let (scroll, text) = output("Caches and workers");
    text.set_widget_name("offline-records");
    storage.page.append(&scroll);
    scroll.set_visible(false);
    refresh.set_visible(false);

    // Reveal both controls after layout, even if the dock changed sides.
    // Only react to geometry changes and activation, so scrolling stays free.
    let area = toggle.downgrade();
    let button = refresh.downgrade();
    let bar = storage.bar.downgrade();
    let reveal = move |position: &gtk4::Adjustment| {
        let (Some(area), Some(button), Some(bar)) =
            (area.upgrade(), button.upgrade(), bar.upgrade())
        else {
            return;
        };
        if !area.is_active() {
            return;
        }
        let position = position.downgrade();
        let bar = bar.downgrade();
        let area = area.downgrade();
        button.add_tick_callback(move |button, _| {
            if let (Some(position), Some(bar), Some(area)) =
                (position.upgrade(), bar.upgrade(), area.upgrade())
                && area.is_active()
                && let Some(start) = area.compute_bounds(&bar)
                && let Some(end) = button.compute_bounds(&bar)
            {
                position.clamp_page(f64::from(start.x()), f64::from(end.x() + end.width()) + 8.0);
            }
            glib::ControlFlow::Break
        });
    };
    position.connect_changed(reveal.clone());
    let position = position.downgrade();
    refresh.connect_map(move |_| {
        if let Some(position) = position.upgrade() {
            reveal(&position);
        }
    });

    // Navigation and a later refresh both invalidate replies still in flight.
    let generation = Rc::new(Cell::new(0u64));
    let load = {
        let web = view.web.downgrade();
        let text = text.downgrade();
        let generation = generation.clone();
        move || {
            let (Some(web), Some(target)) = (web.upgrade(), text.upgrade()) else {
                return;
            };
            if !target.is_mapped() {
                return;
            }
            let ticket = generation.get() + 1;
            generation.set(ticket);
            show(&target, tr("Loading…"));
            let future = web.call_async_javascript_function_future(
                include_str!("offline.js"),
                None,
                Some(INSPECTION_WORLD),
                None,
            );
            let generation = generation.clone();
            let weak = text.clone();
            glib::spawn_future_local(async move {
                let result = future.await;
                let Some(target) = weak.upgrade().filter(|_| generation.get() == ticket) else {
                    return;
                };
                let data = result
                    .ok()
                    .and_then(|v| serde_json::from_str::<Value>(&v.to_str()).ok());
                match data {
                    Some(data) => show(
                        &target,
                        &format!(
                            "{}\n\n{}\n{}\n\n{}\n{}",
                            data["origin"].as_str().unwrap_or_default(),
                            tr("Cache Storage"),
                            rows(&data["caches"]),
                            tr("Service workers"),
                            rows(&data["workers"])
                        ),
                    ),
                    None => show(&target, tr("Storage not read")),
                }
            });
        }
    };
    let mapped = load.clone();
    text.connect_map(move |_| mapped());
    let clicked = load.clone();
    refresh.connect_clicked(move |_| clicked());
    let weak = text.downgrade();
    let handler = view.web.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Started {
            generation.set(generation.get() + 1);
            if let Some(text) = weak.upgrade() {
                show(&text, "");
            }
        } else if event == webkit6::LoadEvent::Finished {
            load();
        }
    });
    let web = view.web.downgrade();
    let handler = Cell::new(Some(handler));
    storage.page.connect_destroy(move |_| {
        if let (Some(web), Some(id)) = (web.upgrade(), handler.take()) {
            web.disconnect(id);
        }
    });
    let own = storage.own.clone();
    let button = refresh.clone();
    toggle.connect_toggled(move |t| {
        for part in &own {
            part.set_visible(!t.is_active());
        }
        button.set_visible(t.is_active());
        scroll.set_visible(t.is_active());
    });
    refresh
}
