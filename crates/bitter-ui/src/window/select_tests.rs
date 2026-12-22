//! Drop-down lists in the page's colors (`webview/selects.rs`).

use super::browser_tests::{Fixture, WAIT};
use super::*;
use crate::test_support::{Server, page, response, wait_until};
use serde_json::Value;

/// The rule of a real site whose filters were white boxes with white text
/// (reported on 2026-12-22), and the cases that must not change.
const PAGE: &str = r#"<style>
body { background: #101418; margin: 0 }
select { display: block; height: 40px; width: 200px; margin: 0 }
.pill { color: #fff; background: 0 0; border: 0; outline: none; padding: 6px 4px; font-weight: 600 }
.own { appearance: none; background: #234 }
.image { background: #234 linear-gradient(red, red) no-repeat right / 8px 8px }
.themed { background: #234 }
.light .themed { background: #fff }
</style>
<select id="pill" class="pill"><option>Todos os gêneros<option>Ação</select>
<select id="plain"><option>Plain</select>
<select id="own" class="own"><option>Own</select>
<select id="image" class="image"><option>Image</select>
<select id="themed" class="themed"><option>Themed</select>
<select id="many" class="pill" multiple><option>Many</select>
<select id="late"><option>Late</select>
<div id="more"></div>
<script>
function report() {
  document.title = JSON.stringify(Object.fromEntries([...document.querySelectorAll("select")].map(
    list => { const style = getComputedStyle(list);
      return [list.id, [style.appearance === "none", style.paddingInlineEnd,
        style.backgroundImage.includes("255, 0, 0")]]; })));
}
</script>"#;

fn run(view: &TabView, source: &str) {
    view.web
        .evaluate_javascript(source, None, None, gio::Cancellable::NONE, |_| {});
}

/// Whether each list is drawn from the page's style, its end padding and
/// whether it shows the page's own image, once `ready` holds.
fn lists(view: &TabView, ready: impl Fn(&Value) -> bool) -> Value {
    let read = || {
        run(view, "report()");
        view.web
            .title()
            .and_then(|title| serde_json::from_str::<Value>(&title).ok())
    };
    assert!(
        wait_until(WAIT, || read().is_some_and(|lists| ready(&lists))),
        "the lists stayed {:?}",
        view.web.title()
    );
    read().unwrap()
}

/// The color of the visible page at a point.
fn color(view: &TabView, x: i32, y: i32) -> [u8; 3] {
    let shot = Rc::new(RefCell::new(None));
    let done = shot.clone();
    view.web.snapshot(
        webkit6::SnapshotRegion::Visible,
        webkit6::SnapshotOptions::NONE,
        gio::Cancellable::NONE,
        move |texture| *done.borrow_mut() = Some(texture.unwrap()),
    );
    assert!(wait_until(WAIT, || shot.borrow().is_some()));
    #[allow(deprecated)]
    let image = gtk4::gdk::pixbuf_get_from_texture(shot.borrow().as_ref().unwrap()).unwrap();
    let start = (y * image.rowstride() + x * image.n_channels()) as usize;
    image.read_pixel_bytes()[start..start + 3]
        .try_into()
        .unwrap()
}

#[gtk4::test]
fn a_list_the_page_colors_is_drawn_in_its_colors() {
    let server = Server::start(|head| {
        if head.starts_with("GET /late.css") {
            response("text/css", &[], "#late { background: #234 }")
        } else {
            page("Lists", &[], PAGE)
        }
    });
    let f = Fixture::new();
    let view = f.load(&server.base, "Lists").view().unwrap();

    let first = lists(&view, |lists| lists["pill"][0] == true);
    // The page's 4 pixels and the room for the arrow.
    assert_eq!(first["pill"][1], "24px");
    assert_eq!(first["plain"][0], false);
    assert_eq!(first["own"], serde_json::json!([true, "0px", false]));
    assert_eq!(first["image"][0], true);
    assert_eq!(first["image"][2], true, "the page's image was replaced");
    assert_eq!(first["themed"][0], true);
    assert_eq!(first["many"][1], "4px", "a list box has no arrow");
    assert_eq!(first["late"][0], false);
    // Between the text and the arrow of the first list: the page itself.
    assert_eq!(color(&view, 160, 20), [0x10, 0x14, 0x18]);

    run(
        &view,
        r#"document.getElementById("more").innerHTML =
             '<select id="added" class="pill"><option>Added</select>';
           const link = document.createElement("link");
           link.rel = "stylesheet"; link.href = "/late.css";
           document.head.append(link);"#,
    );
    lists(&view, |lists| {
        lists["added"][0] == true && lists["late"][0] == true
    });

    // A theme that gives a list the default color back.
    run(&view, r#"document.documentElement.className = "light""#);
    let light = lists(&view, |lists| lists["themed"][0] == false);
    assert_eq!(light["pill"][1], "24px", "the padding was added twice");
}
