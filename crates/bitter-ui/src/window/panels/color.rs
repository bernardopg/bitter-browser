//! A draft color lives in the toolbar. Only Apply writes an inline style.
use super::*;

pub(super) fn pixel(texture: Option<&gtk4::gdk::Texture>, x: f64, y: f64) -> Option<[u8; 3]> {
    if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
        return None;
    }
    #[allow(deprecated)]
    let image = gtk4::gdk::pixbuf_get_from_texture(texture?)?;
    let row = (y * f64::from(image.height())) as usize;
    let col = (x * f64::from(image.width())) as usize;
    let offset = row * image.rowstride() as usize + col * image.n_channels() as usize;
    image
        .read_pixel_bytes()
        .as_ref()
        .get(offset..offset + 3)?
        .try_into()
        .ok()
}

type Channels = [gtk4::Scale; 4];

fn sampler(view: &Rc<TabView>, channels: &Channels, status: &gtk4::Label) -> gtk4::ToggleButton {
    let pick = gtk4::ToggleButton::builder()
        .label(crate::i18n::tr("Sample"))
        .tooltip_text(crate::i18n::tr("Pick a pixel from the visible page"))
        .build();
    pick.set_widget_name("color-sample");
    let layer = RefCell::new(None::<gtk4::DrawingArea>);
    let weak = Rc::downgrade(view);
    let channels = channels.clone();
    let status = status.clone();
    pick.connect_toggled(move |pick| {
        let Some(view) = weak.upgrade() else { return };
        if let Some(area) = layer.take() {
            view.root.remove_overlay(&area);
        }
        status.set_text("");
        if !pick.is_active() {
            return;
        }
        let Some(rect) = view
            .web
            .compute_bounds(&view.root)
            .filter(|r| r.width() > 0. && r.height() > 0.)
        else {
            pick.set_active(false);
            status.set_text(crate::i18n::tr("Page unavailable"));
            return;
        };
        let area = gtk4::DrawingArea::builder()
            .halign(gtk4::Align::Start)
            .valign(gtk4::Align::Start)
            .margin_start(rect.x() as i32)
            .margin_top(rect.y() as i32)
            .content_width(rect.width() as i32)
            .content_height(rect.height() as i32)
            .build();
        area.set_widget_name("color-surface");
        area.set_cursor_from_name(Some("crosshair"));
        let click = gtk4::GestureClick::new();
        let button = pick.downgrade();
        let web = view.web.downgrade();
        let channels = channels.clone();
        let status = status.clone();
        let surface = area.downgrade();
        click.connect_released(move |_, _, x, y| {
            let (Some(web), Some(button)) = (web.upgrade(), button.upgrade()) else {
                return;
            };
            let (x, y) = (x / f64::from(web.width()), y / f64::from(web.height()));
            let (channels, status, surface) = (channels.clone(), status.clone(), surface.clone());
            glib::spawn_future_local(async move {
                let texture = web
                    .snapshot_future(
                        webkit6::SnapshotRegion::Visible,
                        webkit6::SnapshotOptions::NONE,
                    )
                    .await
                    .ok();
                if surface.upgrade().is_none_or(|s| s.parent().is_none()) {
                    return;
                }
                button.set_active(false);
                if let Some(rgb) = pixel(texture.as_ref(), x, y) {
                    for (channel, value) in channels.iter().zip(rgb) {
                        channel.set_value(value.into());
                    }
                } else {
                    status.set_text(crate::i18n::tr("Sample unavailable"));
                }
            });
        });
        area.add_controller(click);
        view.root.add_overlay(&area);
        layer.replace(Some(area));
    });
    pick.connect_unmap(|pick| pick.set_active(false));
    pick
}

pub(super) fn install(
    view: &Rc<TabView>,
    page: &gtk4::Box,
    selector: &gtk4::Entry,
    key: &gtk4::Entry,
    value: &gtk4::Entry,
    group: &gio::SimpleActionGroup,
) {
    let bar = toolbar();
    let chip = gtk4::DrawingArea::builder()
        .content_width(32)
        .content_height(20)
        .valign(gtk4::Align::Center)
        .build();
    bar.append(&chip);
    let channels = ["R", "G", "B", "A"].map(|name| {
        bar.append(&gtk4::Label::new(Some(name)));
        let scale = gtk4::Scale::with_range(
            gtk4::Orientation::Horizontal,
            0.,
            if name == "A" { 1. } else { 255. },
            if name == "A" { 0.001 } else { 1. },
        );
        scale.set_digits(if name == "A" { 3 } else { 0 });
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.set_width_request(64);
        scale.set_widget_name(&format!("color-{name}"));
        bar.append(&scale);
        scale
    });
    let status = gtk4::Label::new(None);
    let pick = sampler(view, &channels, &status);
    bar.append(&pick);
    bar.append(&status);
    let cancel = gtk4::Button::with_label(crate::i18n::tr("Cancel"));
    let apply = gtk4::Button::with_label(crate::i18n::tr("Apply"));
    cancel.set_widget_name("color-cancel");
    apply.set_widget_name("color-apply");
    apply.add_css_class("suggested-action");
    bar.append(&cancel);
    bar.append(&apply);
    let strip = scrolling(&bar);
    strip.set_widget_name("color-editor");
    strip.set_visible(false);
    page.append(&strip);
    let weak = strip.downgrade();
    value.connect_activate(move |_| {
        if let Some(strip) = weak.upgrade() {
            strip.set_visible(false)
        }
    });
    let weak = strip.downgrade();
    let id = Cell::new(Some(view.web.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Started
            && let Some(strip) = weak.upgrade()
        {
            strip.set_visible(false);
        }
    })));
    let web = view.web.downgrade();
    strip.connect_destroy(move |_| {
        if let (Some(web), Some(id)) = (web.upgrade(), id.take()) {
            web.disconnect(id);
        }
    });
    let original = Rc::new(RefCell::new(String::new()));
    let draft = Rc::new(Cell::new([0., 0., 0., 1.]));
    let color = draft.clone();
    chip.set_draw_func(move |_, cr, w, h| {
        for i in 0..w / 5 + 1 {
            for j in 0..h / 5 + 1 {
                let c = if (i + j) % 2 == 0 { 0.65 } else { 0.95 };
                cr.set_source_rgb(c, c, c);
                cr.rectangle((i * 5).into(), (j * 5).into(), 5., 5.);
                let _ = cr.fill();
            }
        }
        let [r, g, b, a] = color.get();
        cr.set_source_rgba(r / 255., g / 255., b / 255., a);
        let _ = cr.paint();
    });
    let changing = Rc::new(Cell::new(false));
    for (i, channel) in channels.iter().enumerate() {
        let (changing, chip, draft, original, value) = (
            changing.clone(),
            chip.clone(),
            draft.clone(),
            original.clone(),
            value.clone(),
        );
        channel.connect_value_changed(move |channel| {
            if changing.get() {
                return;
            }
            let mut next = draft.get();
            next[i] = if i == 3 {
                channel.value()
            } else {
                channel.value().round()
            };
            draft.set(next);
            chip.queue_draw();
            let [r, g, b, a] = next;
            let suffix = if original.borrow().ends_with(" !important") {
                " !important"
            } else {
                ""
            };
            value.set_text(&format!("rgba({r}, {g}, {b}, {a:.3}){suffix}"));
        });
    }
    let action = gio::SimpleAction::new("color", None);
    let (input, saved, editor) = (value.clone(), original.clone(), strip.downgrade());
    action.connect_activate(move |_, _| {
        let Some(strip) = editor.upgrade() else {
            return;
        };
        let raw = input.text();
        let Ok(color) = gtk4::gdk::RGBA::parse(raw.trim_end_matches(" !important")) else {
            strip.set_visible(false);
            return;
        };
        saved.replace(raw.to_string());
        let values = [
            f64::from(color.red() * 255.).round(),
            f64::from(color.green() * 255.).round(),
            f64::from(color.blue() * 255.).round(),
            f64::from(color.alpha()),
        ];
        draft.set(values);
        changing.set(true);
        for (channel, v) in channels.iter().zip(values) {
            channel.set_value(v);
        }
        changing.set(false);
        chip.queue_draw();
        status.set_text("");
        strip.set_visible(true);
    });
    group.add_action(&action);
    for field in [selector, key] {
        let weak = strip.downgrade();
        field.connect_changed(move |_| {
            if let Some(strip) = weak.upgrade() {
                strip.set_visible(false);
            }
        });
    }
    let weak = strip.downgrade();
    let input = value.clone();
    cancel.connect_clicked(move |_| {
        input.set_text(&original.borrow());
        if let Some(strip) = weak.upgrade() {
            strip.set_visible(false);
        }
    });
    let weak = strip.downgrade();
    let input = value.clone();
    apply.connect_clicked(move |_| {
        if let Some(strip) = weak.upgrade() {
            strip.set_visible(false);
        }
        input.emit_activate();
    });
}
