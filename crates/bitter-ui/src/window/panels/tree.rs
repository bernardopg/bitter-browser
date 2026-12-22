//! The document of the Elements panel, as lines of HTML (`tree.js`).
//! Page text is shown with attributes over plain text, never as markup.
use super::*;
use crate::i18n::tr;
use gtk4::pango;

/// The space one level of nesting takes, in pixels.
const INDENT: i32 = 14;

/// The rows of the document and the lines they show, in the same order.
#[derive(Clone)]
pub(super) struct Tree {
    rows: glib::WeakRef<gtk4::Box>,
    lines: Rc<RefCell<Vec<Value>>>,
    /// What the rows were drawn with.
    colors: Rc<Cell<Option<Colors>>>,
}

fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// The colors of the three kinds of token (branding/README.md): names in
/// the accent color, quoted text in the success color, comments italic.
#[derive(Clone, Copy, PartialEq)]
struct Colors {
    name: gtk4::gdk::RGBA,
    value: gtk4::gdk::RGBA,
}

impl Colors {
    /// The colors the theme gives a label in the place of the rows.
    fn of(rows: &gtk4::Box) -> Self {
        let color = |class: &str| {
            let probe = gtk4::Label::builder().css_classes([class]).build();
            rows.append(&probe);
            let color = probe.color();
            rows.remove(&probe);
            color
        };
        Self {
            name: color("accent"),
            value: color("success"),
        }
    }
}

/// The text of a line and its colors.
fn text(line: &Value, colors: &Colors) -> (String, pango::AttrList) {
    let mut text = String::new();
    let attributes = pango::AttrList::new();
    for part in line["parts"].as_array().into_iter().flatten() {
        let start = text.len() as u32;
        // A NUL would end the text for Pango before the attributes do.
        text.push_str(&string(&part[1]).replace('\0', "\u{fffd}"));
        let add = |mut attribute: pango::Attribute| {
            attribute.set_start_index(start);
            attribute.set_end_index(text.len() as u32);
            attributes.insert(attribute);
        };
        let faint = || pango::AttrInt::new_foreground_alpha(45000).into();
        let paint = |color: &gtk4::gdk::RGBA| {
            let channel = |value: f32| (value * 65535.0) as u16;
            add(pango::AttrColor::new_foreground(
                channel(color.red()),
                channel(color.green()),
                channel(color.blue()),
            )
            .into());
            // Without it the color takes the plain text's transparency.
            add(pango::AttrInt::new_foreground_alpha(channel(color.alpha())).into());
        };
        match string(&part[0]) {
            "tag" => paint(&colors.name),
            "value" => paint(&colors.value),
            "mark" => add(faint()),
            "badge" => {
                add(faint());
                add(pango::AttrFloat::new_scale(0.85).into());
            }
            "comment" => {
                add(pango::AttrInt::new_style(pango::Style::Italic).into());
                add(faint());
            }
            _ => {}
        }
    }
    (text, attributes)
}

fn row(line: &Value, colors: &Colors) -> gtk4::Button {
    let (caption, attributes) = match string(&line["kind"]) {
        "more" => (
            tr("Show more of the {count} nodes left")
                .replace("{count}", &line["count"].to_string()),
            pango::AttrList::new(),
        ),
        "cut" => (
            tr("The list ends here. Close branches or enter a selector to see the rest.")
                .to_owned(),
            pango::AttrList::new(),
        ),
        _ => text(line, colors),
    };
    let button = gtk4::Button::builder()
        .css_classes(["flat", "snapshot-row", "dom-line"])
        .build();
    button.update_property(&[gtk4::accessible::Property::Label(&caption)]);
    button.set_widget_name(if line["current"] == true {
        button.add_css_class("dom-current");
        "dom-selected"
    } else {
        "dom-node"
    });
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    content.set_margin_start(line["depth"].as_i64().unwrap_or(0) as i32 * INDENT);
    let arrow = gtk4::Image::builder()
        .pixel_size(12)
        .width_request(16)
        .valign(gtk4::Align::Start)
        .css_classes(["dom-arrow"])
        .build();
    if let Some(open) = line["open"].as_bool() {
        arrow.set_icon_name(Some(if open {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        }));
        arrow.set_tooltip_text(Some(tr("Open or close. With Alt, the whole branch.")));
        button.update_state(&[gtk4::accessible::State::Expanded(Some(open))]);
        let click = gtk4::GestureClick::new();
        let selector = string(&line["selector"]).to_owned();
        click.connect_pressed(move |click, _, _, _| {
            // The row under the arrow is not selected.
            click.set_state(gtk4::EventSequenceState::Claimed);
            let all = click
                .current_event_state()
                .contains(gtk4::gdk::ModifierType::ALT_MASK);
            if let Some(arrow) = click.widget() {
                branch(&arrow, &selector, if open { "close" } else { "open" }, all);
            }
        });
        arrow.add_controller(click);
    }
    content.append(&arrow);
    let label = gtk4::Label::builder()
        .label(&caption)
        .attributes(&attributes)
        .xalign(0.0)
        .hexpand(true)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .width_chars(24)
        .css_classes(["monospace"])
        .build();
    content.append(&label);
    button.set_child(Some(&content));
    let selector = string(&line["selector"]).to_owned();
    match string(&line["kind"]) {
        "more" => button.connect_clicked(move |row| branch(row, &selector, "more", false)),
        "cut" => {
            button.set_sensitive(false);
            return button;
        }
        _ => button.connect_clicked(move |row| {
            let _ = row.activate_action("elements.select", Some(&selector.to_variant()));
        }),
    };
    button
}

/// Opens or closes the element at `selector`, with everything in it if
/// `all`, or shows more of its children.
fn branch(widget: &impl IsA<gtk4::Widget>, selector: &str, op: &str, all: bool) {
    let _ = widget.activate_action(
        "elements.branch",
        Some(&(selector.to_owned(), op.to_owned(), all).to_variant()),
    );
}

fn nth(rows: &gtk4::Box, index: usize) -> Option<gtk4::Widget> {
    rows.observe_children()
        .item(index as u32)
        .and_downcast::<gtk4::Widget>()
}

/// The index of the row with the keyboard focus.
fn focused(rows: &gtk4::Box) -> Option<usize> {
    if !rows.state_flags().contains(gtk4::StateFlags::FOCUS_WITHIN) {
        return None;
    }
    let mut row = rows.focus_child()?;
    let mut index = 0;
    while let Some(previous) = row.prev_sibling() {
        row = previous;
        index += 1;
    }
    Some(index)
}

impl Tree {
    pub(super) fn new(rows: &gtk4::Box) -> Self {
        Self {
            rows: rows.downgrade(),
            lines: Rc::default(),
            colors: Rc::default(),
        }
    }

    /// Draws the lines `tree.js` gave. The focused row and the scroll position
    /// stay; a new selection is scrolled into view.
    pub(super) fn show(&self, data: &Value) {
        let Some(rows) = self.rows.upgrade() else {
            return;
        };
        let rows = &rows;
        let new = data.as_array().cloned().unwrap_or_default();
        let place = |line: &Value| (line["kind"].clone(), line["selector"].clone());
        let current = |lines: &[Value]| lines.iter().position(|line| line["current"] == true);
        let old = self.lines.replace(new.clone());
        let focus = focused(rows)
            .and_then(|index| old.get(index))
            .and_then(|line| new.iter().position(|other| place(other) == place(line)));
        let moved = current(&new)
            .filter(|&index| current(&old).map(|i| place(&old[i])) != Some(place(&new[index])));
        let colors = Colors::of(rows);
        let repaint = self.colors.replace(Some(colors)) != Some(colors);
        // Most changes touch a few lines of many: the rows before and after
        // them stay.
        let same = |(a, b): &(&Value, &Value)| !repaint && a == b;
        let before = old.iter().zip(&new).take_while(same).count();
        let after = old[before..]
            .iter()
            .rev()
            .zip(new[before..].iter().rev())
            .take_while(same)
            .count();
        let mut above = before.checked_sub(1).and_then(|index| nth(rows, index));
        for _ in before..old.len() - after {
            let next = above
                .as_ref()
                .map_or_else(|| rows.first_child(), WidgetExt::next_sibling);
            if let Some(next) = next {
                rows.remove(&next);
            }
        }
        for line in &new[before..new.len() - after] {
            let row = row(line, &colors);
            rows.insert_child_after(&row, above.as_ref());
            above = Some(row.upcast());
        }
        if let Some(row) = focus.and_then(|index| nth(rows, index)) {
            row.grab_focus();
        }
        if let Some(row) = moved.and_then(|index| nth(rows, index)) {
            // The rows have no size until the next frame.
            let row = row.downgrade();
            glib::idle_add_local_full(glib::Priority::LOW, move || {
                if let Some(row) = row.upgrade()
                    && let Some(view) = row
                        .ancestor(gtk4::Viewport::static_type())
                        .and_downcast::<gtk4::Viewport>()
                {
                    view.scroll_to(&row, None);
                }
                glib::ControlFlow::Break
            });
        }
    }

    /// Connects the rows to the panel: what a click and the arrow keys do, and
    /// the colors of a new theme.
    pub(super) fn install(
        &self,
        group: &gio::SimpleActionGroup,
        inspect: &Inspect,
        [selector, key, value]: [&gtk4::Entry; 3],
    ) {
        let Some(rows) = self.rows.upgrade() else {
            return;
        };
        let select = gio::SimpleAction::new("select", Some(glib::VariantTy::STRING));
        let (selector, key, value) = (selector.clone(), key.clone(), value.clone());
        select.connect_activate(move |_, path| {
            if let Some(path) = path.and_then(|path| path.str()) {
                key.set_text("");
                value.set_text("");
                selector.set_text(path);
                selector.emit_activate();
            }
        });
        group.add_action(&select);
        let open = gio::SimpleAction::new(
            "branch",
            Some(&<(String, String, bool)>::static_variant_type()),
        );
        let run = Rc::downgrade(inspect);
        open.connect_activate(move |_, target| {
            if let Some((selector, op, all)) =
                target.and_then(|target| target.get::<(String, String, bool)>())
                && let Some(run) = run.upgrade()
            {
                run(
                    "branch",
                    json!({"selector": selector, "op": op, "all": all}),
                );
            }
        });
        group.add_action(&open);

        let keys = gtk4::EventControllerKey::new();
        let tree = self.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            let opening = match key {
                gtk4::gdk::Key::Right | gtk4::gdk::Key::KP_Right => true,
                gtk4::gdk::Key::Left | gtk4::gdk::Key::KP_Left => false,
                _ => return glib::Propagation::Proceed,
            };
            let Some(rows) = tree.rows.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let Some(index) = focused(&rows) else {
                return glib::Propagation::Proceed;
            };
            let lines = tree.lines.borrow().clone();
            let Some(line) = lines.get(index) else {
                return glib::Propagation::Proceed;
            };
            let all = state.contains(gtk4::gdk::ModifierType::ALT_MASK);
            let selector = string(&line["selector"]);
            let to = if line["open"] == !opening {
                branch(&rows, selector, if opening { "open" } else { "close" }, all);
                None
            } else if opening {
                Some(index + 1)
            } else {
                // The element the line is in.
                lines[..index]
                    .iter()
                    .rposition(|other| other["depth"].as_u64() < line["depth"].as_u64())
            };
            if let Some(row) = to.and_then(|index| nth(&rows, index)) {
                row.grab_focus();
            }
            glib::Propagation::Stop
        });
        rows.add_controller(keys);

        let style = adw::StyleManager::default();
        let tree = self.clone();
        let repaint = move || {
            // The new colors are there once the style sheets are loaded.
            let tree = tree.clone();
            glib::idle_add_local_once(move || {
                let lines = Value::Array(tree.lines.borrow().clone());
                tree.show(&lines);
            });
        };
        let again = repaint.clone();
        let handlers = Cell::new(Some([
            style.connect_dark_notify(move |_| repaint()),
            style.connect_accent_color_notify(move |_| again()),
        ]));
        rows.connect_destroy(move |_| {
            for handler in handlers.take().into_iter().flatten() {
                style.disconnect(handler);
            }
        });
    }
}
