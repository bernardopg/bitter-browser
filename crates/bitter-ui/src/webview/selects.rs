//! Drop-down lists (`<select>`) that a page colors.
//!
//! WebKitGTK paints its own light box over whatever background a page gives
//! a list, and keeps the page's text color: white text on a dark page ends
//! up on a white box. A list the page colors is therefore drawn from the
//! page's style, as other browsers do, with an arrow in the text's color. A
//! list without a background of its own keeps the engine's look, and so does
//! one the page already draws itself (`appearance: none`).
//!
//! CSS cannot ask whether a page set a background, so `selects.js` looks at
//! the computed style and marks the list with `data-bitter-select` for the
//! user style sheet `selects.css`. It does not reach lists in shadow trees.
//! Padding is read once, when a list is marked, up to 64 pixels.

use webkit6::{
    UserContentInjectedFrames, UserContentManager, UserScript, UserScriptInjectionTime,
    UserStyleLevel, UserStyleSheet,
};

/// A script world of its own: the page cannot reach the script.
const WORLD: &str = "bitter-selects";

/// `selects.css` after a rule for each padding a mark can carry. CSS reads a
/// length from an attribute with `attr()`, but WebKitGTK 2.52 does not.
fn style_sheet() -> String {
    let mut sheet = String::new();
    for size in 0..=64 {
        for (mark, side) in [("select", "end"), ("start", "start")] {
            sheet.push_str(&format!(
                "select[data-bitter-{mark}=\"{size}\"]{{--bitter-{side}:{size}px}}\n"
            ));
        }
    }
    sheet + include_str!("selects.css")
}

pub fn install(content: &UserContentManager) {
    content.add_style_sheet(&UserStyleSheet::new(
        &style_sheet(),
        UserContentInjectedFrames::AllFrames,
        UserStyleLevel::User,
        &[],
        &[],
    ));
    content.add_script(&UserScript::for_world(
        include_str!("selects.js"),
        UserContentInjectedFrames::AllFrames,
        UserScriptInjectionTime::Start,
        WORLD,
        &[],
        &[],
    ));
}
