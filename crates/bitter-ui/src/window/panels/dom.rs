use super::*;

pub(super) fn install(view: &TabView, page: &gtk4::Box, controls: &gtk4::Box, inspect: &Inspect) {
    // WebKit otherwise discards the isolated world between evaluations.
    let pin = webkit6::UserScript::for_world(
        "void 0",
        webkit6::UserContentInjectedFrames::TopFrame,
        webkit6::UserScriptInjectionTime::Start,
        INSPECTION_WORLD,
        &[],
        &[],
    );
    view.content.add_script(&pin);
    let manager = view.content.downgrade();
    page.connect_destroy(move |_| {
        if let Some(manager) = manager.upgrade() {
            manager.remove_script(&pin);
        }
    });
    let toggle = gtk4::ToggleButton::builder()
        .label("DOM")
        .tooltip_text(crate::i18n::tr("Edit the selected element"))
        .build();
    toggle.set_widget_name("dom-toggle");
    controls.append(&toggle);
    let bar = toolbar();
    let tag = gtk4::Entry::builder()
        .text("div")
        .width_chars(5)
        .max_length(32)
        .tooltip_text(crate::i18n::tr("New child tag"))
        .build();
    tag.set_widget_name("dom-tag");
    let text = gtk4::Entry::builder()
        .placeholder_text(crate::i18n::tr("Text for new child or selected leaf"))
        .width_chars(12)
        .hexpand(true)
        .max_length(4096)
        .build();
    text.set_widget_name("dom-text");
    bar.append(&tag);
    bar.append(&text);
    for (op, icon, title) in [
        ("add", "list-add-symbolic", "Append child"),
        (
            "text",
            "document-edit-symbolic",
            "Replace text of selected leaf",
        ),
        ("up", "go-up-symbolic", "Move before previous sibling"),
        ("down", "go-down-symbolic", "Move after next sibling"),
        ("remove", "user-trash-symbolic", "Delete selected element"),
        ("undo", "edit-undo-symbolic", "Undo DOM edit"),
    ] {
        let button = icon_button(icon, title);
        button.set_widget_name(&format!("dom-{op}"));
        let (run, tag, text) = (inspect.clone(), tag.clone(), text.clone());
        button.connect_clicked(move |_| {
            run(
                "dom",
                json!({"op":op,"tag":tag.text().as_str(),"text":text.text().as_str()}),
            )
        });
        bar.append(&button);
    }
    let strip = scrolling(&bar);
    toggle
        .bind_property("active", &strip, "visible")
        .sync_create()
        .build();
    page.append(&strip);
}
