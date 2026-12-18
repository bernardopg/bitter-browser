//! The window layout around the page: the sidebar on the left and the
//! toolbar on top. Each one is docked, taking its own room, or floats over
//! the page and slides in when the pointer reaches its window edge
//! (auto-hide). The layout also sets the density of the browser controls,
//! which the style sheet reads from a class on the root widget.

use bitter_core::config::{Density, Preferences};
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// How long the pointer may stay away before a floating panel slides out.
const HIDE_DELAY: Duration = Duration::from_millis(350);
/// How deep the window edge is that reveals a floating panel, in pixels.
const EDGE: i32 = 6;

/// The parts of the preferences that shape the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub density: Density,
    pub auto_hide_sidebar: bool,
    pub auto_hide_toolbar: bool,
}

impl From<&Preferences> for Layout {
    fn from(preferences: &Preferences) -> Self {
        Self {
            density: preferences.density,
            auto_hide_sidebar: preferences.auto_hide_sidebar,
            auto_hide_toolbar: preferences.auto_hide_toolbar,
        }
    }
}

/// The style class for a density; the comfortable layout has none.
pub fn density_class(density: Density) -> Option<String> {
    (density != Density::Comfortable).then(|| format!("density-{}", density.key()))
}

/// A sidebar or the toolbar, with what makes it float.
struct Panel {
    revealer: gtk4::Revealer,
    /// Holds the panel; carries the `floating` class while it floats.
    frame: gtk4::Box,
    /// The window edge that reveals the floating panel.
    edge: gtk4::Box,
    motion: gtk4::EventControllerMotion,
    floating: Cell<bool>,
    /// Keeps the floating panel out while the pointer is elsewhere: it was
    /// opened from the keyboard. The pointer takes over when it enters.
    held: Cell<bool>,
    /// The keyboard focus is in the panel (the address bar): it stays out
    /// until the focus leaves, wherever the pointer goes meanwhile.
    focused: Cell<bool>,
    hide: RefCell<Option<glib::SourceId>>,
}

impl Panel {
    fn new(child: &gtk4::Widget, kind: &str, transition: gtk4::RevealerTransitionType) -> Self {
        let frame = gtk4::Box::builder()
            .css_classes([format!("{kind}-frame")])
            .build();
        frame.append(child);
        let revealer = gtk4::Revealer::builder()
            .transition_type(transition)
            .transition_duration(200)
            .child(&frame)
            .build();
        // A hidden floating panel lies over its window edge and must not
        // take the pointer from it.
        revealer.connect_reveal_child_notify(|revealer| {
            revealer.set_can_target(revealer.reveals_child());
        });
        let edge = gtk4::Box::builder()
            .css_classes(["reveal-edge"])
            .visible(false)
            .build();
        let motion = gtk4::EventControllerMotion::new();
        frame.add_controller(motion.clone());
        Self {
            revealer,
            frame,
            edge,
            motion,
            floating: Cell::new(false),
            held: Cell::new(false),
            focused: Cell::new(false),
            hide: RefCell::default(),
        }
    }

    fn cancel_hide(&self) {
        if let Some(source) = self.hide.take() {
            source.remove();
        }
    }

    fn show(&self) {
        self.cancel_hide();
        self.revealer.set_reveal_child(true);
    }

    /// Hides a floating panel at once.
    fn conceal(&self) {
        self.cancel_hide();
        self.held.set(false);
        self.focused.set(false);
        if self.floating.get() {
            self.revealer.set_reveal_child(false);
        }
    }

    /// Whether the floating panel must stay out: the pointer is over it, it
    /// is held, the keyboard focus is in it, or one of its menus or
    /// popovers is open.
    fn busy(&self) -> bool {
        self.held.get()
            || self.focused.get()
            || self.motion.contains_pointer()
            || has_open_popover(self.frame.upcast_ref())
    }
}

/// Whether a popover inside `widget` is open, such as a menu or the
/// address suggestions.
fn has_open_popover(widget: &gtk4::Widget) -> bool {
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if (widget.is::<gtk4::Popover>() && widget.is_visible()) || has_open_popover(&widget) {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Sidebar,
    Toolbar,
}

pub struct Chrome {
    /// The window content: the docked layout with the floating sidebar
    /// over it.
    root: gtk4::Overlay,
    /// The sidebar, when docked, and the page column.
    main: gtk4::Box,
    /// The page column with the floating toolbar over it.
    content: gtk4::Overlay,
    /// The toolbar, when docked, the loading line, the find bar and pages.
    column: gtk4::Box,
    sidebar: Panel,
    toolbar: Panel,
    layout: Cell<Layout>,
    fullscreen: Cell<bool>,
    /// Whether the docked sidebar shows (F9); kept while the sidebar floats.
    sidebar_open: Cell<bool>,
    hide_delay: Cell<Duration>,
}

impl Chrome {
    /// Lays out the browser. `pages` fills the rest of the window; the
    /// loading line sits under the toolbar and stays at the top of the page
    /// when the toolbar floats.
    pub fn new(
        sidebar: &gtk4::Widget,
        toolbar: &gtk4::Widget,
        progress: &gtk4::Widget,
        find: &gtk4::Widget,
        pages: &gtk4::Widget,
        sidebar_open: bool,
    ) -> Rc<Self> {
        let sidebar = Panel::new(sidebar, "sidebar", gtk4::RevealerTransitionType::SlideRight);
        sidebar.revealer.set_reveal_child(sidebar_open);
        sidebar.edge.set_halign(gtk4::Align::Start);
        sidebar.edge.set_width_request(EDGE);
        sidebar
            .edge
            .update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
                "Show sidebar",
            ))]);
        let toolbar = Panel::new(toolbar, "toolbar", gtk4::RevealerTransitionType::SlideDown);
        toolbar.revealer.set_reveal_child(true);
        toolbar.frame.set_orientation(gtk4::Orientation::Vertical);
        toolbar.edge.set_valign(gtk4::Align::Start);
        toolbar.edge.set_height_request(EDGE);
        toolbar
            .edge
            .update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
                "Show toolbar",
            ))]);

        let column = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        column.append(&toolbar.revealer);
        column.append(progress);
        column.append(find);
        column.append(pages);
        let content = gtk4::Overlay::builder()
            .child(&column)
            .hexpand(true)
            .build();
        content.add_overlay(&toolbar.edge);
        let main = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        main.append(&sidebar.revealer);
        main.append(&content);
        let root = gtk4::Overlay::builder().child(&main).build();
        root.add_overlay(&sidebar.edge);

        let chrome = Rc::new(Self {
            root,
            main,
            content,
            column,
            sidebar,
            toolbar,
            layout: Cell::default(),
            fullscreen: Cell::new(false),
            sidebar_open: Cell::new(sidebar_open),
            hide_delay: Cell::new(HIDE_DELAY),
        });
        for side in [Side::Sidebar, Side::Toolbar] {
            chrome.connect_panel(side);
        }
        chrome
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.root.upcast_ref()
    }

    fn panel(&self, side: Side) -> &Panel {
        match side {
            Side::Sidebar => &self.sidebar,
            Side::Toolbar => &self.toolbar,
        }
    }

    fn connect_panel(self: &Rc<Self>, side: Side) {
        let panel = self.panel(side);
        let reveal = gtk4::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        reveal.connect_enter(move |_, _, _| {
            if let Some(chrome) = weak.upgrade() {
                chrome.panel(side).show();
            }
        });
        panel.edge.add_controller(reveal);
        let weak = Rc::downgrade(self);
        panel.motion.connect_enter(move |_, _, _| {
            if let Some(chrome) = weak.upgrade() {
                let panel = chrome.panel(side);
                // The pointer takes over from the keyboard.
                panel.held.set(false);
                panel.cancel_hide();
            }
        });
        let weak = Rc::downgrade(self);
        panel.motion.connect_leave(move |_| {
            if let Some(chrome) = weak.upgrade() {
                chrome.schedule_hide(side);
            }
        });
    }

    /// Slides a floating panel out after a moment, unless the pointer comes
    /// back. A panel with an open menu waits for the menu to close.
    fn schedule_hide(self: &Rc<Self>, side: Side) {
        let panel = self.panel(side);
        if !panel.floating.get() {
            return;
        }
        panel.cancel_hide();
        let weak: Weak<Self> = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(self.hide_delay.get(), move || {
            let Some(chrome) = weak.upgrade() else {
                return;
            };
            let panel = chrome.panel(side);
            panel.hide.take();
            if has_open_popover(panel.frame.upcast_ref()) && !panel.held.get() {
                chrome.schedule_hide(side);
            } else if !panel.busy() {
                panel.revealer.set_reveal_child(false);
            }
        });
        panel.hide.replace(Some(source));
    }

    /// Applies the density and moves the sidebar and toolbar between their
    /// docked and floating places.
    pub fn apply(&self, layout: Layout) {
        let previous = self.layout.replace(layout);
        if let Some(class) = density_class(previous.density) {
            self.root.remove_css_class(&class);
        }
        if let Some(class) = density_class(layout.density) {
            self.root.add_css_class(&class);
        }
        if previous.auto_hide_sidebar != layout.auto_hide_sidebar {
            self.float_sidebar(layout.auto_hide_sidebar);
        }
        if previous.auto_hide_toolbar != layout.auto_hide_toolbar {
            self.float_toolbar(layout.auto_hide_toolbar);
        }
    }

    #[cfg(test)]
    pub fn layout(&self) -> Layout {
        self.layout.get()
    }

    fn float_sidebar(&self, floating: bool) {
        let panel = &self.sidebar;
        panel.conceal();
        panel.floating.set(floating);
        let revealer = &panel.revealer;
        if floating {
            self.main.remove(revealer);
            revealer.set_halign(gtk4::Align::Start);
            self.root.add_overlay(revealer);
            panel.frame.add_css_class("floating");
            revealer.set_reveal_child(false);
        } else {
            self.root.remove_overlay(revealer);
            revealer.set_halign(gtk4::Align::Fill);
            self.main.prepend(revealer);
            panel.frame.remove_css_class("floating");
            revealer.set_reveal_child(self.sidebar_open.get());
        }
        panel.edge.set_visible(floating && !self.fullscreen.get());
    }

    fn float_toolbar(&self, floating: bool) {
        let panel = &self.toolbar;
        panel.conceal();
        panel.floating.set(floating);
        let revealer = &panel.revealer;
        if floating {
            self.column.remove(revealer);
            revealer.set_valign(gtk4::Align::Start);
            self.content.add_overlay(revealer);
            panel.frame.add_css_class("floating");
            revealer.set_reveal_child(false);
        } else {
            self.content.remove_overlay(revealer);
            revealer.set_valign(gtk4::Align::Fill);
            self.column.prepend(revealer);
            panel.frame.remove_css_class("floating");
            revealer.set_reveal_child(true);
        }
        panel.edge.set_visible(floating && !self.fullscreen.get());
    }

    /// F9: shows or hides the docked sidebar and returns whether it now
    /// shows, to be remembered. A floating sidebar slides in until the
    /// pointer passes over it and leaves, or slides out; nothing is
    /// remembered then.
    pub fn toggle_sidebar(&self) -> Option<bool> {
        let panel = &self.sidebar;
        if panel.floating.get() {
            if panel.revealer.reveals_child() {
                panel.conceal();
            } else {
                panel.held.set(true);
                panel.show();
            }
            return None;
        }
        let open = !panel.revealer.reveals_child();
        panel.revealer.set_reveal_child(open);
        self.sidebar_open.set(open);
        Some(open)
    }

    /// Keeps a floating toolbar out while `widget` (the address bar) has
    /// the keyboard focus, so typing an address shows it.
    pub fn hold_toolbar_while_focused(
        self: &Rc<Self>,
        widget: &gtk4::Widget,
    ) -> gtk4::EventControllerFocus {
        let focus = gtk4::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_enter(move |_| {
            if let Some(chrome) = weak.upgrade()
                && chrome.toolbar.floating.get()
            {
                chrome.toolbar.held.set(true);
                chrome.toolbar.focused.set(true);
                chrome.toolbar.show();
            }
        });
        let weak = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            if let Some(chrome) = weak.upgrade() {
                chrome.toolbar.held.set(false);
                chrome.toolbar.focused.set(false);
                chrome.schedule_hide(Side::Toolbar);
            }
        });
        widget.add_controller(focus.clone());
        focus
    }

    /// Slides a floating toolbar in before its address bar takes the focus:
    /// a hidden toolbar cannot take it. The focus then holds it out.
    pub fn show_toolbar(&self) {
        if self.toolbar.floating.get() {
            self.toolbar.held.set(true);
            self.toolbar.show();
        }
    }

    /// Full screen hides the sidebar, the toolbar and their edges.
    pub fn set_fullscreen(&self, fullscreen: bool) {
        self.fullscreen.set(fullscreen);
        for panel in [&self.sidebar, &self.toolbar] {
            panel.conceal();
            panel.revealer.set_visible(!fullscreen);
            panel.edge.set_visible(panel.floating.get() && !fullscreen);
        }
    }

    #[cfg(test)]
    pub fn sidebar_shown(&self) -> bool {
        self.sidebar.revealer.is_visible() && self.sidebar.revealer.reveals_child()
    }

    #[cfg(test)]
    pub fn toolbar_shown(&self) -> bool {
        self.toolbar.revealer.is_visible() && self.toolbar.revealer.reveals_child()
    }
}

#[cfg(test)]
impl Chrome {
    fn set_hide_delay(&self, delay: Duration) {
        self.hide_delay.set(delay);
    }

    fn sidebar_floats(&self) -> bool {
        self.sidebar.revealer.parent().as_ref() == Some(self.root.upcast_ref())
    }

    fn toolbar_floats(&self) -> bool {
        self.toolbar.revealer.parent().as_ref() == Some(self.content.upcast_ref())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_support::{gtk_lock, settle, wait_until};

    struct Fixture {
        chrome: Rc<Chrome>,
        sidebar: gtk4::Box,
        focus: gtk4::EventControllerFocus,
        window: gtk4::Window,
    }

    fn fixture() -> Fixture {
        let sidebar = gtk4::Box::builder().width_request(200).build();
        // The tests send the focus signals by hand. A real focus would send
        // its own whenever the window gains or loses the display's focus,
        // which in a run of the whole suite depends on the tests before:
        // a real "leave" arrived in the middle of a test and hid the
        // toolbar (found on 2026-12-12). So the stand-in for the address
        // bar is a widget that never takes the focus; an entry does, in
        // its text, even when it is told not to.
        let address = gtk4::Label::new(Some("address"));
        let toolbar = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        toolbar.append(&address);
        let progress = gtk4::ProgressBar::new();
        let find = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let pages = gtk4::Button::builder()
            .label("page")
            .hexpand(true)
            .vexpand(true)
            .build();
        let chrome = Chrome::new(
            sidebar.upcast_ref(),
            toolbar.upcast_ref(),
            progress.upcast_ref(),
            find.upcast_ref(),
            pages.upcast_ref(),
            true,
        );
        chrome.set_hide_delay(Duration::from_millis(1));
        let focus = chrome.hold_toolbar_while_focused(address.upcast_ref());
        let window = gtk4::Window::builder()
            .default_width(900)
            .default_height(600)
            .child(chrome.widget())
            .build();
        window.present();
        settle();
        Fixture {
            chrome,
            sidebar,
            focus,
            window,
        }
    }

    fn auto_hide(sidebar: bool, toolbar: bool) -> Layout {
        Layout {
            auto_hide_sidebar: sidebar,
            auto_hide_toolbar: toolbar,
            ..Layout::default()
        }
    }

    #[test]
    fn density_classes_name_the_smaller_layouts() {
        assert_eq!(density_class(Density::Comfortable), None);
        assert_eq!(
            density_class(Density::Compact).as_deref(),
            Some("density-compact")
        );
        assert_eq!(
            density_class(Density::UltraCompact).as_deref(),
            Some("density-ultra-compact")
        );
        let preferences = Preferences {
            density: Density::Compact,
            auto_hide_toolbar: true,
            ..Preferences::default()
        };
        assert_eq!(
            Layout::from(&preferences),
            Layout {
                density: Density::Compact,
                auto_hide_sidebar: false,
                auto_hide_toolbar: true,
            }
        );
    }

    #[gtk4::test]
    fn density_sets_one_class_on_the_root() {
        let _guard = gtk_lock();
        let f = fixture();
        let root = f.chrome.widget();
        for density in Density::ALL {
            f.chrome.apply(Layout {
                density,
                ..Layout::default()
            });
            let classes: Vec<_> = root
                .css_classes()
                .into_iter()
                .filter(|class| class.starts_with("density-"))
                .map(|class| class.to_string())
                .collect();
            assert_eq!(
                classes,
                density_class(density).into_iter().collect::<Vec<_>>()
            );
        }
        assert_eq!(f.chrome.layout().density, Density::UltraCompact);
        f.window.destroy();
    }

    #[gtk4::test]
    fn docked_sidebar_toggles_and_is_remembered_while_floating() {
        let _guard = gtk_lock();
        let f = fixture();
        assert!(f.chrome.sidebar_shown() && f.chrome.toolbar_shown());
        assert_eq!(f.chrome.toggle_sidebar(), Some(false));
        assert!(!f.chrome.sidebar_shown());

        f.chrome.apply(auto_hide(true, false));
        assert!(f.chrome.sidebar_floats());
        assert!(f.sidebar.is_ancestor(f.chrome.widget()));
        assert!(!f.chrome.sidebar_shown());
        assert!(f.chrome.sidebar.edge.is_visible());
        assert!(f.chrome.sidebar.frame.has_css_class("floating"));
        // The hidden card leaves the window edge to the pointer.
        assert!(wait_until(Duration::from_secs(2), || f
            .chrome
            .sidebar
            .edge
            .height()
            > 0));
        assert!(!f.chrome.sidebar.revealer.can_target());
        let picked = f
            .chrome
            .widget()
            .pick(2.0, 200.0, gtk4::PickFlags::DEFAULT)
            .expect("a widget at the edge");
        assert!(picked.has_css_class("reveal-edge"), "{picked:?}");
        // F9 slides the floating sidebar in and out without remembering it.
        assert_eq!(f.chrome.toggle_sidebar(), None);
        assert!(f.chrome.sidebar_shown());
        assert!(f.chrome.sidebar.revealer.can_target());
        assert_eq!(f.chrome.toggle_sidebar(), None);
        assert!(!f.chrome.sidebar_shown());

        // Docking again restores the hidden docked sidebar.
        f.chrome.apply(auto_hide(false, false));
        assert!(!f.chrome.sidebar_floats());
        assert!(!f.chrome.sidebar.edge.is_visible());
        assert!(!f.chrome.sidebar.frame.has_css_class("floating"));
        assert!(!f.chrome.sidebar_shown());
        assert_eq!(f.chrome.toggle_sidebar(), Some(true));
        assert!(f.chrome.sidebar_shown());
        f.window.destroy();
    }

    #[gtk4::test]
    fn floating_panels_show_at_their_edge_and_hide_when_left() {
        let _guard = gtk_lock();
        let f = fixture();
        f.chrome.apply(auto_hide(true, true));
        assert!(f.chrome.toolbar_floats());
        assert!(!f.chrome.toolbar_shown());
        for side in [Side::Sidebar, Side::Toolbar] {
            let panel = f.chrome.panel(side);
            // The pointer reaches the edge.
            panel.show();
            assert!(panel.revealer.reveals_child());
            f.chrome.schedule_hide(side);
            assert!(wait_until(Duration::from_secs(2), || !panel
                .revealer
                .reveals_child()));
        }

        // A keyboard peek stays until the pointer has been over the panel.
        f.chrome.toggle_sidebar();
        f.chrome.schedule_hide(Side::Sidebar);
        settle();
        std::thread::sleep(Duration::from_millis(5));
        settle();
        assert!(f.chrome.sidebar_shown());
        f.chrome.sidebar.held.set(false);
        f.chrome.schedule_hide(Side::Sidebar);
        assert!(wait_until(Duration::from_secs(2), || !f
            .chrome
            .sidebar_shown()));
        f.window.destroy();
    }

    #[gtk4::test]
    fn an_open_menu_keeps_the_floating_panel_out() {
        let _guard = gtk_lock();
        let f = fixture();
        f.chrome.apply(auto_hide(true, false));
        let popover = gtk4::Popover::builder()
            .child(&gtk4::Label::new(Some("menu")))
            .build();
        popover.set_parent(&f.sidebar);
        f.chrome.sidebar.show();
        settle();
        popover.popup();
        settle();
        assert!(has_open_popover(f.chrome.sidebar.frame.upcast_ref()));
        f.chrome.schedule_hide(Side::Sidebar);
        std::thread::sleep(Duration::from_millis(10));
        settle();
        assert!(f.chrome.sidebar_shown(), "hid with its menu open");
        popover.popdown();
        assert!(wait_until(Duration::from_secs(2), || !f
            .chrome
            .sidebar_shown()));
        popover.unparent();
        f.window.destroy();
    }

    #[gtk4::test]
    fn the_address_bar_holds_the_floating_toolbar() {
        let _guard = gtk_lock();
        let f = fixture();
        f.chrome.apply(auto_hide(false, true));
        assert!(!f.chrome.toolbar_shown());
        // Ctrl+L slides the toolbar in before the address bar takes the
        // focus. A headless window is never active, so the focus signals
        // are sent by hand.
        f.chrome.show_toolbar();
        f.focus.emit_by_name::<()>("enter", &[]);
        assert!(f.chrome.toolbar_shown());
        f.chrome.schedule_hide(Side::Toolbar);
        std::thread::sleep(Duration::from_millis(5));
        settle();
        assert!(f.chrome.toolbar_shown(), "hid while typing an address");
        // The pointer crosses the toolbar and leaves it: the address bar
        // still has the focus, so the toolbar stays. (It hid here, which
        // also failed this test whenever an earlier test had left the
        // pointer where the toolbar slides in; found on 2026-12-12.)
        f.chrome
            .toolbar
            .motion
            .emit_by_name::<()>("enter", &[&10.0_f64, &10.0_f64]);
        f.chrome.toolbar.motion.emit_by_name::<()>("leave", &[]);
        std::thread::sleep(Duration::from_millis(5));
        settle();
        assert!(
            f.chrome.toolbar_shown(),
            "hid when the pointer left, while typing an address"
        );
        // Focus moves to the page.
        f.focus.emit_by_name::<()>("leave", &[]);
        assert!(wait_until(Duration::from_secs(2), || !f
            .chrome
            .toolbar_shown()));
        // The address bar taking the focus by other means shows it too.
        f.focus.emit_by_name::<()>("enter", &[]);
        assert!(f.chrome.toolbar_shown());
        f.focus.emit_by_name::<()>("leave", &[]);
        assert!(wait_until(Duration::from_secs(2), || !f
            .chrome
            .toolbar_shown()));

        // A docked toolbar never hides.
        f.chrome.apply(auto_hide(false, false));
        assert!(!f.chrome.toolbar_floats());
        assert!(f.chrome.toolbar_shown());
        f.chrome.schedule_hide(Side::Toolbar);
        settle();
        assert!(f.chrome.toolbar_shown());
        f.window.destroy();
    }

    #[gtk4::test]
    fn full_screen_hides_panels_and_edges() {
        let _guard = gtk_lock();
        let f = fixture();
        f.chrome.apply(auto_hide(true, false));
        f.chrome.set_fullscreen(true);
        assert!(!f.chrome.sidebar_shown() && !f.chrome.toolbar_shown());
        assert!(!f.chrome.sidebar.edge.is_visible());
        // Floating while in full screen keeps the edge hidden.
        f.chrome.apply(auto_hide(true, true));
        assert!(!f.chrome.toolbar.edge.is_visible());
        f.chrome.set_fullscreen(false);
        assert!(f.chrome.sidebar.edge.is_visible() && f.chrome.toolbar.edge.is_visible());
        assert!(!f.chrome.sidebar_shown() && !f.chrome.toolbar_shown());
        f.chrome.apply(auto_hide(false, false));
        assert!(f.chrome.sidebar_shown() && f.chrome.toolbar_shown());
        f.window.destroy();
    }
}
