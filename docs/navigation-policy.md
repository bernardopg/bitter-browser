# Navigation policy

This page says which addresses Bitter Browser loads, who may ask for them,
and what happens to the rest. It is the written policy for SEC-02. The rules
are in `crates/bitter-ui/src/navigation.rs` (navigations a page starts) and in
`navigation_target` and `external_uri` in `crates/bitter-ui/src/window.rs`
(addresses you type and links from other applications).

## Who asks

| Source | Examples | Checked by |
| --- | --- | --- |
| You, in the address bar | Typing an address or a search | `navigation_target` |
| Another application | A link opened from a mail client, `bitter-cli <url>` | `external_uri` |
| A page | A link, a script, a redirect, a frame, a form | `navigation::decide` |
| The browser | Session restore, reload, back and forward, internal pages | Not checked again |

The browser's own loads were checked when they were first made. Moving back
and forward in a tab's history and reloading are never refused.

## Addresses you type and links from other applications

| Address | Result |
| --- | --- |
| `http:` and `https:` with a host | Loaded |
| `file:` | Loaded |
| `bitter://newtab`, `bitter://history`, `bitter://bookmarks`, `bitter://settings`, `about:blank` | Loaded when typed. Another application cannot open them. |
| A host name without a scheme, such as `example.org` or `localhost:8080` | Loaded as `https://…` |
| Any other scheme | Refused: "This address scheme is unavailable." |
| `http://` or `https://` without a host | Refused: "Enter a complete web address." |
| Text that is not an address | Searched with the provider chosen in Preferences |

## Navigations a page starts

| Target | From a web page | From a local file (`file:`) | From an internal page (`bitter:`) |
| --- | --- | --- | --- |
| `http:`, `https:` | Loaded | Loaded | Loaded |
| `about:blank`, `about:srcdoc` | Loaded | Loaded | Loaded |
| `blob:`, `data:`, `javascript:` | Left to the engine's own rules | Same | Same |
| `file:` | **Refused** | Loaded | **Refused** |
| `bitter:` | **Refused** | **Refused** | Loaded |
| Other `about:` pages, `view-source:`, `vbscript:`, `chrome:`, `jar:` | **Refused** | **Refused** | **Refused** |
| An address without a well-formed scheme | **Refused** | **Refused** | **Refused** |
| Any other scheme (`mailto:`, `tel:`, `magnet:`, an application's own) | **Asked**, after a click or key press only | Same | Same |

The same rules apply to frames inside a page.

- **Refused** navigations leave the page where it is. When your own click
  was refused, a short notice says why. A script gets no notice, so a page
  cannot fill the window with them.
- **Asked** navigations open a question, "Open in another application?",
  which names the site, the kind of link and the address. Cancel is the
  default answer. Without a click or key press the request is refused, and
  one question is open at a time, so a page cannot open applications by
  itself or stack questions.
- The delete and edit links of the History and Bookmarks pages work from
  those pages only. A web page that links to the same address is refused.

## New windows, redirects and downloads

- A link that asks for a new window opens as a tab. A window that a script
  opens with `window.open` needs a click or key press, and opens as a tab
  that keeps its connection to the page that opened it.
- A link opened from a private tab opens in a private tab.
- A server redirect is checked against the page that redirected, and it
  stays on the web: only `http:` and `https:` targets are followed. A
  redirect to `file:`, `bitter:`, `data:`, `javascript:`, `about:` or
  another application is refused, whether the browser or the engine
  refuses it. The tab then shows "This page was blocked" (or the engine's
  failure page) at the address of the page that redirected, never at the
  refused one, so trying again asks the site again and the saved session
  never holds the refused address.
- HTTPS-only mode, when on, upgrades `http:` pages and asks before falling
  back; see [Daily browsing](daily-browsing.md#privacy).
- A response the engine cannot display, or one marked as an attachment,
  becomes a download with a safe file name. A file is never opened by the
  browser on its own.

## How it is tested

- `navigation::tests`: well-formed, malformed and script-like addresses from
  each kind of source, with and without a click.
- `window::tests`: typed addresses and links from other applications.
- `window::browser_tests::a_hostile_page_cannot_reach_browser_pages_files_or_other_applications`:
  a page in the real browser tries `bitter:` actions, `file:`, `mailto:` and
  malformed addresses from scripts, frames and a scripted click. It stays
  where it is, history and bookmarks are untouched, and no question opens.
- `window::browser_tests::server_redirects_cannot_reach_files_browser_pages_or_other_applications`:
  a loopback server redirects twice, then to `file:`, `bitter:` actions,
  `mailto:`, `about:`, `vbscript:`, `javascript:` and `data:`. Each load
  ends on a problem page at the site's address; trying again asks the site
  again, no question opens, the session keeps no refused address, and
  history and bookmarks are untouched.
- `window::browser_tests::another_application_is_opened_only_after_a_question`:
  the question's text, default answer and one-at-a-time rule.
- `window::sandbox_tests::a_local_page_reads_no_other_file_and_opens_no_browser_page`
  and `window::sandbox_tests::a_web_page_loads_nothing_from_the_file_system`:
  a page opened from a file and a page from a web server try to read files
  outside their place with `fetch`, `XMLHttpRequest`, scripts, workers,
  frames, links and downloads, and to load a page of the browser. The
  results are listed in
  [Sandbox and page boundaries](sandbox.md#what-a-page-can-reach).
- `window::browser_tests::hostile_titles_and_addresses_cannot_script_internal_pages`:
  stored titles and addresses with markup do not run on internal pages.

## Limits

- The engine decides `blob:`, `data:` and `javascript:` targets. WebKit
  refuses top-level `data:` navigations by pages; this browser adds no rule
  of its own there.
- The application that opens an external link is chosen by the desktop, not
  by the browser.
