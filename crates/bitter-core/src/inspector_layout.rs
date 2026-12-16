//! Where a profile's Web Inspector goes: docked under the page or beside
//! it, how much of the tab it takes there, and the size of its own window.
//! The Bitter DevTools panels share the dock, its side and its size, and
//! the document also keeps which of them was shown last.

use crate::records::{load, save};
use crate::vault::Store;
use serde::{Deserialize, Serialize};
use std::io;

const VERSION: u32 = 1;
/// The share of the tab the inspector takes when nothing was saved.
pub const DEFAULT_SHARE: f64 = 0.38;
/// The inspector takes between these shares of the tab.
pub const MIN_SHARE: f64 = 0.12;
pub const MAX_SHARE: f64 = 0.85;
/// The window's size when nothing was saved, and its limits.
pub const DEFAULT_WINDOW: (i32, i32) = (1000, 700);
const MIN_WINDOW: i32 = 400;
const MAX_WINDOW: i32 = 16_384;
/// The panel shown when nothing was saved.
pub const DEFAULT_PANEL: &str = "console";
/// A panel's name is a short word; anything longer is not one.
const MAX_PANEL: usize = 32;

/// Where the docked inspector sits.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Bottom,
    Right,
}

impl Side {
    pub fn other(self) -> Self {
        match self {
            Side::Bottom => Side::Right,
            Side::Right => Side::Bottom,
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Data {
    #[serde(default)]
    side: Side,
    #[serde(default = "default_share")]
    bottom: f64,
    #[serde(default = "default_share")]
    right: f64,
    #[serde(default = "default_window")]
    window: (i32, i32),
    #[serde(default = "default_panel")]
    panel: String,
}

fn default_panel() -> String {
    DEFAULT_PANEL.to_owned()
}

fn default_share() -> f64 {
    DEFAULT_SHARE
}

fn default_window() -> (i32, i32) {
    DEFAULT_WINDOW
}

impl Default for Data {
    fn default() -> Self {
        Data {
            side: Side::Bottom,
            bottom: DEFAULT_SHARE,
            right: DEFAULT_SHARE,
            window: DEFAULT_WINDOW,
            panel: default_panel(),
        }
    }
}

/// The inspector layout of a profile.
#[derive(Debug)]
pub struct InspectorLayout {
    store: Store,
    side: Side,
    bottom: f64,
    right: f64,
    window: (i32, i32),
    panel: String,
}

impl InspectorLayout {
    /// Opens the document; an unreadable one is reported, and the defaults
    /// are used until the next change.
    pub fn open(store: impl Into<Store>) -> (Self, Option<io::Error>) {
        let store = store.into();
        let (data, error) = match load::<Data>(&store, VERSION) {
            Ok(data) => (data, None),
            Err(error) => (Data::default(), Some(error)),
        };
        let layout = InspectorLayout {
            store,
            side: data.side,
            bottom: clamp_share(data.bottom),
            right: clamp_share(data.right),
            window: clamp_window(data.window),
            panel: clean_panel(data.panel),
        };
        (layout, error)
    }

    pub fn side(&self) -> Side {
        self.side
    }

    /// The share of the tab the inspector takes on a side.
    pub fn share(&self, side: Side) -> f64 {
        match side {
            Side::Bottom => self.bottom,
            Side::Right => self.right,
        }
    }

    pub fn window(&self) -> (i32, i32) {
        self.window
    }

    /// The Bitter DevTools panel shown last, such as `console`.
    pub fn panel(&self) -> &str {
        &self.panel
    }

    pub fn set_side(&mut self, side: Side) -> io::Result<()> {
        if side == self.side {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.side, side);
        self.write().inspect_err(|_| self.side = previous)
    }

    /// Keeps the share of a side, within the limits. Changes smaller than
    /// half a percent are not written, so a drag does not write on every
    /// step.
    pub fn set_share(&mut self, side: Side, share: f64) -> io::Result<()> {
        if !share.is_finite() {
            return Ok(());
        }
        let share = clamp_share(share);
        let slot = match side {
            Side::Bottom => &mut self.bottom,
            Side::Right => &mut self.right,
        };
        if (*slot - share).abs() < 0.005 {
            return Ok(());
        }
        let previous = std::mem::replace(slot, share);
        self.write().inspect_err(|_| match side {
            Side::Bottom => self.bottom = previous,
            Side::Right => self.right = previous,
        })
    }

    pub fn set_window(&mut self, size: (i32, i32)) -> io::Result<()> {
        let size = clamp_window(size);
        if size == self.window {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.window, size);
        self.write().inspect_err(|_| self.window = previous)
    }

    /// Keeps the panel shown last. A name that is not a short word is
    /// ignored.
    pub fn set_panel(&mut self, panel: &str) -> io::Result<()> {
        if panel == self.panel || clean_panel(panel.to_owned()) != panel {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.panel, panel.to_owned());
        self.write().inspect_err(|_| self.panel = previous)
    }

    fn write(&self) -> io::Result<()> {
        save(
            &self.store,
            VERSION,
            &Data {
                side: self.side,
                bottom: self.bottom,
                right: self.right,
                window: self.window,
                panel: self.panel.clone(),
            },
        )
    }
}

/// A panel name as saved: a short lowercase word, or the default.
fn clean_panel(panel: String) -> String {
    if !panel.is_empty()
        && panel.len() <= MAX_PANEL
        && panel.bytes().all(|byte| byte.is_ascii_lowercase())
    {
        panel
    } else {
        default_panel()
    }
}

fn clamp_share(share: f64) -> f64 {
    if share.is_finite() {
        share.clamp(MIN_SHARE, MAX_SHARE)
    } else {
        DEFAULT_SHARE
    }
}

fn clamp_window((width, height): (i32, i32)) -> (i32, i32) {
    (
        width.clamp(MIN_WINDOW, MAX_WINDOW),
        height.clamp(MIN_WINDOW, MAX_WINDOW),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(dir: &tempfile::TempDir) -> InspectorLayout {
        let (layout, error) = InspectorLayout::open(Store::File(dir.path().join("inspector.json")));
        assert!(error.is_none(), "{error:?}");
        layout
    }

    #[test]
    fn the_layout_is_kept_and_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut layout = open(&dir);
        assert_eq!(layout.side(), Side::Bottom);
        assert_eq!(layout.share(Side::Right), DEFAULT_SHARE);
        assert_eq!(layout.window(), DEFAULT_WINDOW);
        assert_eq!(layout.panel(), DEFAULT_PANEL);
        layout.set_side(Side::Right).unwrap();
        layout.set_panel("network").unwrap();
        layout.set_share(Side::Right, 0.5).unwrap();
        layout.set_share(Side::Bottom, 0.25).unwrap();
        layout.set_window((1200, 800)).unwrap();
        drop(layout);
        let layout = open(&dir);
        assert_eq!(layout.side(), Side::Right);
        assert_eq!(layout.share(Side::Right), 0.5);
        assert_eq!(layout.share(Side::Bottom), 0.25);
        assert_eq!(layout.window(), (1200, 800));
        assert_eq!(layout.panel(), "network");
        assert_eq!(Side::Right.other(), Side::Bottom);
    }

    #[test]
    fn sizes_stay_within_their_limits() {
        let dir = tempfile::tempdir().unwrap();
        let mut layout = open(&dir);
        layout.set_share(Side::Bottom, 2.0).unwrap();
        assert_eq!(layout.share(Side::Bottom), MAX_SHARE);
        layout.set_share(Side::Bottom, -1.0).unwrap();
        assert_eq!(layout.share(Side::Bottom), MIN_SHARE);
        layout.set_share(Side::Bottom, f64::NAN).unwrap();
        assert_eq!(layout.share(Side::Bottom), MIN_SHARE);
        layout.set_window((10, 100_000)).unwrap();
        assert_eq!(layout.window(), (MIN_WINDOW, MAX_WINDOW));
        layout.set_panel("../Network").unwrap();
        assert_eq!(layout.panel(), DEFAULT_PANEL);
        std::fs::write(
            dir.path().join("inspector.json"),
            r#"{"version":1,"side":"right","bottom":9,"right":-3,"window":[1,1],"panel":""}"#,
        )
        .unwrap();
        let (layout, _) = InspectorLayout::open(Store::File(dir.path().join("inspector.json")));
        assert_eq!(layout.share(Side::Bottom), MAX_SHARE);
        assert_eq!(layout.share(Side::Right), MIN_SHARE);
        assert_eq!(layout.window(), (MIN_WINDOW, MIN_WINDOW));
        assert_eq!(layout.panel(), DEFAULT_PANEL);
    }

    #[test]
    fn a_document_from_before_the_panels_opens_with_the_console() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("inspector.json"),
            r#"{"version":1,"side":"right","bottom":0.3,"right":0.4,"window":[900,600]}"#,
        )
        .unwrap();
        let layout = open(&dir);
        assert_eq!(layout.side(), Side::Right);
        assert_eq!(layout.share(Side::Right), 0.4);
        assert_eq!(layout.panel(), DEFAULT_PANEL);
    }
}
