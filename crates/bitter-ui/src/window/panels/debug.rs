//! Debug messages from the tab recorder. No second engine frontend.
use super::*;
use crate::i18n::tr;

pub(super) fn named(root: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = named(&widget, name) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

pub(in crate::window) fn open(stack: &gtk4::Stack, source: &str) {
    if let Some(filter) = named(stack.upcast_ref(), "debug-filter").and_downcast::<gtk4::Entry>() {
        filter.set_text(source);
        stack.set_visible_child_name("debug");
        filter.emit_activate();
    }
}
pub(super) fn clear(stack: &gtk4::Stack) {
    if let Some(filter) = named(stack.upcast_ref(), "debug-filter").and_downcast::<gtk4::Entry>() {
        filter.set_text("");
    }
    if let Some(text) = named(stack.upcast_ref(), "debug-output").and_downcast::<gtk4::TextView>() {
        show(&text, "");
    }
}

pub(super) fn panel(log: &Rc<AgentLog>) -> gtk4::Box {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let bar = toolbar();
    bar.set_widget_name("debug-tools");
    // What the source tools take the place of.
    let messages = gtk4::Box::builder().spacing(3).hexpand(true).build();
    messages.set_widget_name("debug-messages");
    let filter = gtk4::Entry::builder()
        .hexpand(true)
        .placeholder_text(tr("Filter by source or message"))
        .build();
    filter.set_widget_name("debug-filter");
    crate::a11y::name(&filter, tr("Filter by source or message"));
    let refresh = icon_button("view-refresh-symbolic", "Refresh");
    let errors = gtk4::CheckButton::with_label(tr("Errors only"));
    messages.append(&filter);
    messages.append(&errors);
    messages.append(&refresh);
    bar.append(&messages);
    page.append(&bar);
    let (scroll, text) = output("Messages");
    text.set_widget_name("debug-output");
    page.append(&scroll);
    let log = log.clone();
    let output = text.downgrade();
    let only = errors.downgrade();
    filter.connect_activate(move |field| {
        let (Some(text), Some(only)) = (output.upgrade(), only.upgrade()) else {
            return;
        };
        let query = field.text().to_lowercase();
        let mut lines = String::new();
        for message in log.console.list(false).0.iter().rev() {
            if only.is_active() && message.level != "error" {
                continue;
            }
            if !message.source.to_lowercase().contains(&query)
                && !message.text.to_lowercase().contains(&query)
            {
                continue;
            }
            lines.push_str(&format!(
                "[{}] {}\n{}\n\n",
                super::super::console_panel::level_word(&message.level),
                message.source,
                message.text
            ));
        }
        show(
            &text,
            if lines.is_empty() {
                tr("No matching messages")
            } else {
                &lines
            },
        );
    });
    let entry = filter.clone();
    refresh.connect_clicked(move |_| entry.emit_activate());
    let entry = filter.clone();
    errors.connect_toggled(move |_| entry.emit_activate());
    page.connect_map(move |_| filter.emit_activate());
    page
}

pub(in crate::window) fn pick_element(view: &TabView) {
    if let Some(panels) = view.panels.borrow().as_ref()
        && let Some(button) =
            named(panels.stack.upcast_ref(), "element-picker").and_downcast::<gtk4::ToggleButton>()
    {
        button.set_active(!button.is_active());
    }
}

pub(super) fn install_picker(view: &Rc<TabView>, bar: &gtk4::Box, selector: &gtk4::Entry) {
    let button = gtk4::ToggleButton::builder()
        .icon_name("find-location-symbolic")
        .tooltip_text(tr("Inspect Element"))
        .build();
    button.set_widget_name("element-picker");
    bar.append(&button);
    let weak = Rc::downgrade(view);
    let selector = selector.downgrade();
    let layer = RefCell::new(None::<gtk4::DrawingArea>);
    button.connect_toggled(move |button| {
        let Some(view) = weak.upgrade() else { return };
        if let Some(area) = layer.take() {
            view.root.remove_overlay(&area)
        }
        if !button.is_active() {
            return;
        }
        let area = gtk4::DrawingArea::new();
        area.set_widget_name("element-picker-surface");
        area.set_cursor_from_name(Some("crosshair"));
        let web = view.web.downgrade();
        area.add_tick_callback(move |area, _| {
            let Some(web) = web.upgrade() else {
                return glib::ControlFlow::Break;
            };
            area.set_size_request(web.width(), web.height());
            glib::ControlFlow::Continue
        });
        area.set_halign(gtk4::Align::Start);
        area.set_valign(gtk4::Align::Start);
        let click = gtk4::GestureClick::new();
        let weak = button.downgrade();
        let web = view.web.downgrade();
        let selector = selector.clone();
        click.connect_released(move |_, _, x, y| {
            let (Some(button), Some(web)) = (weak.upgrade(), web.upgrade()) else {
                return;
            };
            button.set_active(false);
            let coords = json!([x / web.width() as f64, y / web.height() as f64]);
            let js = format!(
                r#"(([x,y])=>{{
                let el=document.elementFromPoint(x*innerWidth,y*innerHeight), path=[];
                while(el && path.length<128){{
                    let i=1;
                    for(let p=el.previousElementSibling;p;p=p.previousElementSibling)i++;
                    path.unshift(':nth-child('+i+')');
                    el=el.parentElement;
                }}
                return el?'':path.join(' > ');
            }})({coords})"#
            );
            let selector = selector.clone();
            let uri = web.uri();
            let current = web.downgrade();
            web.evaluate_javascript(
                &js,
                Some(INSPECTION_WORLD),
                None,
                gio::Cancellable::NONE,
                move |result| {
                    if let Ok(value) = result
                        && let Some(entry) = selector.upgrade()
                        && current.upgrade().is_some_and(|web| web.uri() == uri)
                    {
                        let path = value.to_str();
                        if !path.is_empty() {
                            entry.set_text(&path);
                            entry.emit_activate();
                        }
                    }
                },
            );
        });
        area.add_controller(click);
        view.root.add_overlay(&area);
        layer.replace(Some(area));
    });
    button.connect_unmap(|button| button.set_active(false));
}
