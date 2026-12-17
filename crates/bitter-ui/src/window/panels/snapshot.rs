//! Visual projections of the isolated inspection world's bounded snapshots.
//! Keep all page-supplied text out of Pango markup.
use super::*;

fn label(text: &str, class: &str) -> gtk4::Label {
    let label = gtk4::Label::builder()
        .label(text)
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .build();
    label.add_css_class(class);
    label.set_tooltip_text(Some(text));
    label
}

fn row(caption: &str) -> gtk4::Button {
    let button = gtk4::Button::builder().hexpand(true).build();
    button.add_css_class("flat");
    button.add_css_class("snapshot-row");
    button.update_property(&[gtk4::accessible::Property::Label(caption)]);
    button
}

fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// Use text and parsed RGBA values only. Page CSS must never become GTK CSS.
fn declaration(
    name: &str,
    raw: &str,
    important: bool,
    key: &gtk4::Entry,
    value: &gtk4::Entry,
) -> gtk4::Button {
    let suffix = if important { " !important" } else { "" };
    let caption = format!("{name}: {raw}{suffix}");
    let edit = row(&caption);
    let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let property = label(name, "monospace");
    property.add_css_class("css-name");
    property.set_width_chars(15);
    property.set_max_width_chars(15);
    line.append(&property);
    if let Ok(color) = gtk4::gdk::RGBA::parse(raw) {
        let chip = gtk4::DrawingArea::builder()
            .content_width(14)
            .content_height(14)
            .valign(gtk4::Align::Center)
            .build();
        chip.set_widget_name("css-swatch");
        chip.set_draw_func(move |_, cr, _, _| {
            cr.rectangle(0.5, 0.5, 13., 13.);
            cr.set_source_rgba(
                color.red().into(),
                color.green().into(),
                color.blue().into(),
                color.alpha().into(),
            );
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.5, 0.5, 0.5, 0.8);
            cr.set_line_width(1.);
            let _ = cr.stroke();
        });
        line.append(&chip);
    }
    line.append(&label(&format!("{raw}{suffix}"), "monospace"));
    edit.set_child(Some(&line));
    edit.set_tooltip_text(Some(&format!("{caption}\nEdit as an inline style")));
    let (name, raw) = (name.to_owned(), format!("{raw}{suffix}"));
    let (key, value) = (key.clone(), value.clone());
    edit.connect_clicked(move |_| {
        key.set_text(&name);
        value.set_text(&raw);
        value.grab_focus();
        value.select_region(0, -1);
    });
    edit
}

fn box_model(layout: &Value) -> gtk4::Box {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    page.set_widget_name("css-box-model");
    page.set_margin_start(6);
    page.set_margin_end(6);
    let measure = |v: &Value| string(v).trim_end_matches("px").to_owned();
    let content = label(
        &format!(
            "{} × {}",
            measure(&layout["width"]),
            measure(&layout["height"])
        ),
        "box-content",
    );
    content.set_xalign(0.5);
    let mut inside = content.upcast::<gtk4::Widget>();
    for layer in ["padding", "border", "margin"] {
        let grid = gtk4::Grid::builder().column_spacing(5).build();
        grid.add_css_class("box-layer");
        grid.add_css_class(&format!("box-{layer}"));
        grid.attach(&label(layer, "caption"), 0, 0, 1, 1);
        for (i, (x, y)) in [(1, 0), (2, 1), (1, 2), (0, 1)].into_iter().enumerate() {
            let side = label(&measure(&layout[layer][i]), "numeric");
            side.set_xalign(0.5);
            side.set_width_chars(3);
            grid.attach(&side, x, y, 1, 1);
        }
        inside.set_hexpand(true);
        grid.attach(&inside, 1, 1, 1, 1);
        inside = grid.upcast();
    }
    page.append(&inside);
    for name in ["display", "sizing", "columns", "rows", "gap"] {
        let val = string(&layout[name]);
        if !matches!(val, "" | "none" | "normal") {
            page.append(&label(&format!("{name}   {val}"), "monospace"));
        }
    }
    page
}

pub(super) fn elements(
    data: &Value,
    rows: &gtk4::Box,
    text: &gtk4::TextView,
    selector: &gtk4::Entry,
    key: &gtk4::Entry,
    value: &gtk4::Entry,
    book: &gtk4::Stack,
) {
    let bounds = &data["box"];
    let mut description = format!(
        "{}    {:.1} × {:.1} px    ·    {} matched\n",
        string(&data["element"]),
        number(&bounds["width"]),
        number(&bounds["height"]),
        data["matches"]
    );
    for (name, val) in data["attributes"].as_object().into_iter().flatten() {
        description.push_str(&format!("\n{name} = {}", string(val)));
    }
    let previous = book.visible_child_name();
    while let Some(child) = book.first_child() {
        book.remove(&child);
    }
    let rules = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    for rule in data["rules"].as_array().into_iter().flatten() {
        let heading = label(string(&rule["selector"]), "css-selector");
        let source = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        heading.set_hexpand(true);
        source.append(&heading);
        if let Some(href) = rule["href"].as_str().filter(|s| !s.is_empty()) {
            let file = href
                .split(['?', '#'])
                .next()
                .unwrap_or_default()
                .rsplit('/')
                .next()
                .unwrap_or_default();
            let origin = label(file, "caption");
            origin.set_max_width_chars(24);
            origin.set_margin_end(6);
            origin.set_tooltip_text(Some(href));
            origin.set_widget_name("css-external");
            source.append(&origin);
        }
        rules.append(&source);
        for item in rule["declarations"].as_array().into_iter().flatten() {
            let edit = declaration(
                string(&item["name"]),
                string(&item["value"]),
                item["important"] == true,
                key,
                value,
            );
            edit.set_widget_name("css-rule");
            let state = if item["wins"] == 0 {
                edit.add_css_class("css-overridden");
                "Overridden"
            } else if item["wins"] != item["fields"] {
                edit.add_css_class("css-mixed");
                "Partly overridden"
            } else {
                "Active among matched author rules"
            };
            let caption = format!("{state} · {}", edit.tooltip_text().unwrap_or_default());
            edit.set_tooltip_text(Some(&caption));
            edit.update_property(&[gtk4::accessible::Property::Label(&caption)]);
            rules.append(&edit);
        }
    }
    if rules.first_child().is_none() {
        rules.append(&label("No readable author rules", "css-selector"));
    }
    if data["partial"] == true {
        rules.append(&label("Some rules are inaccessible or omitted", "caption"));
    }
    let computed = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    for (name, val) in data["computed"].as_object().into_iter().flatten() {
        let edit = declaration(name, string(val), false, key, value);
        if name == "color" {
            edit.set_widget_name("css-color");
        }
        computed.append(&edit);
    }
    book.add_titled(&rules, Some("rules"), "Rules");
    book.add_titled(&computed, Some("computed"), "Computed");
    book.add_titled(&box_model(&data["layout"]), Some("layout"), "Layout");
    if let Some(previous) = previous {
        book.set_visible_child_name(&previous);
    }
    show(text, &description);
    let branch = data["branch"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let base = branch
        .first()
        .map_or(0, |node| node["depth"].as_u64().unwrap_or(0));
    for node in branch {
        let name = string(&node["label"]);
        let count = node["count"].as_u64().unwrap_or(0);
        let current = node["current"] == true;
        let glyph = if current {
            "▾"
        } else if count > 0 {
            "▸"
        } else {
            "·"
        };
        let button = row(name);
        button.set_widget_name(if current { "dom-selected" } else { "dom-node" });
        let badge = if current && string(&data["layout"]["display"]).contains("grid") {
            "  [grid]"
        } else {
            ""
        };
        let title = label(&format!("{glyph}  {name}{badge}"), "monospace");
        let indent = node["depth"].as_u64().unwrap_or(0).saturating_sub(base);
        title.set_margin_start((indent * 12) as i32);
        button.set_child(Some(&title));
        if current {
            button.add_css_class("dom-current");
        } else {
            let path = string(&node["selector"]).to_owned();
            let selector = selector.clone();
            let key = key.clone();
            let value = value.clone();
            button.connect_clicked(move |_| {
                key.set_text("");
                value.set_text("");
                selector.set_text(&path);
                selector.emit_activate();
            });
        }
        rows.append(&button);
    }
    if branch
        .iter()
        .any(|n| n["current"] == true && n["count"].as_u64().unwrap_or(0) > 100)
    {
        rows.append(&label(
            "First 100 children · use a selector for more",
            "caption",
        ));
    }
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or_default().max(0.0)
}

pub(super) fn performance(data: &Value, rows: &gtk4::Box, text: &gtk4::TextView) {
    let entries = data["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let span = entries
        .iter()
        .map(|e| number(&e["startMs"]) + number(&e["durationMs"]))
        .fold(1.0, f64::max);
    let nav = &data["navigation"];
    let mut report = format!(
        "{} DOM nodes\n{} entries\n\nDOM ready    {:.1} ms\nLoad         {:.1} ms\nFirst byte   {:.1} ms\n\nRecent activity\n",
        data["nodes"],
        data["total"],
        number(&nav["domContentLoadedEventEnd"]),
        number(&nav["loadEventEnd"]),
        number(&nav["responseStart"])
    );
    let axis = label(
        &format!(
            "Timeline    0 – {span:.1} ms    ·    {} of {} entries",
            entries.len(),
            data["total"]
        ),
        "heading",
    );
    axis.set_margin_start(10);
    axis.set_margin_top(8);
    axis.set_margin_bottom(6);
    rows.append(&axis);
    for entry in entries {
        let name = string(&entry["name"]);
        let kind = string(&entry["type"]);
        let start = number(&entry["startMs"]);
        let duration = number(&entry["durationMs"]);
        let detail = format!("{kind}  ·  {name}\nStart {start:.1} ms    Duration {duration:.1} ms");
        report.push_str(&format!("\n{detail}\n"));
        let button = row(&detail);
        button.set_widget_name("timeline-entry");
        button.set_tooltip_text(Some(&detail));
        let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let title = label(name, "caption");
        title.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        title.set_width_chars(18);
        title.set_max_width_chars(18);
        line.append(&title);
        let bar = gtk4::DrawingArea::builder()
            .hexpand(true)
            .content_width(70)
            .content_height(18)
            .build();
        bar.add_css_class(match kind {
            "navigation" => "success",
            "resource" => "accent",
            _ => "warning",
        });
        bar.set_draw_func(move |area, cr, w, h| {
            let color = area.color();
            let width = f64::from(w);
            let y = f64::from(h) / 2.0;
            let rgb = (
                f64::from(color.red()),
                f64::from(color.green()),
                f64::from(color.blue()),
            );
            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.12);
            cr.rectangle(0., y - 4., width, 8.);
            let _ = cr.fill();
            cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
            cr.rectangle(
                (start / span * width).min(width - 3.),
                y - 4.,
                (duration / span * width).max(3.),
                8.,
            );
            let _ = cr.fill();
        });
        line.append(&bar);
        let time = label(&format!("{duration:.1} ms"), "numeric");
        time.set_width_chars(10);
        time.set_xalign(1.);
        line.append(&time);
        button.set_child(Some(&line));
        let text = text.downgrade();
        let info = format!(
            "{detail}\nInitiator: {}\nTransferred: {}\n",
            string(&entry["initiator"]),
            entry["bytes"]
                .as_u64()
                .map_or_else(|| "—".to_owned(), |n| format!("{n} bytes"))
        );
        button.connect_clicked(move |_| {
            if let Some(text) = text.upgrade() {
                show(&text, &info)
            }
        });
        rows.append(&button);
    }
    show(text, &report);
}
