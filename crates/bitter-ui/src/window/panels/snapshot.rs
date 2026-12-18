//! Visual projections of the isolated inspection world's bounded snapshots.
//! Keep all page-supplied text out of Pango markup.
use super::*;
use crate::i18n::tr;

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
    names: &gtk4::SizeGroup,
) -> gtk4::Button {
    let suffix = if important { " !important" } else { "" };
    let caption = format!("{name}: {raw}{suffix}");
    let edit = row(&caption);
    let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let property = label(name, "monospace");
    property.add_css_class("css-name");
    property.set_width_chars(15);
    property.set_max_width_chars(30);
    names.add_widget(&property);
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
    edit.connect_clicked(move |button| {
        key.set_text(&name);
        value.set_text(&raw);
        let _ = button.activate_action("elements.color", None);
        value.grab_focus();
        value.select_region(0, -1);
    });
    edit
}

pub(super) struct Editor<'a> {
    pub key: &'a gtk4::Entry,
    pub value: &'a gtk4::Entry,
    pub web: &'a webkit6::WebView,
}

// Normalize each axis independently: a long flex row still has room for
// labels. The readout above the map always uses actual CSS pixels.
fn layout_map(layout: &Value, bounds: &Value) -> Option<gtk4::Box> {
    let items = layout["items"].as_array()?;
    let (width, height) = (number(&bounds["width"]), number(&bounds["height"]));
    if items.is_empty() || width <= 0. || height <= 0. {
        return None;
    }
    let items: Vec<_> = items
        .iter()
        .map(|item| {
            let (x, y, w, h) = (
                item["x"].as_f64().unwrap_or_default(),
                item["y"].as_f64().unwrap_or_default(),
                number(&item["width"]),
                number(&item["height"]),
            );
            let id = item["index"].to_string();
            let caption = format!(
                "#{id} {}   ·   {w:.1} × {h:.1} px   ·   x {x:.1}   y {y:.1}",
                string(&item["name"])
            );
            (x / width, y / height, w / width, h / height, id, caption)
        })
        .collect();
    let group = gtk4::Box::new(gtk4::Orientation::Vertical, 3);
    let kind = if string(&layout["display"]).contains("flex") {
        "Flexbox"
    } else {
        "Grid"
    };
    let limit = if layout["limited"] == true {
        " · first 100 children"
    } else {
        ""
    };
    let heading = format!(
        "{kind}   ·   {}   ·   {} items{limit}",
        string(&layout["flow"]),
        items.len()
    );
    let summary = label(&heading, "caption");
    summary.set_widget_name("layout-readout");
    group.append(&summary);
    let map = gtk4::DrawingArea::builder()
        .content_height(56)
        .hexpand(true)
        .build();
    map.set_widget_name("layout-map");
    map.add_css_class("accent");
    let hover = Rc::new(Cell::new(None));
    let active = hover.clone();
    let items = Rc::new(items);
    let painted = items.clone();
    map.set_draw_func(move |area, cr, width, height| {
        let c = area.color();
        let ink =
            |alpha| cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), alpha);
        let (width, height) = (f64::from(width), f64::from(height));
        ink(0.06);
        let _ = cr.paint();
        cr.set_line_width(1.);
        cr.set_font_size(12.);
        for (i, (x, y, w, h, id, _)) in painted.iter().enumerate() {
            let (x, y, w, h) = (x * width, y * height, w * width, h * height);
            cr.rectangle(x + 0.5, y + 0.5, (w - 1.).max(0.5), (h - 1.).max(0.5));
            ink(if active.get() == Some(i) { 0.32 } else { 0.12 });
            let _ = cr.fill_preserve();
            ink(0.7);
            let _ = cr.stroke();
            if h >= 16.
                && let Ok(ext) = cr.text_extents(id)
                && w > ext.width() + 6.
            {
                ink(1.);
                cr.move_to(
                    x + (w - ext.width()) / 2. - ext.x_bearing(),
                    y + (h - ext.height()) / 2. - ext.y_bearing(),
                );
                let _ = cr.show_text(id);
            }
        }
    });
    let motion = gtk4::EventControllerMotion::new();
    let update = Rc::new({
        let map = map.downgrade();
        move |point: Option<(f64, f64)>| {
            let Some(map) = map.upgrade() else { return };
            let hit = point.and_then(|(x, y)| {
                let (x, y) = (x / f64::from(map.width()), y / f64::from(map.height()));
                items
                    .iter()
                    .rposition(|(l, t, w, h, _, _)| x >= *l && x < l + w && y >= *t && y < t + h)
            });
            if hover.replace(hit) != hit {
                let text = hit.map_or(&heading, |i| &items[i].5);
                summary.set_text(text);
                summary.set_tooltip_text(Some(text));
                map.queue_draw();
            }
        }
    });
    let moved = update.clone();
    motion.connect_motion(move |_, x, y| moved(Some((x, y))));
    motion.connect_leave(move |_| update(None));
    map.add_controller(motion);
    group.append(&map);
    Some(group)
}

fn box_model(data: &Value, selector: &str, editor: &Editor<'_>) -> gtk4::Box {
    let layout = &data["layout"];
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    page.set_widget_name("css-box-model");
    page.set_margin_start(6);
    page.set_margin_end(6);
    let field = |name: String, shown: &Value, css: &Value, layer: &str| {
        let raw = string(css).to_owned();
        let display = string(shown).to_owned();
        let entry = gtk4::Entry::builder()
            .width_chars(5)
            .max_width_chars(6)
            .has_frame(false)
            .text(&display)
            .build();
        gtk4::prelude::EntryExt::set_alignment(&entry, 0.5);
        entry.add_css_class("box-number");
        entry.set_widget_name(&format!("box-{name}"));
        let caption = format!("{name}: {raw} · Enter applies an inline style");
        entry.set_tooltip_text(Some(&caption));
        entry.update_property(&[gtk4::accessible::Property::Label(&caption)]);
        let focus = gtk4::EventControllerFocus::new();
        let weak = entry.downgrade();
        focus.connect_enter(move |_| {
            if let Some(field) = weak.upgrade() {
                field.set_text(&raw);
                field.select_region(0, -1);
            }
        });
        let weak = entry.downgrade();
        focus.connect_leave(move |_| {
            if let Some(field) = weak.upgrade() {
                field.set_text(&display);
            }
        });
        entry.add_controller(focus);
        let (key, value) = (editor.key.clone(), editor.value.clone());
        entry.connect_activate(move |field| {
            key.set_text(&name);
            let input = field.text();
            let input = input.trim();
            if input.parse::<f64>().is_ok_and(f64::is_finite) {
                value.set_text(&format!("{input}px"));
            } else {
                value.set_text(input);
            }
            value.emit_activate();
        });
        let motion = gtk4::EventControllerMotion::new();
        let web = editor.web.downgrade();
        let script = format!(
            "({})({}, {})",
            include_str!("box-highlight.js"),
            json!(selector),
            json!(layer)
        );
        motion.connect_enter(move |_, _, _| {
            if let Some(web) = web.upgrade() {
                web.evaluate_javascript(
                    &script,
                    Some(INSPECTION_WORLD),
                    None,
                    None::<&gio::Cancellable>,
                    |_| {},
                );
            }
        });
        entry.add_controller(motion);
        entry
    };
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    content.add_css_class("box-content");
    let size = gtk4::Box::builder()
        .halign(gtk4::Align::Center)
        .hexpand(true)
        .build();
    size.append(&field(
        "width".into(),
        &layout["width"],
        &layout["cssWidth"],
        "content",
    ));
    size.append(&gtk4::Label::new(Some("×")));
    size.append(&field(
        "height".into(),
        &layout["height"],
        &layout["cssHeight"],
        "content",
    ));
    content.append(&size);
    let mut inside = content.upcast::<gtk4::Widget>();
    for layer in ["padding", "border", "margin"] {
        let grid = gtk4::Grid::new();
        grid.add_css_class("box-layer");
        grid.add_css_class(&format!("box-{layer}"));
        let sides = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);
        let title = label(layer, "caption");
        grid.attach(&title, 0, 0, 1, 1);
        sides.add_widget(&title);
        for (i, (x, y)) in [(1, 0), (2, 1), (1, 2), (0, 1)].into_iter().enumerate() {
            let edge = ["top", "right", "bottom", "left"][i];
            let suffix = if layer == "border" { "-width" } else { "" };
            let raw = &layout[layer][i];
            let side = field(format!("{layer}-{edge}{suffix}"), raw, raw, layer);
            if x != 1 {
                sides.add_widget(&side);
            } else {
                side.set_halign(gtk4::Align::Center);
            }
            grid.attach(&side, x, y, 1, 1);
        }
        inside.set_hexpand(true);
        grid.attach(&inside, 1, 1, 1, 1);
        inside = grid.upcast();
    }
    page.append(&inside);
    if let Some(map) = layout_map(layout, &data["box"]) {
        page.append(&map);
    }
    let facts = gtk4::Grid::builder()
        .column_spacing(14)
        .row_spacing(3)
        .build();
    facts.add_css_class("layout-facts");
    for (i, (name, caption)) in [
        ("display", "Display"),
        ("sizing", "Box sizing"),
        ("columns", "Grid columns"),
        ("rows", "Grid rows"),
        ("gap", "Gap"),
        ("flow", "Flow"),
        ("justify", "Justify content"),
        ("align", "Align items"),
        ("areas", "Grid areas"),
    ]
    .into_iter()
    .enumerate()
    {
        let val = string(&layout[name]);
        if !matches!(val, "" | "none" | "normal") {
            let title = label(crate::i18n::tr(caption), "caption");
            title.set_ellipsize(gtk4::pango::EllipsizeMode::None);
            facts.attach(&title, 0, i as i32, 1, 1);
            let detail = label(val, "monospace");
            detail.set_hexpand(true);
            facts.attach(&detail, 1, i as i32, 1, 1);
        }
    }
    page.append(&facts);
    page
}

pub(super) fn elements(
    data: &Value,
    rows: &gtk4::Box,
    text: &gtk4::TextView,
    selector: &gtk4::Entry,
    editor: Editor<'_>,
    book: &gtk4::Stack,
) {
    let (key, value) = (editor.key, editor.value);
    let bounds = &data["box"];
    let mut description = format!(
        "{}    {:.1} × {:.1} px    ·    {} {}\n",
        string(&data["element"]),
        number(&bounds["width"]),
        number(&bounds["height"]),
        data["matches"],
        tr("matched")
    );
    for (name, val) in data["attributes"].as_object().into_iter().flatten() {
        description.push_str(&format!("\n{name} = {}", string(val)));
    }
    let previous = book.visible_child_name();
    while let Some(child) = book.first_child() {
        book.remove(&child);
    }
    let rules = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let names = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);
    for rule in data["rules"].as_array().into_iter().flatten() {
        let heading = label(string(&rule["selector"]), "css-selector");
        let source = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        heading.set_hexpand(true);
        source.append(&heading);
        if let Some(score) = rule["specificity"].as_str().filter(|s| !s.is_empty()) {
            let badge = label(score, "caption");
            badge.set_widget_name("css-specificity");
            badge.set_tooltip_text(Some(crate::i18n::tr(
                "Specificity: IDs – classes, attributes and pseudo-classes – types",
            )));
            badge.set_margin_end(8);
            source.append(&badge);
        }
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
                &names,
            );
            edit.set_widget_name("css-rule");
            let state = if item["disabled"] == true {
                edit.add_css_class("css-overridden");
                crate::i18n::tr("Disabled")
            } else if item["wins"] == 0 {
                edit.add_css_class("css-overridden");
                crate::i18n::tr("Overridden")
            } else if item["wins"] != item["fields"] {
                edit.add_css_class("css-mixed");
                crate::i18n::tr("Partly overridden")
            } else {
                crate::i18n::tr("Active among matched author rules")
            };
            let caption = format!("{state} · {}", edit.tooltip_text().unwrap_or_default());
            edit.set_tooltip_text(Some(&caption));
            edit.update_property(&[gtk4::accessible::Property::Label(&caption)]);
            let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            if let Some(token) = item["token"].as_u64() {
                let check = gtk4::CheckButton::builder()
                    .active(item["disabled"] != true)
                    .build();
                check.set_widget_name("css-enabled");
                check.set_tooltip_text(Some(
                    &crate::i18n::tr("Toggle {property} in this rule")
                        .replace("{property}", string(&item["name"])),
                ));
                check.connect_toggled(move |check| {
                    let _ = check
                        .activate_action("elements.toggle", Some(&(token as u32).to_variant()));
                });
                line.append(&check);
            }
            line.append(&edit);
            rules.append(&line);
        }
    }
    if rules.first_child().is_none() {
        rules.append(&label(
            crate::i18n::tr("No readable author rules"),
            "css-selector",
        ));
    }
    if data["partial"] == true {
        rules.append(&label("Some rules are inaccessible or omitted", "caption"));
    }
    if let Some(values) = data["inherited"]["values"]
        .as_object()
        .filter(|v| !v.is_empty())
    {
        let group = gtk4::Expander::builder()
            .label(
                crate::i18n::tr("Inherited values · {element}")
                    .replace("{element}", string(&data["inherited"]["from"])),
            )
            .build();
        group.set_widget_name("css-inherited");
        group.set_margin_start(8);
        group.set_tooltip_text(Some(crate::i18n::tr(
            "Inheritable properties matching the parent without a matched local declaration",
        )));
        let list = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        for (name, value) in values {
            list.append(&label(&format!("{name}: {}", string(value)), "monospace"));
        }
        group.set_child(Some(&list));
        rules.append(&group);
    }
    let computed = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    for (name, val) in data["computed"].as_object().into_iter().flatten() {
        let edit = declaration(name, string(val), false, key, value, &names);
        if name == "color" {
            edit.set_widget_name("css-color");
        }
        computed.append(&edit);
    }
    book.add_titled(&rules, Some("rules"), crate::i18n::tr("Rules"));
    book.add_titled(&computed, Some("computed"), crate::i18n::tr("Computed"));
    book.add_titled(
        &box_model(data, &selector.text(), &editor),
        Some("layout"),
        crate::i18n::tr("Layout"),
    );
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
        } else if current && string(&data["layout"]["display"]).contains("flex") {
            "  [flex]"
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
            crate::i18n::tr("First 100 children · use a selector for more"),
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
        "{} {}\n{} {}\n\n{}    {:.1} ms\n{}         {:.1} ms\n{}   {:.1} ms\n\n{}\n",
        data["nodes"],
        tr("DOM nodes"),
        data["total"],
        tr("entries"),
        tr("DOM ready"),
        number(&nav["domContentLoadedEventEnd"]),
        tr("Load"),
        number(&nav["loadEventEnd"]),
        tr("First byte"),
        number(&nav["responseStart"]),
        tr("Recent activity")
    );
    let axis = label(
        &crate::i18n::tr("Timeline    0 – {span} ms    ·    {count} of {total} entries")
            .replace("{span}", &format!("{span:.1}"))
            .replace("{count}", &entries.len().to_string())
            .replace("{total}", &data["total"].to_string()),
        "heading",
    );
    axis.set_margin_start(10);
    axis.set_margin_top(8);
    axis.set_margin_bottom(6);
    rows.append(&axis);
    let selected = glib::WeakRef::<gtk4::Button>::new();
    let selected = Rc::new(selected);
    for entry in entries {
        let name = string(&entry["name"]);
        let kind = string(&entry["type"]);
        let start = number(&entry["startMs"]);
        let duration = number(&entry["durationMs"]);
        let detail = format!(
            "{kind}  ·  {name}\n{} {start:.1} ms    {} {duration:.1} ms",
            tr("Start"),
            tr("Duration")
        );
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
            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.32);
            for tick in 1..4 {
                cr.rectangle((width * tick as f64 / 4.).floor(), y - 7., 1., 14.);
            }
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
            "{detail}\n{}: {}\n{}: {}\n",
            tr("Initiator"),
            string(&entry["initiator"]),
            tr("Transferred"),
            entry["bytes"]
                .as_u64()
                .map_or_else(|| "—".to_owned(), |n| format!("{n} bytes"))
        );
        let selected = selected.clone();
        button.connect_clicked(move |current| {
            if let Some(previous) = selected.upgrade() {
                previous.remove_css_class("timeline-selected");
            }
            current.add_css_class("timeline-selected");
            selected.set(Some(current));
            if let Some(text) = text.upgrade() {
                show(&text, &info)
            }
        });
        rows.append(&button);
    }
    show(text, &report);
}
