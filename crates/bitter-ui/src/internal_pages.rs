//! HTML for the internal pages: New Tab, History and Bookmarks.
//!
//! Every value from the profile is untrusted and escaped. Only web and file
//! addresses become links, and a strict Content Security Policy limits the
//! pages to their own inline style and filter script.

use libadwaita as adw;
use std::fmt::Write;

/// Color scheme and accent of the browser chrome, applied to the pages.
pub struct Look {
    pub dark: bool,
    pub high_contrast: bool,
    pub accent: String,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            dark: false,
            high_contrast: false,
            accent: "rgb(53 132 228)".into(),
        }
    }
}

impl Look {
    pub fn current() -> Self {
        let style = adw::StyleManager::default();
        let accent = style.accent_color_rgba();
        Self {
            dark: style.is_dark(),
            high_contrast: style.is_high_contrast(),
            accent: format!(
                "rgb({} {} {})",
                (accent.red() * 255.0).round(),
                (accent.green() * 255.0).round(),
                (accent.blue() * 255.0).round()
            ),
        }
    }
}

pub enum ListKind {
    History,
    Bookmarks,
}

impl ListKind {
    fn title(&self) -> &'static str {
        match self {
            Self::History => "History",
            Self::Bookmarks => "Bookmarks",
        }
    }

    fn address(&self) -> &'static str {
        match self {
            Self::History => "bitter://history",
            Self::Bookmarks => "bitter://bookmarks",
        }
    }

    fn remove_label(&self) -> &'static str {
        match self {
            Self::History => "Remove from history",
            Self::Bookmarks => "Remove bookmark",
        }
    }

    fn empty(&self) -> (&'static str, &'static str) {
        match self {
            Self::History => (
                "No history yet",
                "Pages you visit appear here, newest first.",
            ),
            Self::Bookmarks => ("No bookmarks yet", ""),
        }
    }

    /// The empty page's explanation, with the current shortcut.
    fn empty_message(&self) -> String {
        match self {
            Self::History => crate::i18n::tr(self.empty().1).to_owned(),
            Self::Bookmarks => match crate::commands::shortcut_of("bookmark_page") {
                shortcut if shortcut.is_empty() => {
                    crate::i18n::tr("Use the star in the address bar on any page to save it here.")
                        .to_owned()
                }
                shortcut => crate::i18n::tr("Press {shortcut} on any page to save it here.")
                    .replace("{shortcut}", &shortcut),
            },
        }
    }
}

/// What the New Tab page shows besides its greeting.
pub struct NewTabView<'a> {
    /// The sites of the grid, in order.
    pub sites: &'a [bitter_core::new_tab::Site],
    /// Whether the grid is the person's own list rather than the history's.
    pub customized: bool,
}

/// A shortcut as keys for the page, such as `<kbd>Ctrl</kbd><kbd>L</kbd>`;
/// nothing when the command has none.
fn keys(id: &str) -> String {
    let shortcut = crate::commands::shortcut_of(id);
    if shortcut.is_empty() {
        return String::new();
    }
    // `Ctrl++` splits into `Ctrl` and `+`.
    let mut parts: Vec<String> = Vec::new();
    for part in shortcut.split('+') {
        match parts.last_mut() {
            _ if !part.is_empty() => parts.push(part.to_owned()),
            Some(last) if last.is_empty() => *last = "+".to_owned(),
            _ => parts.push(String::new()),
        }
    }
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .map(|part| format!("<kbd>{}</kbd>", escape_html(part)))
        .collect()
}

fn encoded(url: &str) -> String {
    escape_html(&url::form_urlencoded::byte_serialize(url.as_bytes()).collect::<String>())
}

pub fn new_tab(look: &Look, view: &NewTabView) -> String {
    let add_site_text = translated("Add site");
    let add_a_site_text = translated("Add a site");
    let use_frequently_visited_text = translated("Use frequently visited");
    let edit_text = translated("Edit");
    let move_earlier_text = translated("Move earlier");
    let move_later_text = translated("Move later");
    let remove_text = translated("Remove");
    let mut tiles = String::new();
    let sites: Vec<_> = view
        .sites
        .iter()
        .filter(|site| linkable(&site.url))
        .take(bitter_core::new_tab::MAX_SITES)
        .collect();
    let count = sites.len();
    for (index, site) in sites.iter().enumerate() {
        let host = display_host(&site.url);
        let label = if site.title.trim().is_empty() {
            &host
        } else {
            &site.title
        };
        let url = encoded(&site.url);
        let earlier = if index > 0 {
            format!(
                r#"<a class="tile-action" href="bitter://newtab/move?url={url}&amp;to={to}" title="{move_earlier_text}" aria-label="{move_earlier_text}">&#x2039;</a>"#,
                to = index - 1
            )
        } else {
            String::new()
        };
        let later = if index + 1 < count {
            format!(
                r#"<a class="tile-action" href="bitter://newtab/move?url={url}&amp;to={to}" title="{move_later_text}" aria-label="{move_later_text}">&#x203a;</a>"#,
                to = index + 1
            )
        } else {
            String::new()
        };
        let _ = write!(
            tiles,
            r#"<div class="tile" data-url="{url}" data-index="{index}"><a class="tile-link" href="{href}">{avatar}<span class="tile-title">{label}</span><span class="tile-host">{host}</span></a><div class="tile-actions"><span class="tile-move">{earlier}{later}</span><span class="tile-edit"><a class="tile-action" href="bitter://newtab/edit?url={url}" title="{edit_text}" aria-label="{edit_text}">&#x270e;</a><a class="tile-action" href="bitter://newtab/remove?url={url}" title="{remove_text}" aria-label="{remove_text}">&#xd7;</a></span></div></div>"#,
            href = escape_html(&site.url),
            avatar = avatar_for(&site.url, &host, label),
            label = escape_html(label),
            host = escape_html(&host),
        );
    }
    let can_add = count < bitter_core::new_tab::MAX_SITES;
    // With sites, Add is a link of the heading; alone, it is a tile.
    if count == 0 {
        tiles.push_str(&format!(
            r#"<a class="tile add" href="bitter://newtab/add" title="{add_a_site_text}"><span class="avatar add-mark" aria-hidden="true">+</span><span class="tile-title">{add_site_text}</span><span class="tile-host">&#xa0;</span></a>"#,
        ));
    }
    let heading = if view.customized {
        "Your sites"
    } else {
        "Frequently visited"
    };
    let heading = translated(heading);
    let reset = if view.customized {
        format!(
            r#"<a class="section-action" href="bitter://newtab/reset">{use_frequently_visited_text}</a>"#
        )
    } else {
        String::new()
    };
    let add = if can_add && count > 0 {
        format!(r#"<a class="section-action" href="bitter://newtab/add">{add_site_text}</a>"#)
    } else {
        String::new()
    };
    let hints = [
        ("focus_omnibar", "Address bar"),
        ("palette", "Commands"),
        ("reopen_tab", "Reopen tab"),
    ]
    .iter()
    .filter_map(|(id, label)| {
        let keys = keys(id);
        let label = translated(label);
        (!keys.is_empty()).then(|| format!("<li>{keys} {label}</li>"))
    })
    .collect::<String>();
    let customize = translated("Customize");
    let shortcuts = translated("Shortcuts");
    let address_hint = translated("Type an address or a search in the bar above.");
    let greeting = translated("Where to next?");
    let body = format!(
        r#"<header class="hero">
  <div class="mark" aria-hidden="true">{MARK}</div>
  <h1>{greeting}</h1>
  <p class="lede">{address_hint}</p>
  <ul class="hints" aria-label="{shortcuts}">{hints}</ul>
</header>
<section class="frequent">
  <div class="section-head"><h2>{heading}</h2><div class="section-actions">{add}{reset}<a class="section-action" href="bitter://newtab/settings">{customize}</a></div></div>
  <div class="tiles" id="tiles">{tiles}</div>
</section>"#
    );
    page_with(look, "New Tab", "page-newtab", &body, TILE_SCRIPT)
}

/// Lets the sites of the grid be dragged to another place. The drop asks
/// the browser to move the site, as the arrow links do.
const TILE_SCRIPT: &str = r##"<script>
// A site is dragged with the pointer: it follows the pointer, the site under
// it is marked, and letting go there asks the browser to move it.
let drag = null;
const tiles = () => [...document.querySelectorAll(".tile[data-url]")];
for (const tile of tiles()) {
  tile.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || event.target.closest(".tile-action")) return;
    drag = { tile, x: event.clientX, y: event.clientY, moving: false, target: null };
  });
}
addEventListener("pointermove", (event) => {
  if (!drag) return;
  const dx = event.clientX - drag.x, dy = event.clientY - drag.y;
  if (!drag.moving && Math.hypot(dx, dy) < 6) return;
  drag.moving = true;
  drag.tile.classList.add("dragging");
  drag.tile.style.transform = `translate(${dx}px, ${dy}px)`;
  drag.tile.style.pointerEvents = "none";
  const under = document.elementFromPoint(event.clientX, event.clientY)?.closest(".tile[data-url]");
  const target = under && under !== drag.tile ? under : null;
  if (target !== drag.target) {
    drag.target?.classList.remove("drop-target");
    target?.classList.add("drop-target");
    drag.target = target;
  }
});
addEventListener("pointerup", () => {
  if (!drag) return;
  const { tile, moving, target } = drag;
  drag = null;
  if (!moving) return;
  tile.classList.remove("dragging");
  tile.style.transform = "";
  tile.style.pointerEvents = "";
  target?.classList.remove("drop-target");
  // The click that ends a drag does not open the site.
  addEventListener("click", (event) => event.preventDefault(), { capture: true, once: true });
  if (target) {
    location.href = "bitter://newtab/move?url=" + tile.dataset.url + "&to=" + target.dataset.index;
  }
});
</script>"##;

/// The page a new private tab opens with: what the mode keeps and what it
/// does not, in plain words.
pub fn private_tab(look: &Look) -> String {
    let privacy_limit = translated(
        "Websites, your network and your internet provider can still see what you visit.",
    );
    let saved_bookmarks = translated("Bookmarks you save");
    let downloads = translated("Files you download");
    let kept = translated("Kept");
    let tab_lifetime = translated("The tab itself: it is not restored or reopened");
    let cached_files = translated("Cached files, zoom levels and permission answers");
    let cookies = translated("Cookies, sign-ins and site data, once the last private tab closes");
    let history_suggestions = translated("History and address suggestions");
    let not_kept = translated("Not kept");
    let privacy_summary = translated("Pages you open here leave no trace in this browser.");
    let private_tab = translated("Private tab");
    let body = format!(
        r#"<header class="hero private">
  <div class="mark" aria-hidden="true">{MARK}</div>
  <h1>{private_tab}</h1>
  <p class="lede">{privacy_summary}</p>
</header>
<section class="private-notes">
  <div>
    <h2>{not_kept}</h2>
    <ul>
      <li>{history_suggestions}</li>
      <li>{cookies}</li>
      <li>{cached_files}</li>
      <li>{tab_lifetime}</li>
    </ul>
  </div>
  <div>
    <h2>{kept}</h2>
    <ul>
      <li>{downloads}</li>
      <li>{saved_bookmarks}</li>
    </ul>
  </div>
</section>
<p class="private-limit">{privacy_limit}</p>"#
    );
    page(
        look,
        "Private Tab",
        "page-newtab page-private",
        &body,
        false,
    )
}

pub fn list(look: &Look, kind: ListKind, rows: &[(String, String)]) -> String {
    let edit_bookmark_text = translated("Edit bookmark");
    let title = crate::i18n::tr(kind.title());
    let display_title = escape_html(title);
    if rows.is_empty() {
        let heading = translated(kind.empty().0);
        let message = escape_html(&kind.empty_message());
        let body = format!(
            r#"<h1>{display_title}</h1><section class="empty"><div class="empty-mark" aria-hidden="true">{MARK}</div><h2>{heading}</h2><p>{message}</p></section>"#
        );
        return page(look, title, "page-list", &body, false);
    }
    let mut items = String::new();
    for (url, label) in rows {
        let host = display_host(url);
        let label = if label.trim().is_empty() { url } else { label };
        let search = format!("{label} {url}").to_lowercase();
        let inner = format!(
            r#"{avatar}<span class="text"><span class="title">{label}</span><span class="url">{url}</span></span>"#,
            avatar = avatar_for(url, &host, label),
            label = escape_html(label),
            url = escape_html(url),
        );
        let encoded: String = url::form_urlencoded::byte_serialize(url.as_bytes()).collect();
        let remove = format!(
            r#"<a class="remove" href="{page}/delete?url={encoded}" aria-label="{label}" title="{label}">&#xd7;</a>"#,
            page = kind.address(),
            label = translated(kind.remove_label()),
            encoded = escape_html(&encoded),
        );
        // Bookmarks can also be edited from their list.
        let remove = if matches!(kind, ListKind::Bookmarks) {
            format!(
                r#"<a class="remove edit" href="bitter://bookmarks/edit?url={encoded}" aria-label="{edit_bookmark_text}" title="{edit_bookmark_text}">&#x270e;</a>{remove}"#,
                encoded = escape_html(&encoded),
            )
        } else {
            remove
        };
        if linkable(url) {
            let _ = write!(
                items,
                r#"<div class="row" data-search="{search}"><a class="entry" href="{href}">{inner}</a>{remove}</div>"#,
                href = escape_html(url),
                search = escape_html(&search),
            );
        } else {
            let _ = write!(
                items,
                r#"<div class="row inert" data-search="{search}"><div class="entry">{inner}</div>{remove}</div>"#,
                search = escape_html(&search),
            );
        }
    }
    let count = rows.len();
    let body = format!(
        r#"<div class="toolbar"><h1>{display_title}</h1><span class="count">{count}</span></div>
<input id="filter" class="filter" type="search" placeholder="{filter} {lower}" aria-label="{filter} {lower}" autocomplete="off" autofocus>
<div class="list" id="rows">{items}</div>
<p class="no-match" id="no-match" hidden>{no_match}</p>"#,
        filter = translated("Filter"),
        no_match = translated("No matches"),
        lower = display_title.to_lowercase(),
    );
    page(look, title, "page-list", &body, true)
}

pub fn unavailable(look: &Look, title: &str, error: &str) -> String {
    let body = format!(
        r#"<h1>{title}</h1><section class="empty error"><h2>Could not load this list</h2><p>Check available disk space and profile permissions, then try again.</p><p class="detail">{error}</p></section>"#,
        title = escape_html(title),
        error = escape_html(error),
    );
    page(look, title, "page-list", &body, false)
}

pub fn escape_html(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn linkable(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https" | "file"))
}

/// The registrable part of a host, roughly: `docs.flatpak.org` -> `flatpak`.
fn site_name(host: &str) -> &str {
    // An address names no site: 127.0.0.1 would give "0".
    if is_address(host) {
        return host;
    }
    let labels: Vec<&str> = host.split('.').filter(|label| !label.is_empty()).collect();
    match labels.as_slice() {
        [.., name, _tld] => name,
        [only] => only,
        [] => host,
    }
}

fn display_host(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .map(|host| host.strip_prefix("www.").unwrap_or(&host).to_owned())
        .unwrap_or_else(|| url.to_owned())
}

/// A site's initial, which the browser replaces with the site's icon once
/// it has one for `url`.
fn is_address(host: &str) -> bool {
    host.trim_matches(['[', ']'])
        .parse::<std::net::IpAddr>()
        .is_ok()
}

fn avatar_for(url: &str, host: &str, label: &str) -> String {
    avatar(host, label).replacen(
        "<span class=\"avatar\"",
        &format!(
            "<span class=\"avatar\" data-favicon=\"{}\"",
            escape_html(url)
        ),
        1,
    )
}

/// A colored initial derived from the host, standing in for a site icon.
/// A site reached by its address takes the initial of its title.
fn avatar(host: &str, label: &str) -> String {
    let named = if is_address(host) {
        label
    } else {
        site_name(host)
    };
    let host = site_name(host);
    let initial = named
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "•".into());
    let hue = host.bytes().fold(2166136261u32, |hash, byte| {
        (hash ^ byte as u32).wrapping_mul(16777619)
    }) % 360;
    format!(
        r#"<span class="avatar" style="--hue:{hue}" aria-hidden="true">{}</span>"#,
        escape_html(&initial)
    )
}

const MARK: &str = r##"<svg viewBox="0 0 64 64" width="64" height="64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="var(--mark-a)"/><stop offset="1" stop-color="var(--mark-b)"/></linearGradient></defs><rect width="64" height="64" rx="18" fill="url(#g)"/><g fill="none" stroke="#fff" stroke-linecap="round" stroke-opacity=".95"><circle cx="32" cy="32" r="17" stroke-width="3.5"/><path d="M15 32h34M32 15c-8 8-8 26 0 34M32 15c8 8 8 26 0 34" stroke-width="3"/></g></svg>"##;

const FILTER_SCRIPT: &str = r##"<script>
const filter = document.getElementById("filter");
const rows = [...document.querySelectorAll("#rows .row")];
const none = document.getElementById("no-match");
filter.addEventListener("input", () => {
  const terms = filter.value.toLowerCase().trim().split(/\s+/).filter(Boolean);
  let shown = 0;
  for (const row of rows) {
    const match = terms.every((term) => row.dataset.search.includes(term));
    row.hidden = !match;
    shown += match;
  }
  none.hidden = shown > 0;
});
</script>"##;

/// What an internal page may do: its own inline style and filter script and
/// inline images. No network, no frames, no forms, no plugins and no
/// `<base>` that could redirect its links.
pub const CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; \
                       img-src data:; base-uri 'none'; form-action 'none'";

fn page(look: &Look, title: &str, class: &str, body: &str, filter: bool) -> String {
    page_with(
        look,
        title,
        class,
        body,
        if filter { FILTER_SCRIPT } else { "" },
    )
}

fn page_with(look: &Look, title: &str, class: &str, body: &str, script: &str) -> String {
    let accent = &look.accent;
    let theme = if look.dark { "dark" } else { "light" };
    let contrast = if look.high_contrast { " contrast" } else { "" };
    format!(
        r#"<!doctype html>
<html class="{theme}{contrast}" lang="{language}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="{CSP}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>{STYLE}:root {{ --accent: {accent}; }}</style>
</head>
<body class="{class}">
<main>
{body}
</main>
{script}
</body>
</html>"#,
        language = crate::i18n::LANGUAGES[crate::i18n::selected()],
        title = translated(title),
    )
}

fn translated(text: &str) -> String {
    escape_html(crate::i18n::tr(text))
}

const STYLE: &str = r#"
:root {
  color-scheme: light;
  --bg: #fafafb;
  --fg: #1e1e22;
  --muted: #64646e;
  --card: #ffffff;
  --card-hover: #f4f4f7;
  --line: rgb(0 0 6 / 9%);
  --shadow: 0 1px 2px rgb(0 0 6 / 6%), 0 4px 14px rgb(0 0 6 / 5%);
  --shadow-hover: 0 2px 4px rgb(0 0 6 / 8%), 0 10px 26px rgb(0 0 6 / 9%);
  --mark-a: #6d5dfc;
  --mark-b: #3b2f8f;
  font: 15px/1.5 "Inter", "Cantarell", system-ui, sans-serif;
  font-feature-settings: "cv11", "ss01";
  background: var(--bg);
  color: var(--fg);
  -webkit-font-smoothing: antialiased;
}
:root.dark {
  color-scheme: dark;
  --bg: #1d1d20;
  --fg: #f2f2f5;
  --muted: #a8a8b3;
  --card: #2a2a2e;
  --card-hover: #323237;
  --line: rgb(255 255 255 / 7%);
  --shadow: 0 1px 2px rgb(0 0 0 / 30%);
  --shadow-hover: 0 4px 18px rgb(0 0 0 / 40%);
  --mark-a: #8f82ff;
  --mark-b: #4a3fb0;
}
/* High contrast: secondary text almost as strong as the text, and lines in
   place of shadows, as libadwaita draws its own widgets. */
:root.contrast {
  --muted: color-mix(in srgb, var(--fg) 90%, var(--bg));
  --line: color-mix(in srgb, var(--fg) 50%, transparent);
  --shadow: 0 0 0 1px var(--line);
  --shadow-hover: 0 0 0 2px var(--fg);
}
* { box-sizing: border-box; }
body { margin: 0; min-height: 100vh; }
main { max-width: 880px; margin: 0 auto; padding: clamp(28px, 6vw, 64px) clamp(20px, 5vw, 48px) 64px; }
h1 { margin: 0; font-size: 30px; font-weight: 700; letter-spacing: -0.02em; }
h2 { margin: 0 0 14px; font-size: 13px; font-weight: 650; letter-spacing: 0.06em; text-transform: uppercase; color: var(--muted); }
p { margin: 0; color: var(--muted); }
kbd {
  display: inline-block; min-width: 1.6em; padding: 1px 6px; margin-right: 3px;
  font: 600 11px/1.6 "Inter", system-ui, sans-serif; text-align: center;
  border-radius: 6px; background: var(--card); box-shadow: inset 0 -1px 0 var(--line), 0 0 0 1px var(--line);
}
a { color: inherit; text-decoration: none; }
a:focus-visible, input:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.mark svg { display: block; filter: drop-shadow(0 8px 20px rgb(80 60 220 / 28%)); }
.page-newtab main { display: flex; flex-direction: column; align-items: center; padding-top: clamp(48px, 14vh, 140px); }
.hero { display: flex; flex-direction: column; align-items: center; gap: 12px; text-align: center; animation: rise .45s cubic-bezier(.2,.8,.2,1) both; }
.hero h1 { margin-top: 10px; font-size: 34px; }
.lede { font-size: 16px; }
.hints { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px 18px; margin: 14px 0 0; padding: 0; list-style: none; color: var(--muted); font-size: 13px; }
.frequent { width: 100%; margin-top: 56px; animation: rise .5s .08s cubic-bezier(.2,.8,.2,1) both; }
.section-head { display: flex; align-items: baseline; justify-content: center; flex-wrap: wrap; gap: 4px 16px; margin-bottom: 14px; }
.section-head h2 { margin: 0; }
.section-actions { display: flex; gap: 12px; }
.section-action { font-size: 12.5px; color: var(--muted); border-radius: 6px; padding: 1px 4px; }
.section-action:hover { color: var(--fg); text-decoration: underline; }
.tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(140px, 168px)); justify-content: center; gap: 12px; }
.tile {
  position: relative; display: grid; border-radius: 16px; user-select: none; -webkit-user-drag: none; touch-action: none; background: var(--card); box-shadow: var(--shadow);
  transition: transform .16s ease, box-shadow .16s ease, background-color .16s ease, opacity .16s ease;
}
.tile-link { -webkit-user-drag: none; }
.tile-link, .tile.add { display: grid; justify-items: center; gap: 4px; padding: 18px 12px 14px; min-width: 0; border-radius: 16px; }
.tile:hover { transform: translateY(-2px); box-shadow: var(--shadow-hover); background: var(--card-hover); }
.tile.dragging { opacity: .85; z-index: 2; transition: none; box-shadow: var(--shadow-hover); cursor: grabbing; }
.tile.drop-target { box-shadow: 0 0 0 2px var(--accent), var(--shadow-hover); }
.tile .avatar { width: 40px; height: 40px; margin-bottom: 6px; font-size: 17px; border-radius: 12px; }
.avatar.has-icon { background: color-mix(in srgb, var(--fg) 6%, transparent); }
.avatar img { width: 24px; height: 24px; image-rendering: auto; }
.tile .avatar.has-icon img { width: 28px; height: 28px; }
.add-mark { color: var(--muted); background: color-mix(in srgb, var(--fg) 6%, transparent); font-size: 22px; font-weight: 500; }
.tile.add { background: transparent; box-shadow: inset 0 0 0 1.5px var(--line); }
.tile.add:hover { background: var(--card); }
.tile-actions {
  position: absolute; top: 4px; left: 4px; right: 4px; display: flex; justify-content: space-between; gap: 2px;
  opacity: 0; transition: opacity .12s ease; pointer-events: none;
}
.tile:hover .tile-actions, .tile:focus-within .tile-actions { opacity: 1; pointer-events: auto; }
.tile-action {
  display: inline-grid; place-items: center; width: 24px; height: 24px; border-radius: 7px;
  font-size: 14px; line-height: 1; color: var(--muted); background: var(--card-hover);
}
.tile-move, .tile-edit { display: flex; gap: 2px; }
.tile-action:hover, .tile-action:focus-visible { color: var(--fg); background: color-mix(in srgb, var(--fg) 12%, var(--card)); }
.tile-title, .tile-host { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tile-title { font-size: 13px; font-weight: 600; }
.tile-host { font-size: 12px; color: var(--muted); }
.avatar {
  display: inline-grid; place-items: center; flex: none; width: 32px; height: 32px; border-radius: 10px;
  font-weight: 700; font-size: 14px; color: #fff;
  background: linear-gradient(135deg, hsl(var(--hue) 62% 58%), hsl(calc(var(--hue) + 28) 58% 44%));
}
.toolbar { display: flex; align-items: baseline; gap: 12px; margin-bottom: 20px; }
.count { font-size: 13px; font-weight: 600; padding: 1px 9px; border-radius: 999px; color: var(--muted); background: var(--card); box-shadow: 0 0 0 1px var(--line); }
.filter {
  width: 100%; margin-bottom: 18px; padding: 11px 16px; font: inherit; color: inherit;
  border: none; border-radius: 12px; background: var(--card); box-shadow: 0 0 0 1px var(--line);
  transition: box-shadow .16s ease;
}
.filter:focus { outline: none; box-shadow: 0 0 0 2px var(--accent); }
.list { display: grid; gap: 2px; padding: 6px; border-radius: 16px; background: var(--card); box-shadow: var(--shadow); animation: rise .35s cubic-bezier(.2,.8,.2,1) both; }
.row { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border-radius: 11px; transition: background-color .14s ease; }
.row:hover { background: var(--card-hover); }
.row[hidden] { display: none; }
.row.inert { opacity: .7; }
.entry { display: flex; align-items: center; gap: 14px; flex: 1; min-width: 0; color: inherit; text-decoration: none; }
.remove {
  flex: none; display: inline-grid; place-items: center; width: 30px; height: 30px;
  border-radius: 8px; color: var(--muted); font-size: 18px; line-height: 1; text-decoration: none;
}
.remove:hover, .remove:focus-visible { background: color-mix(in srgb, var(--fg) 8%, transparent); color: var(--fg); }
.text { display: grid; min-width: 0; }
.title, .url { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.title { font-weight: 550; }
.url { font-size: 12.5px; color: var(--muted); }
.no-match { margin-top: 24px; text-align: center; }
.empty { display: grid; justify-items: center; gap: 8px; margin-top: 24px; padding: 56px 24px; text-align: center; border-radius: 18px; background: var(--card); box-shadow: var(--shadow); }
.empty h2 { margin: 10px 0 0; font-size: 18px; letter-spacing: 0; text-transform: none; color: var(--fg); }
.empty-mark { opacity: .85; }
.empty.error .detail { font-size: 12.5px; word-break: break-word; }
.page-private { --mark-a: #7c4ddb; --mark-b: #4a2a9a; }
.private-notes { width: 100%; display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 16px; max-width: 720px; margin: 36px auto 0; animation: rise .5s ease both; }
.private-notes > div { background: var(--card); border-radius: 16px; padding: 18px 22px; box-shadow: var(--shadow); }
.private-notes h2 { font-size: 12px; letter-spacing: .08em; text-transform: uppercase; color: var(--muted); margin: 0 0 10px; }
.private-notes ul { margin: 0; padding-left: 18px; line-height: 1.7; font-size: 14.5px; }
.private-limit { max-width: 720px; margin: 22px auto 0; text-align: center; color: var(--muted); font-size: 13.5px; }
@keyframes rise { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }
@media (prefers-reduced-motion: reduce) { *, *::before, *::after { animation: none !important; transition: none !important; } }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use bitter_core::new_tab::Site;

    fn sites(rows: &[(String, String)]) -> Vec<Site> {
        rows.iter()
            .map(|(url, title)| Site {
                url: url.clone(),
                title: title.clone(),
            })
            .collect()
    }

    fn grid(look: &Look, rows: &[(String, String)], customized: bool) -> String {
        new_tab(
            look,
            &NewTabView {
                sites: &sites(rows),
                customized,
            },
        )
    }

    #[test]
    fn hostile_profile_values_are_escaped_and_not_linked() {
        let rows = vec![
            (
                "https://example.test/?q=<script>".to_owned(),
                "<img src=x onerror=alert(1)>".to_owned(),
            ),
            ("javascript:alert(1)".to_owned(), "Click me".to_owned()),
            ("https://ok.test/\" onclick=\"x".to_owned(), String::new()),
        ];
        for html in [
            list(&Look::default(), ListKind::History, &rows),
            grid(&Look::default(), &rows, false),
        ] {
            assert!(!html.contains("<img src=x"));
            assert!(!html.contains("<script>alert"));
            assert!(!html.contains(r#"href="javascript:"#));
            assert!(!html.contains(r#"" onclick=""#));
            assert!(html.contains("Content-Security-Policy"));
        }
        let history = list(&Look::default(), ListKind::History, &rows);
        assert!(history.contains(r#"<div class="row inert""#));
        assert!(history.contains("&lt;img src=x onerror=alert(1)&gt;"));
    }

    #[test]
    fn empty_lists_explain_how_to_fill_them() {
        assert!(list(&Look::default(), ListKind::Bookmarks, &[]).contains("Press Ctrl+D"));
        assert!(list(&Look::default(), ListKind::History, &[]).contains("No history yet"));
        crate::commands::set_changed(Default::default());
        let empty = grid(&Look::default(), &[], false);
        // An empty grid still offers to add a site.
        assert!(empty.contains(r#"href="bitter://newtab/add""#));
        assert!(!empty.contains(r#"class="tile" data-url"#));
    }

    #[test]
    fn avatars_use_the_host_initial_and_a_stable_hue() {
        assert_eq!(
            display_host("https://www.Rust-lang.org/learn"),
            "rust-lang.org"
        );
        assert_eq!(avatar("rust-lang.org", ""), avatar("rust-lang.org", ""));
        assert!(avatar("rust-lang.org", "").contains(">R<"));
        assert!(avatar("---", "").contains(">•<"));
        assert_eq!(site_name("127.0.0.1"), "127.0.0.1");
        assert!(avatar("127.0.0.1", "Inspector test").contains(">I<"));
        assert!(avatar("[::1]", "").contains(">•<"));
        assert!(avatar("docs.flatpak.org", "").contains(">F<"));
        assert_eq!(avatar("docs.flatpak.org", ""), avatar("flatpak.org", ""));
        assert_eq!(site_name("localhost"), "localhost");
    }

    #[test]
    fn escape_html_escapes_every_special_character() {
        assert_eq!(
            escape_html("<a href=\"x\">&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;"
        );
    }

    #[test]
    fn lists_use_inert_rows_for_non_web_addresses() {
        let rows = vec![
            ("file:///tmp/a.txt".to_owned(), "Local".to_owned()),
            ("javascript:alert(1)".to_owned(), "Bad".to_owned()),
        ];
        let html = list(&Look::default(), ListKind::History, &rows);
        assert!(html.contains(r#"<a class="entry" href="file:///tmp/a.txt">"#));
        assert!(html.contains(r#"<div class="row inert""#));
        assert!(html.contains(r#"<div class="entry">"#));
        assert!(!html.contains("href=\"javascript:"));
    }

    #[test]
    fn each_list_removes_entries_through_its_own_page_only() {
        let rows = vec![(
            "https://example.test/?q=a&b=<x>".to_owned(),
            "Example".to_owned(),
        )];
        let history = list(&Look::default(), ListKind::History, &rows);
        assert!(history.contains(r#"class="remove""#));
        assert!(history.contains("bitter://history/delete?url="));
        assert!(history.contains("aria-label=\"Remove from history\""));
        assert!(!history.contains("bitter://bookmarks/delete"));
        assert!(!history.contains("href=\"https://example.test/?q=a&b=<x>\""));

        let bookmarks = list(&Look::default(), ListKind::Bookmarks, &rows);
        assert!(bookmarks.contains(
            "bitter://bookmarks/delete?url=https%3A%2F%2Fexample.test%2F%3Fq%3Da%26b%3D%3Cx%3E"
        ));
        assert!(bookmarks.contains("aria-label=\"Remove bookmark\""));
        assert!(bookmarks.contains(
            "bitter://bookmarks/edit?url=https%3A%2F%2Fexample.test%2F%3Fq%3Da%26b%3D%3Cx%3E"
        ));
        assert!(bookmarks.contains("aria-label=\"Edit bookmark\""));
        assert!(!history.contains("/edit?url="));
        assert!(!bookmarks.contains("bitter://history/delete"));
    }

    #[test]
    fn the_new_tab_grid_has_a_limit_actions_and_current_shortcuts() {
        crate::commands::set_changed(Default::default());
        let mut frequent = Vec::new();
        for index in 0..14 {
            frequent.push((
                format!("https://site{index}.test/"),
                format!("Site {index}"),
            ));
        }
        let html = grid(&Look::default(), &frequent, false);
        assert!(html.contains("Site 11"));
        assert!(!html.contains("Site 12"));
        // A full grid has no Add link.
        assert!(!html.contains("bitter://newtab/add"));
        assert!(html.contains("Frequently visited"));
        assert!(!html.contains("bitter://newtab/reset"));
        // Each site can be edited, removed and moved; the first only later.
        assert!(html.contains("bitter://newtab/remove?url=https%3A%2F%2Fsite0.test%2F"));
        assert!(html.contains("bitter://newtab/edit?url=https%3A%2F%2Fsite0.test%2F"));
        assert!(html.contains("bitter://newtab/move?url=https%3A%2F%2Fsite0.test%2F&amp;to=1"));
        assert!(!html.contains("bitter://newtab/move?url=https%3A%2F%2Fsite0.test%2F&amp;to=0"));
        assert!(html.contains(r#"data-favicon="https://site3.test/""#));
        assert!(html.contains("<kbd>Ctrl</kbd><kbd>L</kbd> Address bar"));
        let own = grid(&Look::default(), &frequent[..2], true);
        assert!(own.contains("Your sites"));
        assert!(own.contains("bitter://newtab/reset"));
        assert!(own.contains("bitter://newtab/add"));

        // The hints follow the person's shortcuts, and leave out a command
        // that has none.
        crate::commands::set_changed(
            [
                (
                    "focus_omnibar".to_owned(),
                    vec!["<Control><Alt>plus".to_owned()],
                ),
                ("palette".to_owned(), Vec::new()),
            ]
            .into(),
        );
        let html = grid(&Look::default(), &[], false);
        assert!(html.contains("<kbd>Ctrl</kbd><kbd>Alt</kbd><kbd>+</kbd> Address bar"));
        assert!(!html.contains("Commands"));
        crate::commands::set_changed(Default::default());
    }

    #[test]
    fn display_hosts_and_site_names_come_from_parsed_urls() {
        assert_eq!(
            display_host("https://www.Example.test/path?x=1#frag"),
            "example.test"
        );
        assert_eq!(display_host("not a url"), "not a url");
        assert_eq!(site_name(""), "");
        assert_eq!(site_name("one"), "one");
        assert_eq!(site_name("a.b"), "a");
    }

    #[test]
    fn unavailable_page_escapes_user_visible_error() {
        let html = unavailable(&Look::default(), "History", "<broken &>");
        assert!(html.contains("History"));
        assert!(html.contains("Could not load this list"));
        assert!(html.contains("&lt;broken &amp;&gt;"));
        assert!(!html.contains("<broken &>"));
    }

    #[test]
    fn linkable_only_accepts_web_and_file_schemes() {
        for url in [
            "https://example.test/",
            "http://example.test/",
            "file:///tmp/page.html",
        ] {
            assert!(linkable(url), "{url}");
        }
        for url in [
            "javascript:alert(1)",
            "data:text/html,<h1>x</h1>",
            "bitter://history",
            "about:blank",
            "mailto:test@example.test",
            "not a url",
        ] {
            assert!(!linkable(url), "{url}");
        }
    }

    #[test]
    fn site_name_and_display_host_handle_edge_cases() {
        assert_eq!(site_name("www.example.co.uk"), "co");
        assert_eq!(site_name("example.com"), "example");
        assert_eq!(site_name("localhost"), "localhost");
        assert_eq!(site_name(""), "");
        assert_eq!(display_host("http://www.Example.test/path"), "example.test");
        assert_eq!(
            display_host("https://sub.example.test/path"),
            "sub.example.test"
        );
        assert_eq!(display_host("not a url"), "not a url");
    }

    #[test]
    fn every_internal_page_carries_the_strict_content_policy() {
        let look = Look::default();
        let rows = vec![("https://example.test/".to_owned(), "Example".to_owned())];
        let pages = [
            grid(&look, &rows, false),
            private_tab(&look),
            list(&look, ListKind::History, &rows),
            list(&look, ListKind::Bookmarks, &[]),
            unavailable(&look, "History", "disk full"),
        ];
        for page in &pages {
            assert!(
                page.contains(&format!(
                    r#"<meta http-equiv="Content-Security-Policy" content="{CSP}">"#
                )),
                "{page}"
            );
            // The policy comes before anything a stored value could add.
            assert!(page.find("Content-Security-Policy").unwrap() < page.find("<title>").unwrap());
            for forbidden in [
                "<iframe",
                "<form",
                "<object",
                "<embed",
                "<base",
                "http-equiv=\"refresh",
            ] {
                assert!(!page.to_lowercase().contains(forbidden), "{forbidden}");
            }
        }
        for directive in [
            "default-src 'none'",
            "base-uri 'none'",
            "form-action 'none'",
            "img-src data:",
        ] {
            assert!(CSP.contains(directive), "{directive}");
        }
        // No source list allows the network.
        for source in ["http:", "https:", "*", "'self'", "blob:", "'unsafe-eval'"] {
            assert!(!CSP.contains(source), "{source}");
        }
    }

    #[test]
    fn private_tab_page_says_what_is_kept_and_what_is_not() {
        let page = private_tab(&Look {
            dark: true,
            accent: "rgb(1 2 3)".into(),
            ..Look::default()
        });
        assert!(page.contains("<title>Private Tab</title>"));
        assert!(page.contains(r#"class="dark""#));
        for text in [
            "History and address suggestions",
            "Cookies, sign-ins and site data",
            "Files you download",
            "Bookmarks you save",
            "can still see what you visit",
        ] {
            assert!(page.contains(text), "{text}");
        }
        assert!(!page.contains("Frequently visited"));
    }

    #[test]
    fn high_contrast_reaches_the_pages() {
        let page = |dark, high_contrast| {
            private_tab(&Look {
                dark,
                high_contrast,
                ..Look::default()
            })
        };
        assert!(page(false, true).contains(r#"class="light contrast""#));
        assert!(page(true, true).contains(r#"class="dark contrast""#));
        assert!(page(false, false).contains(r#"class="light""#));
    }
}
