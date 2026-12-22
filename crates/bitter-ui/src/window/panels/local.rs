//! One local inspector per inspected view. No listener or target discovery.
use super::*;
use crate::i18n::tr;
use std::cell::RefCell;

struct Attachment {
    web: glib::WeakRef<webkit6::WebView>,
    settings: webkit6::Settings,
    inspector: webkit6::WebInspector,
    signals: Vec<glib::SignalHandlerId>,
    host: gtk4::Box,
}
impl Drop for Attachment {
    fn drop(&mut self) {
        if let Some(child) = self.host.first_child() {
            self.host.remove(&child);
        }
        self.inspector.close();
        for id in self.signals.drain(..) {
            self.inspector.disconnect(id);
        }
        if let Some(web) = self.web.upgrade() {
            web.set_settings(&self.settings);
        }
    }
}
fn attach(web: &webkit6::WebView, host: &gtk4::Box) -> Option<Attachment> {
    let settings = webkit6::prelude::WebViewExt::settings(web)?;
    // The regular settings are shared by every tab. Mirror changes while
    // enabling inspector extras on this page alone.
    let local = webkit6::Settings::new();
    for prop in settings.list_properties().iter() {
        let flags = prop.flags();
        if flags.contains(glib::ParamFlags::READWRITE)
            && !flags.contains(glib::ParamFlags::CONSTRUCT_ONLY)
            && prop.name() != "enable-developer-extras"
            && !flags.contains(glib::ParamFlags::DEPRECATED)
        {
            settings
                .bind_property(prop.name(), &local, prop.name())
                .sync_create()
                .build();
        }
    }
    local.set_enable_developer_extras(true);
    web.set_settings(&local);
    let Some(inspector) = web.inspector() else {
        web.set_settings(&settings);
        return None;
    };
    let target = host.downgrade();
    let mount = move |i: &webkit6::WebInspector| {
        if let (Some(host), Some(widget)) = (target.upgrade(), i.web_view())
            && widget.parent().is_none()
        {
            widget.set_vexpand(true);
            widget.set_hexpand(true);
            host.append(&widget);
            widget.set_visible(true);
        }
        true
    };
    let signals = vec![
        inspector.connect_open_window(mount.clone()),
        inspector.connect_attach(mount.clone()),
        inspector.connect_bring_to_front(mount.clone()),
        inspector.connect_detach(|_| true),
    ];
    inspector.show();
    mount(&inspector);
    Some(Attachment {
        web: web.downgrade(),
        settings,
        inspector,
        signals,
        host: host.clone(),
    })
}

pub(super) fn install(view: &Rc<TabView>, stack: &gtk4::Stack) -> Rc<dyn std::any::Any> {
    let state = Rc::new(RefCell::new(None::<Attachment>));
    if !crate::local_inspector::available() || std::env::var_os("BITTER_DEBUG_PROJECT").is_some() {
        return state;
    }
    let debug = stack
        .child_by_name("debug")
        .and_downcast::<gtk4::Box>()
        .unwrap();
    let perf = stack
        .child_by_name("performance")
        .and_downcast::<gtk4::Box>()
        .unwrap();
    let host = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    host.set_vexpand(true);
    host.set_visible(false);
    let switch = gtk4::ToggleButton::with_label(tr("Sources"));
    switch.set_widget_name("local-debugger");
    let start = gtk4::Button::with_label(tr("CPU and memory"));
    start.set_widget_name("local-profiler");
    let book = stack.downgrade();
    let toggle = switch.clone();
    start.connect_clicked(move |_| {
        if let Some(s) = book.upgrade() {
            s.set_visible_child_name("debug");
            toggle.set_active(true);
        }
    });
    // The buttons stay beside the panel's own tools, which the source
    // tools take the place of.
    let mut original: Vec<gtk4::Widget> = debug::named(debug.upcast_ref(), "debug-messages")
        .into_iter()
        .collect();
    let mut child = debug.first_child().and_then(|bar| bar.next_sibling());
    while let Some(widget) = child {
        child = widget.next_sibling();
        original.push(widget);
    }

    for (page, tools, button) in [
        (&debug, "debug-tools", switch.upcast_ref::<gtk4::Widget>()),
        (&perf, "performance-tools", start.upcast_ref()),
    ] {
        let row = debug::named(page.upcast_ref(), tools)
            .and_downcast::<gtk4::Box>()
            .expect("the panel has a toolbar");
        button.set_halign(gtk4::Align::End);
        button.set_hexpand(true);
        // Before the button that opens a local project.
        let project = row.last_child();
        if let Some(project) = &project {
            project.set_hexpand(false);
        }
        row.insert_child_after(
            button,
            project.and_then(|project| project.prev_sibling()).as_ref(),
        );
    }
    debug.insert_child_after(&host, debug.first_child().as_ref());
    let web = view.web.downgrade();
    let weak = Rc::downgrade(&state);
    switch.connect_toggled(move |button| {
        let Some(state) = weak.upgrade() else { return };
        if button.is_active() {
            *state.borrow_mut() = web.upgrade().and_then(|w| attach(&w, &host));
        } else {
            state.borrow_mut().take();
        }
        let active = state.borrow().is_some();
        host.set_visible(active);
        for child in &original {
            child.set_visible(!active);
        }
    });
    state
}
