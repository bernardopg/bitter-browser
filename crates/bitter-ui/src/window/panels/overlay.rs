//! A non-interactive GTK layer over the inspected viewport. Geometry is read
//! in the isolated world, never written into the site's DOM.
use super::*;

fn paint(cr: &gtk4::cairo::Context, data: &Value, scale: f64, width: f64, height: f64) {
    let px = |v: &Value| v.as_f64().unwrap_or_default() * scale;
    cr.rectangle(0., 0., width, height);
    cr.clip();
    cr.set_line_width(1.5);
    for (i, rect) in data["boxes"].as_array().into_iter().flatten().enumerate() {
        cr.rectangle(px(&rect[0]), px(&rect[1]), px(&rect[2]), px(&rect[3]));
        cr.set_source_rgba(0.16, 0.52, 0.95, if i == 0 { 0.08 } else { 0.15 });
        let _ = cr.fill_preserve();
        cr.set_source_rgba(0.12, 0.42, 0.88, 0.9);
        let _ = cr.stroke();
    }
    cr.set_source_rgb(0.61, 0.19, 0.86);
    for line in data["lines"].as_array().into_iter().flatten() {
        cr.move_to(px(&line[0]), px(&line[1]));
        cr.line_to(px(&line[2]), px(&line[3]));
    }
    let _ = cr.stroke();
    cr.set_font_size(12.);
    for label in data["labels"].as_array().into_iter().flatten() {
        let (x, y) = (px(&label[0]), px(&label[1]));
        if x < -25. || x > width + 25. || y < -14. || y > height + 14. {
            continue;
        }
        let Some(text) = label[2].as_str() else {
            continue;
        };
        let Ok(ext) = cr.text_extents(text) else {
            continue;
        };
        let w = ext.width() + 10.;
        let x = (x - w / 2.).clamp(0., (width - w).max(0.));
        let y = (y - 9.).clamp(0., (height - 18.).max(0.));
        cr.set_source_rgb(0.31, 0.12, 0.52);
        cr.rectangle(x, y, w, 18.);
        let _ = cr.fill();
        cr.set_source_rgb(1., 1., 1.);
        cr.move_to(x + 5. - ext.x_bearing(), y + 13.);
        let _ = cr.show_text(text);
    }
}

pub(super) fn toggle(view: &Rc<TabView>, selector: &gtk4::Entry) -> gtk4::ToggleButton {
    let button = gtk4::ToggleButton::builder()
        .icon_name("view-grid-symbolic")
        .tooltip_text(crate::i18n::tr("Toggle layout overlay on the page"))
        .build();
    button.set_widget_name("layout-toggle");
    button.add_css_class("flat");
    button.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
        "Layout overlay",
    ))]);
    let weak = Rc::downgrade(view);
    let layer = RefCell::new(None::<gtk4::DrawingArea>);
    let field = selector.downgrade();
    button.connect_toggled(move |button| {
        let Some(view) = weak.upgrade() else { return };
        if let Some(old) = layer.take() {
            view.root.remove_overlay(&old);
        }
        if !button.is_active() {
            return;
        }
        let area = gtk4::DrawingArea::builder()
            .can_target(false)
            .hexpand(true)
            .vexpand(true)
            .build();
        area.set_widget_name("layout-overlay");
        let geometry = Rc::new(RefCell::new(Value::Null));
        let data = geometry.clone();
        let web = view.web.downgrade();
        area.set_draw_func(move |area, cr, _, _| {
            let Some(web) = web.upgrade().filter(|web| web.is_mapped()) else {
                return;
            };
            let Some(rect) = web.compute_bounds(area) else {
                return;
            };
            cr.translate(rect.x().into(), rect.y().into());
            paint(
                cr,
                &data.borrow(),
                web.zoom_level(),
                rect.width().into(),
                rect.height().into(),
            );
        });
        view.root.add_overlay(&area);
        layer.replace(Some(area.clone()));
        let area = area.downgrade();
        let web = view.web.downgrade();
        let field = field.clone();
        // Only one geometry read may be in flight. Removing the layer
        // invalidates this loop even if the toggle is switched on again.
        glib::spawn_future_local(async move {
            let mut previous = String::new();
            let mut viewport = None;
            let mut last_selector = String::new();
            let mut script = String::new();
            loop {
                if area.upgrade().is_none_or(|a| a.parent().is_none()) {
                    break;
                }
                let (Some(web), Some(field)) = (web.upgrade(), field.upgrade()) else {
                    break;
                };
                let selector = field.text();
                if script.is_empty() || selector.as_str() != last_selector {
                    script = format!(
                        "JSON.stringify(({})({}))",
                        include_str!("overlay.js"),
                        json!(selector.as_str())
                    );
                    last_selector = selector.to_string();
                }
                let next = web
                    .evaluate_javascript_future(&script, Some(INSPECTION_WORLD), None)
                    .await
                    .map(|v| v.to_str().to_string())
                    .unwrap_or_default();
                // Moving the divider can change the viewport clip without
                // changing either the overlay allocation or a fixed-size grid.
                let Some(canvas) = area.upgrade() else { break };
                let bounds = web
                    .compute_bounds(&canvas)
                    .map(|r| (r.x(), r.y(), r.width(), r.height(), web.zoom_level()));
                if next != previous || viewport != bounds {
                    geometry.replace(serde_json::from_str(&next).unwrap_or(Value::Null));
                    #[cfg(test)]
                    canvas.set_tooltip_text(Some(&next));
                    canvas.queue_draw();
                    previous = next;
                    viewport = bounds;
                }
                glib::timeout_future(Duration::from_millis(80)).await;
            }
        });
    });
    button.connect_unmap(|button| button.set_active(false));
    let weak = button.downgrade();
    let id = view.web.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Started
            && let Some(button) = weak.upgrade()
        {
            button.set_active(false);
        }
    });
    let web = view.web.downgrade();
    let id = Cell::new(Some(id));
    button.connect_destroy(move |_| {
        if let (Some(web), Some(id)) = (web.upgrade(), id.take()) {
            web.disconnect(id);
        }
    });
    button
}
