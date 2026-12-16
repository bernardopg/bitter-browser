//! Measures the contrast of text the way GTK draws it (tests only).
//!
//! A widget's window is rendered to GSK render nodes, and the color of each
//! text node is composited over the color nodes drawn beneath it. The ratio
//! is therefore exact: it does not depend on antialiasing or on the fonts of
//! the machine. The checks of `.secondary-text` use it in the light and the
//! dark style, on rows that are normal, hovered and selected
//! (branding/README.md, "Secondary text").

use gtk4::{graphene, gsk, prelude::*};
use libadwaita as adw;
use std::time::Duration;

/// WCAG 2.2, success criterion 1.4.3: text and images of text.
pub const MINIMUM: f64 = 4.5;

/// The contrast of one label, as drawn.
#[derive(Debug, Clone)]
pub struct Measure {
    pub text: String,
    pub style: &'static str,
    pub state: &'static str,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub ratio: f64,
}

impl std::fmt::Display for Measure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        write!(
            f,
            "{:?} | {} | {} | {} on {} | {:.2}:1",
            self.text,
            self.style,
            self.state,
            hex(self.foreground),
            hex(self.background),
            self.ratio
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Color {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

impl Color {
    const CLEAR: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    fn from_rgba(rgba: &gtk4::gdk::RGBA, opacity: f64) -> Self {
        Self {
            r: f64::from(rgba.red()),
            g: f64::from(rgba.green()),
            b: f64::from(rgba.blue()),
            a: f64::from(rgba.alpha()) * opacity,
        }
    }

    /// `self` drawn over `below` (source over, straight alpha).
    fn over(self, below: Self) -> Self {
        let a = self.a + below.a * (1.0 - self.a);
        if a <= 0.0 {
            return Self::CLEAR;
        }
        let mix = |top: f64, bottom: f64| (top * self.a + bottom * below.a * (1.0 - self.a)) / a;
        Self {
            r: mix(self.r, below.r),
            g: mix(self.g, below.g),
            b: mix(self.b, below.b),
            a,
        }
    }

    fn from_bytes(bytes: [u8; 3]) -> Self {
        let channel = |byte: u8| f64::from(byte) / 255.0;
        Self {
            r: channel(bytes[0]),
            g: channel(bytes[1]),
            b: channel(bytes[2]),
            a: 1.0,
        }
    }

    fn clamped(self) -> Self {
        Self {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
            a: self.a.clamp(0.0, 1.0),
        }
    }

    fn luminance(self) -> f64 {
        let channel = |c: f64| {
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    fn bytes(self) -> [u8; 3] {
        let byte = |c: f64| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        [byte(self.r), byte(self.g), byte(self.b)]
    }
}

fn ratio(one: Color, other: Color) -> f64 {
    let (a, b) = (one.luminance(), other.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A scale and an offset: the only transforms a widget tree uses here.
#[derive(Clone, Copy)]
struct Affine {
    sx: f32,
    sy: f32,
    dx: f32,
    dy: f32,
}

impl Affine {
    const IDENTITY: Self = Self {
        sx: 1.0,
        sy: 1.0,
        dx: 0.0,
        dy: 0.0,
    };

    fn then(self, inner: Self) -> Self {
        Self {
            sx: self.sx * inner.sx,
            sy: self.sy * inner.sy,
            dx: self.sx * inner.dx + self.dx,
            dy: self.sy * inner.dy + self.dy,
        }
    }

    fn rect(self, rect: &graphene::Rect) -> graphene::Rect {
        graphene::Rect::new(
            self.sx * rect.x() + self.dx,
            self.sy * rect.y() + self.dy,
            self.sx * rect.width(),
            self.sy * rect.height(),
        )
    }
}

struct Paint {
    rect: graphene::Rect,
    color: Color,
    text: bool,
}

fn walk(
    node: &gsk::RenderNode,
    at: Affine,
    opacity: f64,
    clip: Option<graphene::Rect>,
    out: &mut Vec<Paint>,
) {
    use gsk::RenderNodeType as Kind;
    let clipped = |rect: graphene::Rect| match clip {
        Some(clip) => rect.intersection(&clip),
        None => Some(rect),
    };
    match node.node_type() {
        Kind::ContainerNode => {
            let node = node.downcast_ref::<gsk::ContainerNode>().unwrap();
            for index in 0..node.n_children() {
                walk(&node.child(index), at, opacity, clip, out);
            }
        }
        Kind::TransformNode => {
            let node = node.downcast_ref::<gsk::TransformNode>().unwrap();
            let transform = node.transform();
            assert!(
                transform.category() >= gsk::TransformCategory::_2dAffine,
                "a rotated or 3D transform in a widget tree"
            );
            let (sx, sy, dx, dy) = transform.to_affine();
            walk(
                &node.child(),
                at.then(Affine { sx, sy, dx, dy }),
                opacity,
                clip,
                out,
            );
        }
        Kind::OpacityNode => {
            let node = node.downcast_ref::<gsk::OpacityNode>().unwrap();
            let inner = opacity * f64::from(node.opacity());
            walk(&node.child(), at, inner, clip, out);
        }
        Kind::ClipNode => {
            let node = node.downcast_ref::<gsk::ClipNode>().unwrap();
            if let Some(clip) = clipped(at.rect(&node.clip())) {
                walk(&node.child(), at, opacity, Some(clip), out);
            }
        }
        Kind::RoundedClipNode => {
            let node = node.downcast_ref::<gsk::RoundedClipNode>().unwrap();
            if let Some(clip) = clipped(at.rect(node.clip().bounds())) {
                walk(&node.child(), at, opacity, Some(clip), out);
            }
        }
        Kind::DebugNode => {
            let node = node.downcast_ref::<gsk::DebugNode>().unwrap();
            walk(&node.child(), at, opacity, clip, out);
        }
        Kind::ShadowNode => {
            // The shadows are left out; the text above them is kept.
            let node = node.downcast_ref::<gsk::ShadowNode>().unwrap();
            walk(&node.child(), at, opacity, clip, out);
        }
        Kind::ColorNode => {
            let node = node.downcast_ref::<gsk::ColorNode>().unwrap();
            if let Some(rect) = clipped(at.rect(&node.bounds())) {
                out.push(Paint {
                    rect,
                    color: Color::from_rgba(&node.color(), opacity),
                    text: false,
                });
            }
        }
        Kind::TextNode => {
            let node = node.downcast_ref::<gsk::TextNode>().unwrap();
            if let Some(rect) = clipped(at.rect(&node.bounds())) {
                out.push(Paint {
                    rect,
                    color: Color::from_rgba(&node.color(), opacity),
                    text: true,
                });
            }
        }
        // Borders, box shadows, icons and gradients do not lie under text
        // in the places measured here.
        _ => {}
    }
}

fn contains(rect: &graphene::Rect, x: f32, y: f32) -> bool {
    x >= rect.x() && x <= rect.x() + rect.width() && y >= rect.y() && y <= rect.y() + rect.height()
}

/// Loads the browser's style sheet once and turns animations off, so a
/// change of style or state shows at once.
fn prepare() {
    thread_local! {
        static LOADED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    adw::init().unwrap();
    if !LOADED.replace(true) {
        crate::style::load();
    }
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }
}

/// Scrolls every scrolled window around `label` so that it is drawn.
fn reveal(label: &gtk4::Label) {
    let mut widget = label.parent();
    while let Some(current) = widget {
        if let Some(scrolled) = current.downcast_ref::<gtk4::ScrolledWindow>()
            && let Some(bounds) = label.compute_bounds(scrolled)
        {
            // The bounds are where the label is drawn now, from the top of
            // the visible part.
            let adjustment = scrolled.vadjustment();
            let page = adjustment.page_size();
            let top = f64::from(bounds.y());
            let bottom = top + f64::from(bounds.height());
            if top < 0.0 || bottom > page {
                adjustment.set_value(adjustment.value() + top - page / 3.0);
            }
        }
        widget = current.parent();
    }
}

/// Waits until the window has drawn two more frames, so that a change of
/// style or state has been applied.
fn redraw(widget: &gtk4::Widget) {
    let native = widget.native().expect("the widget is in a window");
    let native = native.upcast_ref::<gtk4::Widget>();
    let Some(clock) = native.frame_clock() else {
        crate::test_support::settle();
        return;
    };
    let start = clock.frame_counter();
    native.queue_draw();
    crate::test_support::wait_until(Duration::from_secs(2), || {
        native.queue_draw();
        clock.frame_counter() >= start + 2
    });
    crate::test_support::settle();
}

/// The contrast of `label` as its window draws it now.
pub fn measure(label: &gtk4::Label) -> (Color3, Color3, f64) {
    let native = label.native().expect("the label is in a window");
    let native = native.upcast_ref::<gtk4::Widget>();
    // GTK keeps no render node for a window itself, so its children are
    // drawn; the background they lie on must be theirs.
    let snapshot = gtk4::Snapshot::new();
    let mut child = native.first_child();
    while let Some(widget) = child {
        native.snapshot_child(&widget, &snapshot);
        child = widget.next_sibling();
    }
    let node = snapshot.to_node().expect("the window draws something");
    let mut paints = Vec::new();
    walk(&node, Affine::IDENTITY, 1.0, None, &mut paints);
    let bounds = label
        .compute_bounds(native)
        .expect("the label has a place in its window");
    let (index, text) = paints
        .iter()
        .enumerate()
        .filter(|(_, paint)| paint.text)
        .find(|(_, paint)| {
            let (x, y) = (
                paint.rect.x() + paint.rect.width() / 2.0,
                paint.rect.y() + paint.rect.height() / 2.0,
            );
            contains(&bounds, x, y)
        })
        .unwrap_or_else(|| panic!("no text drawn for the label {:?}", label.label()));
    let (x, y) = (
        text.rect.x() + text.rect.width() / 2.0,
        text.rect.y() + text.rect.height() / 2.0,
    );
    let background = paints[..index]
        .iter()
        .filter(|paint| !paint.text && contains(&paint.rect, x, y))
        .fold(Color::CLEAR, |below, paint| paint.color.over(below));
    assert!(
        background.a > 0.99,
        "the background under {:?} is not opaque: {background:?}",
        label.label()
    );
    let foreground = text.color.over(background);
    (
        Color3(foreground.bytes()),
        Color3(background.bytes()),
        ratio(foreground, background),
    )
}

/// A color as 8-bit sRGB.
#[derive(Debug, Clone, Copy)]
pub struct Color3(pub [u8; 3]);

fn secondary_labels(root: &gtk4::Widget, inside: bool, out: &mut Vec<gtk4::Label>) {
    let inside = inside || root.has_css_class("secondary-text");
    if inside
        && let Some(label) = root.downcast_ref::<gtk4::Label>()
        && label.is_drawable()
        && !label.label().is_empty()
    {
        out.push(label.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        secondary_labels(&widget, inside, out);
        child = widget.next_sibling();
    }
}

/// The states a list row can be drawn in: hovered when it can be
/// activated, selected when its list selects.
fn states_of(row: &gtk4::ListBoxRow) -> Vec<(&'static str, gtk4::StateFlags)> {
    use gtk4::StateFlags as Flags;
    let mut states = vec![("normal", Flags::empty())];
    let hover = row.is_activatable();
    let select = row.is_selectable()
        && row
            .parent()
            .and_downcast::<gtk4::ListBox>()
            .is_some_and(|list| list.selection_mode() != gtk4::SelectionMode::None);
    if hover {
        states.push(("hover", Flags::PRELIGHT));
    }
    if select {
        states.push(("selected", Flags::SELECTED));
    }
    if hover && select {
        states.push(("selected, hover", Flags::SELECTED | Flags::PRELIGHT));
    }
    states
}

/// Measures every drawn label that is, or lies inside, a widget with the
/// `secondary-text` class under `root`, in the light and the dark style,
/// and, inside a list row, with the row hovered and selected. `root` must
/// be shown in a window.
pub fn secondary_text(root: &impl IsA<gtk4::Widget>) -> Vec<Measure> {
    prepare();
    let root = root.upcast_ref::<gtk4::Widget>();
    redraw(root);
    let mut labels = Vec::new();
    secondary_labels(root, false, &mut labels);
    assert!(!labels.is_empty(), "no secondary text to measure");
    measure_all(root, &labels, false)
}

/// Measures `labels`, which lie under `root`, in the light and the dark
/// style, and inside a list row also hovered and selected.
///
/// With `resolved`, the text's color is the one GTK resolved for the label
/// (out-of-gamut channels clamped to sRGB), not the color of its text
/// node: GTK 4.24 gives the text nodes of colors such as `.success` in
/// another color state, which this module does not convert.
fn measure_all(root: &gtk4::Widget, labels: &[gtk4::Label], resolved: bool) -> Vec<Measure> {
    let manager = adw::StyleManager::default();
    let scheme = manager.color_scheme();
    let mut measures = Vec::new();
    for (style, forced) in [
        ("light", adw::ColorScheme::ForceLight),
        ("dark", adw::ColorScheme::ForceDark),
    ] {
        manager.set_color_scheme(forced);
        for label in labels {
            let row = label
                .ancestor(gtk4::ListBoxRow::static_type())
                .and_downcast::<gtk4::ListBoxRow>();
            let states = row
                .as_ref()
                .map_or_else(|| vec![("normal", gtk4::StateFlags::empty())], states_of);
            for (state, flags) in &states {
                if let Some(row) = &row {
                    row.set_state_flags(*flags, false);
                }
                reveal(label);
                redraw(label.upcast_ref());
                let (mut foreground, background, mut ratio) = measure(label);
                if resolved {
                    let below = Color::from_bytes(background.0);
                    let text = Color::from_rgba(&label.color(), 1.0).clamped().over(below);
                    foreground = Color3(text.bytes());
                    ratio = self::ratio(text, below);
                }
                if let Some(row) = &row {
                    row.unset_state_flags(*flags);
                }
                measures.push(Measure {
                    text: label.label().to_string(),
                    style,
                    state,
                    foreground: foreground.0,
                    background: background.0,
                    ratio,
                });
            }
        }
    }
    manager.set_color_scheme(scheme);
    redraw(root);
    measures
}

/// Fails unless every secondary text under `root` reaches [`MINIMUM`].
/// Prints the measures, which `--nocapture` shows.
pub fn assert_secondary_text_readable(place: &str, root: &impl IsA<gtk4::Widget>) {
    let measures = secondary_text(root);
    for measure in &measures {
        eprintln!("contrast | {place} | {measure}");
    }
    let low: Vec<_> = measures
        .iter()
        .filter(|measure| measure.ratio < MINIMUM)
        .map(ToString::to_string)
        .collect();
    assert!(low.is_empty(), "{place}: below {MINIMUM}:1: {low:#?}");
}

/// Fails unless each of `labels`, shown under `root`, reaches
/// [`MINIMUM`] in the light and the dark style, with the color GTK
/// resolved for each label. Prints the measures.
pub fn assert_readable(place: &str, root: &impl IsA<gtk4::Widget>, labels: &[gtk4::Label]) {
    prepare();
    let root = root.upcast_ref::<gtk4::Widget>();
    redraw(root);
    let measures = measure_all(root, labels, true);
    for measure in &measures {
        eprintln!("contrast | {place} | {measure}");
    }
    let low: Vec<_> = measures
        .iter()
        .filter(|measure| measure.ratio < MINIMUM)
        .map(ToString::to_string)
        .collect();
    assert!(low.is_empty(), "{place}: below {MINIMUM}:1: {low:#?}");
}

/// `child` in a box that draws the window's background. GTK keeps no
/// render node for a window itself, so [`measure`] does not see the
/// window's own background.
pub fn on_background(child: &impl IsA<gtk4::Widget>) -> gtk4::Widget {
    let background = gtk4::Box::builder().css_classes(["background"]).build();
    child.set_hexpand(true);
    child.set_vexpand(true);
    background.append(child);
    background.upcast()
}

/// Shows `child` in a window of its own, on the window's background.
pub fn in_window(child: &impl IsA<gtk4::Widget>) -> gtk4::Window {
    prepare();
    let window = gtk4::Window::builder()
        .default_width(480)
        .default_height(360)
        .child(&on_background(child))
        .build();
    window.present();
    let shown = window.clone();
    assert!(crate::test_support::wait_until(
        Duration::from_secs(5),
        || shown.is_mapped() && shown.width() > 0
    ));
    window
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::gtk_lock;

    #[test]
    fn ratios_follow_wcag() {
        let black = Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let white = Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        assert!((ratio(black, white) - 21.0).abs() < 1e-9);
        assert!((ratio(white, white) - 1.0).abs() < 1e-9);
        // libadwaita's light text (#000006 at 80%) dimmed to 55%: 3.2:1.
        let dimmed = Color {
            r: 0.0,
            g: 0.0,
            b: 6.0 / 255.0,
            a: 0.8 * 0.55,
        };
        let dimmed = dimmed.over(white);
        assert!(
            (ratio(dimmed, white) - 3.2).abs() < 0.05,
            "{}",
            ratio(dimmed, white)
        );
    }

    #[gtk4::test]
    fn dim_label_text_is_measured_below_the_minimum() {
        // The measure sees what libadwaita's .dim-label does to text.
        let _guard = gtk_lock();
        let label = gtk4::Label::builder()
            .label("Dimmed")
            .css_classes(["dim-label"])
            .build();
        let window = in_window(&label);
        let manager = adw::StyleManager::default();
        let scheme = manager.color_scheme();
        manager.set_color_scheme(adw::ColorScheme::ForceLight);
        redraw(label.upcast_ref());
        let (_, _, dimmed) = measure(&label);
        manager.set_color_scheme(scheme);
        window.destroy();
        assert!(dimmed < MINIMUM, "{dimmed}");
    }
}
