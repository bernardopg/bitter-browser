# Daily browsing

| Action | Shortcut |
| --- | --- |
| Open or close a tab | Ctrl+T or Ctrl+W |
| Open a private tab | Ctrl+Shift+N (also Ctrl+Shift+P) |
| Reopen a recently closed tab | Ctrl+Shift+T |
| Move between tabs in the current workspace | Ctrl+Page Up or Ctrl+Page Down |
| Switch to a tab by position, or to the last tab | Ctrl+1 to Ctrl+8, or Ctrl+9 |
| Move the current tab earlier or later | Alt+Shift+Left or Alt+Shift+Right |
| Select a numbered workspace | Alt+1 through Alt+5 |
| Mute or unmute the current tab | Ctrl+M |
| Pin the page to quick access, or remove its pin | Ctrl+Shift+B |
| Focus the address bar or command palette | Ctrl+L (also Alt+D, F6) or Ctrl+K |
| Back, forward or reload | Alt+Left, Alt+Right or Ctrl+R |
| Reload without the cache | Ctrl+Shift+R or Ctrl+F5 |
| Open the New Tab page in the current tab | Alt+Home |
| Bookmark the page, or remove its bookmark | Ctrl+D |
| Discard an address draft or stop a page load | Escape |
| Find in the page, next or previous match | Ctrl+F, Ctrl+G or Ctrl+Shift+G |
| Zoom in, zoom out or reset zoom | Ctrl+Plus, Ctrl+Minus or Ctrl+0 |
| Enter or leave full screen | F11 (Escape also leaves) |
| Show downloads | Ctrl+J |
| Print the page | Ctrl+P |
| Toggle Bitter DevTools | F12 or Ctrl+Shift+I |
| Pick an element to inspect | Ctrl+Shift+C |
| Show the Console, Network or Storage panel of Bitter DevTools | Ctrl+Shift+J, Ctrl+Shift+E or Shift+F9 |
| Clear browsing data | Ctrl+Shift+Delete |
| Show or hide the sidebar | F9 |
| Turn Zen Mode on or off | Ctrl+Alt+Z |
| Open or close the split view | Ctrl+Alt+S |
| Use the other pane of the split view | Ctrl+F6 |
| Main menu | F10 |
| Keyboard shortcuts | Ctrl+? |
| Preferences | Ctrl+, |

The main menu at the end of the toolbar lists the same actions with their
shortcuts, zoom buttons, **Keyboard Shortcuts** and **About Bitter
Browser**. The command palette (Ctrl+K) finds every command by name.

### Changing shortcuts

The table lists the default keys. **Keyboard Shortcuts** (Ctrl+?, the main
menu, or **Preferences › General › Customize Keyboard Shortcuts**) lists
every command with the keys it uses now, and lets you change them:

- **Change**: click a command and press the new keys. A shortcut needs
  Ctrl, Alt or Super, or a function key, so that it never takes a letter
  you type. Enter or **Set Shortcut** keeps it, Escape cancels.
- **Remove**: press Backspace in the same dialog.
- **Conflicts**: when another command already uses the keys, the dialog
  names it, and setting them moves them from that command. A warning icon
  marks shortcuts that clash, for example after an import.
- **Restore**: the undo button on a changed command gives back its default
  keys; **Restore All** does so for every command.

Ctrl+1 to Ctrl+9, F10, F11 and Ctrl+Q stay as they are. Shortcuts are saved
in the profile, so each profile has its own.

## New Tab page

A new tab shows the sites you visit most, with their icons. Hover a tile,
or reach it with Tab, to see its buttons:

- **‹ ›** move it one place earlier or later; you can also drag it.
- **✎** edits its name and address, **×** removes it.
- **Add site** (above the grid) adds a site by its address, such as
  `github.com`.

After the first change the grid is your own list of up to 12 sites, and
stays as you left it. **Use frequently visited** goes back to the sites you
visit most; sites you removed from that list stay hidden.

To open another page in new tabs, such as a search engine or GitHub, choose
**Preferences › General › New tabs open › A web address** and type the
address. **Customize** on the New Tab page goes there. Private tabs always
open the built-in page, so they never load a site by themselves.

## Profiles

The avatar at the foot of the sidebar opens **Profiles**. Hover over it
to see the active profile name. In **Profiles**, click the active avatar
to choose a PNG or JPEG up to 8 MiB and 32 megapixels. Removing the photo
restores the initials. The browser stores a small copy in the encrypted
profile database.

The gear opens **Preferences**. Under **Appearance ›
Language**, choose English (US) or Português (Brasil), then quit and reopen
Bitter Browser. The language applies to all profiles.

In **Profiles** (also in the main menu and command palette) you can
switch to another profile, make a new one, rename one, protect the one in
use with a password, and remove one with all its data. Each profile has its
own settings, history, bookmarks, tabs, folders, pins, sign-ins and site
data, in its own encrypted databases. `bitter-ui --profile NAME` starts
with a given profile. How the data is stored and protected is in
[Profiles and local data](profile.md).

## Sidebar shortcuts

Right-click the footer, or focus one of its buttons and press Shift+F10.
Check or uncheck a command to pin or unpin it. **Restore defaults** brings
back New Private Tab, History, Bookmarks, Downloads and Preferences. The
profile avatar stays available even if all shortcuts are removed. Extra
buttons wrap to another row. The selection belongs to the current profile.

## Quick access

Pins are sites kept one click away, as a grid of icons at the top of the
sidebar. They belong to the profile and show in all five workspaces.

- **Pin**: Ctrl+Shift+B on a web page, **Pin to Quick Access** in a tab's
  menu, or the command palette. The same command removes the pin of the
  page in view.
- **Open**: a click goes to the tab of the current workspace that is already
  on that site, or opens the pin in a new tab. Middle-click or Ctrl+click
  always opens a new tab.
- **Arrange**: the secondary mouse button, the Menu key or Shift+F10 on a
  pin opens its menu. **Customize Pin** lets you rename it or choose an
  emoji. The menu also offers **Open in New Tab**, **Move Earlier**,
  **Move Later** and **Remove Pin**.

A profile keeps up to 24 pins. Leave the emoji field blank to use the
site's favicon. If there is no favicon in the profile, the pin uses the
first letter of the hostname after `www.` (for example, E for
`https://www.example.org`). Private tabs cannot create quick-access pins.

## Folders

Folders group the tabs of a workspace in the sidebar. They come first in
the list, each with its tabs indented below, and the tabs outside folders
follow.

- **Make one**: use the folder button next to **New Tab**, **New Folder**
  in the command palette, or **Move to Folder → New Folder…** in a tab's
  menu. The last option also moves the tab into the folder.
- **Fill it**: **Move to Folder** in a tab's menu lists the folders of the
  workspace. **Remove from Folder** takes the tab out. A copy of a tab, a
  window it opens and **New Tab in Folder** open inside the same folder.
- **Open and close**: a click or Enter on the folder's header. A closed
  folder hides its tabs, except the one in view. Ctrl+Page Up and Ctrl+Page
  Down step over hidden tabs.
- **Customize**: open the folder's options button or use the secondary
  mouse button, Menu key or Shift+F10 on its header. **Customize Folder**
  edits its name, emoji and accent color. **Delete Folder** keeps its tabs
  open outside the folder.
- **Pin and reopen**: **Pin Folder** moves it above unpinned folders and
  keeps its tabs when the browser restarts, even with **Restore previous
  tabs** turned off. Choose **Open All Tabs** to expand the folder and
  load all its tabs at once. Until then, tabs load as you select them.
- Alt+Shift+Left and Alt+Shift+Right move a tab within its folder, or among
  the tabs outside folders.

With ordinary session restore on, unpinned folders also come back on
restart. Empty folders and their appearance are kept under the same rules.
A workspace keeps up to 50 folders. Moving a tab to another workspace
takes it out of its folder. The browser excludes private tabs from every
saved folder.

## Tabs in the sidebar

Click a tab, or press Enter on it, to go to its page. With the keyboard in
the list, the arrow keys select the tab above or below and stay in the
list. Middle-click a tab to close it. The secondary mouse button, the Menu key or
Shift+F10 on a tab opens its menu: **Reload**, **Duplicate**, **Mute or
Unmute**, **Unload Tab**, **Open in Split View**, **Copy Address**, **Pin to Quick Access**,
**Move to Workspace**, **Move to Other Workspace**, **Move to Folder**, **Close** and **Close Other Tabs**. A duplicate opens right after the original. A tab
moved to another workspace keeps its loaded page and the browser follows
it there. A tab that plays sound shows a speaker button; press it to mute
the tab, and again to unmute it.

The numbered buttons select workspaces 1 through 5. Each remembers its own
tabs, folders, order and selection. **Move to Workspace** in a tab's menu
lets you choose the destination. The original **Move to Other Workspace**
still switches between 1 and 2. From 3, 4 or 5 it advances to 4, 5 or 1.
Closing the last tab
in the active workspace creates a fresh New Tab there. Ctrl+Shift+T reopens a
closed page at its previous position and selects it in its original workspace.
The other workspaces keep their tabs and selection.

Ctrl-click or
middle-click on a web link makes a background tab. Clicking a link that
requests a new window opens it in the current workspace. Windows a page opens
with `window.open`, such as sign-in and payment pop-ups, open as the next tab
and keep their connection to the page that opened them; when they close
themselves, the browser returns to that page. Pages cannot open windows
without a click or key press.

The context menu opens links, images and media in a new or background tab,
and searches selected text with the configured provider. Hovering a link
shows its address in the page's bottom corner. Address suggestions
can switch to an existing tab in any workspace. History and bookmarks are
queried locally after a 90 ms typing pause, with SQLite reads on a worker.
Entering a search and confirming sends it to the configured provider.
Ctrl+L focuses and selects the address. Enter commits the draft. Escape in
the address bar restores the active tab's address and dismisses suggestions,
including when no suggestions are shown. Escape outside an address edit
can stop a pending load.
Links opened from other applications open in a new tab of the running
window, in the workspace on the screen. A link that arrives while the
browser asks for the profile's password opens after it. Only `http`, `https` and `file` addresses are accepted. A web page
cannot open files on your computer or the browser's own pages, and a link
for another application, such as `mailto:`, asks first. The
[navigation policy](navigation-policy.md) lists every rule.

A tab that shows a file from your computer (a `file:` address) comes
back when the browser restarts, as other tabs do. The session keeps the
file's path in the encrypted profile. History and quick access still leave
local files out, and a private tab is never kept. If the file was moved or
deleted, the tab shows "Could not load this page"; reload it when the file
is back. The Flatpak can read only your download folder and files the
desktop hands to it, such as a file opened with the browser from a file
manager. After a restart, a file from elsewhere may show the same page:
open it again the same way.

The toolbar shows loading progress with a Stop button while a page loads.
Connection and certificate failures show explanatory native pages with
retry; a refused certificate page says why, such as an expired certificate
or one issued for another site, and cannot be bypassed. HTTP error
responses still display the page sent by the server. When the server sends
none, the browser says what the error means and shows its number.
When the computer is offline the page says so, and it loads again by itself
when the connection returns: at once for the tab in view, and when you
select them for the others. A tab whose page crashed shows a recovery page;
Reload brings it back.

### Split view

The split view shows two tabs from one workspace side by side. The two
tabs share one sidebar row in pane order when both are visible. Each keeps
its own close button and context menu. Closing the split restores the
individual rows in their original positions.

![Two tabs side by side in the split view, with the left pane in use](assets/screenshots/split-dark.png)

- **Open in Split View** in a tab's menu shows that tab on the right of the
  tab on screen.
- **Toggle Split View** (Ctrl+Alt+S, also in the command palette) shows the
  tab on screen beside the next tab of the list, or the one before it at
  the end of the list. A workspace with a single tab gets a New Tab for the
  right pane. The same command closes the split view.
- **Close Split View** in the menu of either tab also closes it. Both tabs
  stay open.

One pane is in use at a time; a line above it shows which. The toolbar, the
address bar, find, zoom and the shortcuts act on that pane's tab. Click a
pane, move the keyboard focus into it, press Ctrl+F6 (**Focus Other Split
Pane**) or select its tab in the sidebar to use it. **Swap Split Panes** in
the command palette exchanges left and right. Drag the divider to give one
pane more room; a new split view starts in the middle.

Selecting a third tab shows that tab alone. The split view comes back when
you select one of its two tabs. There is one split view at a time: a new one
replaces it. It ends when one of its tabs closes or moves to the other
workspace. A page that enters full screen, such as a video, covers the
other pane until it leaves full screen.

The split view is saved with the session and restored at startup, when
session restore is on or both tabs are in a pinned folder; both of its tabs
then load. A split view with a private tab is not saved. While it is on
screen, neither of its tabs is unloaded.

### Unloading tabs to save memory

An unloaded tab gives back the memory of its page: the browser closes the
page's engine view, and with it the page's web process. The tab keeps its
place, title, icon, folder and mute state, and its row fades until you open
it. Opening it loads the page again where it was, with its Back and Forward
history.

- **Unload Tab** in the tab menu unloads one tab. The tab on screen stays
  loaded.
- **Unload Inactive Tabs** in the command palette (Ctrl+K) unloads every
  other tab that the automatic rule below would unload, now, and says how
  many it unloaded.
- **Preferences → General → Memory → Unload inactive tabs** unloads tabs
  nobody has opened for 15 or 30 minutes, or 1, 2 or 4 hours. The default
  is *Never*. The browser checks once a minute.

A page that holds text you typed, a changed choice in a form, or text in a
focused editable area is never unloaded, by hand or automatically; the
browser asks the page in a separate script world that the page cannot see.
Automatic unloading also keeps pages that are loading, play sound, use the
camera, microphone or screen, or are joined to another open tab through
`window.opener`, such as a sign-in pop-up. The check sees the page's main
frame only: text typed into an embedded frame from another site is not
seen.

## Pages, zoom and full screen

Find in page highlights every match, counts up to 1,000 matches and wraps
around the page. Enter and Shift+Enter move between matches; Escape closes
the bar. Switching tabs closes it too. Zoom steps between 30% and 300% and
is remembered for each site; Ctrl+0 returns the site to the default zoom set
in Preferences. Full screen hides the
sidebar and toolbar. Videos and pages that request full screen use the same
mode, and Escape returns control to the page in that case. The window keeps
its size and maximized state between launches when the GSettings schema is
installed, as it is in Flatpak and Meson installations. Tabs show the site
icon; restored tabs show the stored icon before their page loads.

## Bitter DevTools

See [Developer tools](developer-tools.md) for a walkthrough with screenshots.

Turn on developer tools first. Then open a panel with its command, from
the command palette (Ctrl+K) or with its keys:

| Command | Keys |
| --- | --- |
| **Show Console** | Ctrl+Shift+J |
| **Show Network** | Ctrl+Shift+E |
| **Show Storage** | Shift+F9 |
| **Open Bitter DevTools** | None: it opens the panel you looked at last |

Network and Storage use the keys Firefox gives its panels of the same
name. None of the keys is used by another command, by GTK, by WebKit or
by the page. Change them in **Keyboard Shortcuts** (Ctrl+?), as
any other shortcut. When the panels are open, a command switches to its
panel and moves the keyboard into it.

The panels open in the tab's dock,
which remembers its side and size.
**Move Inspector to the Other Side**
moves them too. A narrow dock replaces the panel tabs with a menu.
Each tab has its own panels. Reload the page to capture
startup messages and requests. Close the panels with the close button of
their toolbar to stop recording in an ordinary tab. An automation client
that is already watching a tab shares the log. The Console's and the
Network panel's **Clear** empty only the panel, and the client keeps
reading every message and request.

- **Console** lists each message with its level, source and repeat count,
  and its time when you hover over it; adjacent identical messages from the same source make one row.
  A long message shows its first line: press Enter or double-click the
  row for all of it. Filter by text or source, and choose the levels in
  the **All Levels** menu. Ctrl+C or the row's menu copies a message;
  **Copy All** and **Save as Text** take the rows the filter shows. Type
  JavaScript and press Enter to evaluate it: the command and its result
  appear in the panel only. Up and Down recall commands. Only execute
  code you trust.
- **Network** lists each request with its file name (hover over it for
  the address), method, status, type,
  initiator, size, time and a waterfall bar. Errors and 4xx answers carry
  an icon and a color; a request with no answer says *Failed*, and one
  the browser blocked after a redirect (a content filter, a blocked
  address, offline mode) says *Blocked*. A request a filter blocks before
  it starts is not listed: the engine does not report it. Filter by type,
  by status or by text (address, method, status or type). The line at
  the bottom counts the requests, the bytes transferred and decoded, and
  the time from the start of the first request to the end of the last,
  for the rows the filters show. **Clear** hides the requests so far.
  A narrow list keeps the address, status and time visible first.
  Select a request and turn on **Details**. The details appear beside
  the list in a wide dock and below it in a narrow one. *Headers* shows the address,
  status, redirects, type, size and time, and the request and response
  headers. *Payload* shows the query string, and the form fields or the
  body the page sent with `fetch`, `XMLHttpRequest` or a form. *Response*
  shows the body: text with colors for JSON (formatted), HTML, CSS and
  JavaScript, colored up to the first 512 KiB; an image as a picture;
  a message for a binary body, or one over 2 MiB (read it with
  `bitter-cli agent body`). *Timing* shows the phases the page measured
  for its own requests. Right-click a row, or press the menu key, to
  copy it as a `curl` command (without cookies and authorization, or
  with them if you choose that item), copy its address, or block its
  address. **Copy** copies the rows shown; **Export** saves or copies
  every request since the last clear as HAR, also those the filters
  hide. **Offline** cuts the window's tabs off from the network, and the
  throttling list slows them down: Fast 4G (40 ms, 9,000 kbit/s), Slow
  4G (150 ms, 1,600 kbit/s), 3G (300 ms, 750 kbit/s) or Slow 3G (400 ms,
  400 kbit/s). These conditions and the blocked addresses hold for every
  tab of the window and are the same ones `bitter-cli agent offline`,
  `agent throttle` and `agent block` set; **N blocked** unblocks them
  all. Known credential headers are masked in *Details* and HAR. URLs,
  bodies and console messages can still contain secrets.
- **Elements** shows the page's HTML, with the body selected. Click an
  arrow to open an element (with Alt, everything in it) and a line to
  select it, or enter a CSS selector and press Enter to see its first
  match.
  **Rules** lists matching author rules and inline styles. Cross-origin
  CSS comes from the current tab's loaded responses, without another
  request. Hover over a file name for its address. WebKit resolves the
  order of matching declarations. A crossed-out declaration lost to
  another one, and a mark on the left means only part of a shorthand
  lost. Hover over a declaration to read its status.
  **Computed** shows the final values, including the effects of inheritance
  and animations. A warning appears when the list is
  incomplete, for example after clearing data, for unavailable responses,
  advanced nesting or container queries. The panel inspects up to
  200,000 rules for at most 0.6 seconds and displays up to 600
  declarations, the ones that win first. It reads up to 4 MiB
  of cross-origin UTF-8 CSS per snapshot, at most 2 MiB per response.
  Select a declaration to copy it into the editor. Press Enter or the
  check mark to apply an inline style.
  The minus button removes that inline declaration. Reloading discards
  these edits.
  **Layout** shows the margin, border, padding and content dimensions
  in CSS pixels. Hover over a number to highlight the region briefly.
  Click or Tab to a number, edit it and press Enter to apply it inline.
  Bare numbers use pixels. Leaving the field without pressing Enter
  cancels the edit. For `border-box`, the center shows the content size
  but editing it starts from the CSS size including padding and borders.
  For a grid it also shows tracks and gaps. Select a node
  to highlight it briefly, or toggle the grid button for a persistent
  [layout overlay](developer-tools.md#inspect-the-layout-on-the-page)
  with grid lines, area names or flex axes.
- **Storage** lists the site's cookies, local storage or session
  storage; choose the area at the left of its toolbar, where each says how
  many entries it holds. Cookies come from
  the browser's cookie store, so cookies that scripts cannot read
  (`HttpOnly`) are listed too, with domain, path, expiry and the
  `HttpOnly`, `Secure` and `SameSite` flags. Choose a row to put it in
  the fields, change the value (and, for a cookie, the expiry, as
  `YYYY-MM-DD HH:MM` in local time, or empty for a session cookie), and
  press **Save** or Enter. A name that is not listed makes a new entry; a
  new cookie belongs to the page's host and the root path. The trash
  button removes the entry named in the fields, and **Clear All** removes
  every entry of the area. **Clear Site Data…** asks first, then removes
  the site's cookies, local and session storage, databases, service
  workers and caches of its scripts, as **Clear Browsing Data** does for
  cookies and site data; this signs you out of the site. The panel reads
  the area again when the page has loaded. Changes affect the real site
  and persist after the panel closes.
- **Performance** takes a snapshot of navigation timing, node count
  and up to 100 recent performance entries. The bars share a time scale.
  Choose one for its start time, duration, initiator and transfer size
  when available. Refresh after an interaction.

The log holds the last 500 messages and 500 requests; the Console says
how many older messages it dropped. **Preserve log** keeps them across
navigation. Bodies are limited to 2 MiB each and
32 MiB in total. Text previews stop at 2,000 characters.

Use **Storage → IndexedDB** for read-only database browsing.
Open **Debug** to search recorded console messages and errors.
For breakpoints, stepping, CPU and memory profiling, see
[debugging the current tab](developer-tools.md#debug-the-current-tab).
Click a source in Console to select that location. Refresh for new messages.
Open **Debug → Sources** to attach to this tab. Close the dock to detach.

## Layout and Zen Mode

**Preferences > Appearance** sets how much room the browser controls take.
Every option is off or at its original value until you change it.

- **Density** sets the height of tabs, folders, quick-access pins, the
  workspace switcher and the toolbar. *Comfortable* is the original layout.
  *Compact* makes tab rows about 31 pixels high (from 38) and the toolbar 42
  (from 50). *Ultra Compact* makes tab rows about 26 pixels and the toolbar 36,
  with a narrower sidebar and smaller text in the tab list.
- **Hide sidebar automatically** lets the sidebar float over the page as a
  card. Point at the left edge of the window and it slides in; it slides
  out when the pointer leaves it. It stays out while one of its menus is
  open. F9 slides it in from the keyboard; it then stays until the pointer
  has passed over it, or F9 is pressed again.
- **Hide toolbar automatically** does the same for the toolbar at the top
  edge of the page. Ctrl+L, Ctrl+T and other commands that need the address
  bar bring it in, and it stays while you type an address. The thin loading
  line stays at the top of the page while the toolbar is hidden.
- **Zen Mode** (Ctrl+Alt+Z, or **Toggle Zen Mode** in the command palette)
  turns both switches on at once, leaving only the page. Pressing it again
  turns both off. The choice is saved like the switches.
- **Toolbar Buttons** hides Back and Forward, Reload, or the sidebar button.
  Their keyboard shortcuts keep working. The address bar, the main menu and
  the downloads button (while there are downloads) always show.

The layout follows the preferences at once, without a restart. Full screen
still hides both bars and their edges.

## Permissions

Sites ask before they show notifications, use your location, camera or
microphone, or read the clipboard. The question appears in a bar above the
page and the answer is remembered for that site (its scheme, host and port).
Screen sharing is asked every time. Leaving the page withdraws unanswered
questions. A site that asks from a background tab shows a notice. Change or
forget answers from the address bar icon, or in Preferences → Permissions.
Pages can read the remembered answer through `navigator.permissions`.

An **Allow** answer for location, camera, microphone or the clipboard is
forgotten after 90 days without use; the site then asks again. Each use
starts the 90 days anew. A **Block** answer and notification answers are
kept until you change them. Preferences → Permissions shows how many days
each answer has left. An answer given in a private tab holds for that
request only.

## Private tabs

Ctrl+Shift+N, **New Private Tab** in the main menu or the command palette
opens a private tab. It has a mask icon and a tinted row in the sidebar, and
the address bar is tinted while it is shown.

| Not kept | Kept |
| --- | --- |
| History and address suggestions | Files you download (the saved download list does not name them) |
| Cookies, sign-ins, site data and cache, once the last private tab closes | Bookmarks you save |
| Zoom levels and permission answers | |
| The tab itself: it is not saved, restored or reopened with Ctrl+Shift+T | |

- All private tabs share one separate engine session, so a sign-in made in
  one private tab works in another. Ordinary tabs do not see it, and
  private tabs do not see the cookies of ordinary tabs.
- The session ends when the last private tab closes. **Close All Private
  Tabs** in the command palette ends it at once.
- A link opened from a private tab, a copy of it and a window it opens are
  private too.
- Content blocking, HTTPS-only mode, the cookie and tracking preferences and
  the proxy apply as in ordinary tabs.
- Websites, your network and your internet provider can still see what you
  visit. A private tab does not hide your address or encrypt anything that
  an ordinary tab would not.

## Privacy

**Content blocking** is on by default. A small built-in list works at once;
EasyList and EasyPrivacy are downloaded from easylist.to into the profile,
converted to WebKit content blocker rules and compiled by WebKit, which
caches the result. Lists refresh every four days and from Preferences →
Privacy → Update Now. Each list comes over HTTPS from its published
address, in a private session without cookies or cache; a download is
accepted only when it looks like a filter list (an `[Adblock` header and
more than ten rules) and is no larger than 8 MiB. A failed update (an
error page, an oversized answer, no connection) keeps the previous lists,
which go on blocking, and Preferences says that the update failed until
the next one succeeds. There is no signature to check: easylist.to
publishes none. Filters
that WebKit cannot express (regular expressions, scriptlets, `$csp`,
`$redirect` and similar) are skipped rather than approximated. Turn blocking
off for a site from the address bar icon.

**HTTPS-only mode** (off by default) loads `http:` pages over HTTPS: the
secure version is asked for instead, before any plain request is sent,
whether you type the address, follow a link or a bookmark, go back, or a
page redirects or sends a form there. When a site has no secure version, or
sends the browser back to HTTP, a warning page offers to try again or
continue over HTTP for that site until the browser closes. Local names (`localhost`, single-label hosts, `.local`,
`.lan`, `.home.arpa`, `.internal`, `.test`) and private or loopback
addresses stay on HTTP.

**Tracking and cookies.** Cross-site tracking prevention (WebKit's
Intelligent Tracking Prevention) is on by default, and so is blocking
third-party cookies, which WebKit also does by default.

**Clear browsing data** removes history, cookies and site data, cached
files and the download list, for the last hour, day, week, four weeks or all
time. The download list, the cached files and the site icons are always
cleared completely. WebKitGTK cannot pick
cookies by age, so for a time range the browser removes the cookies of the
sites you visited in that range; "All time" removes every cookie. What stays
on disk afterwards is in
[Profiles and local data](profile.md#what-clearing-leaves). To remove
one page from history, open History (Ctrl+H) and press × on its row.

Spell checking follows your system languages and needs the matching
dictionaries (for example `hunspell-en_us`). Developer tools can be turned
off in Preferences → Advanced.

## Video

YouTube and other sites play through GStreamer. Install `gst-plugins-good`
(VP9, WebM, Opus), `gst-plugins-bad` and `gst-libav` (H.264, AAC); add
`gst-plugin-va` for hardware decoding on Intel and AMD graphics. Encrypted
media (Widevine DRM) is not available in WebKitGTK, so Netflix, Disney+,
Prime Video and Spotify's web player do not play.

## Downloads

Files the engine cannot display, and responses the server marks as
attachments, are saved to the XDG download directory, usually `~/Downloads`.
Names suggested by the server are reduced to a single file name. Path
separators, control characters and leading dots are removed, and an existing
file is never replaced: a second `report.pdf` is saved as `report (1).pdf`.
The Downloads button appears after the first download. It lists progress
and lets you cancel, open the file or show it in its folder. Finished downloads
stay listed after a restart until you clear them.

## Bookmarks

On a web page, a star at the end of the address bar shows whether the page
is a bookmark: hollow when it is not, filled when it is. Press the star or
Ctrl+D to save the page or to remove its bookmark. To remove a bookmark
from the list, open Bookmarks (Ctrl+B) and press × on its row. Only the
Bookmarks page itself can remove bookmarks, and only the History page can
remove history entries; a link on a web page cannot.

### Editing bookmarks

Open a bookmarked page and press Ctrl+Shift+D, choose **Edit Bookmark Title**
in the command palette, or press ✎ on a row of the Bookmarks page. The dialog
edits the title and the address. Save keeps the bookmark's place in the list.
The address must be a web address without a user name or password, and it
cannot be the address of another bookmark. Escape closes the dialog and
discards the draft.

### Backup and other browsers

Preferences → Advanced → **Backup** exports bookmarks as an HTML file that
other browsers import, exports bookmarks and history as a backup file, and
imports either kind. See [Backup, export and import](backup.md).

## Proxy

Preferences → Advanced → **Network** chooses how the browser reaches the
internet:

- **System settings** (the default) follows your desktop's proxy settings
  or the environment. [Which one](#what-system-settings-follows) depends on
  the desktop and the package.
- **No proxy** connects directly, whatever the system says.
- **Manual** uses the address you enter, such as
  `http://proxy.example:8080` or `socks5://127.0.0.1:1080`, except for the
  hosts listed under "No proxy for" (`localhost, .example.org, 10.0.0.0/8`).
  Press Enter in a field to apply it.

A manual proxy is used only once its address is valid; until then the
previous setting stays in effect. An address with a user name or password is
refused, because the configuration file is plain text. The address is kept
when you switch to another mode. Private tabs use the same proxy. Filter
list downloads follow the system settings.

### What "System settings" follows

The browser asks GLib, the library under GTK, which looks in these places
(measured on 2026-12-22 with glib-networking 2.90.1 and libproxy 0.5.12):

| Where the browser runs | What it follows |
| --- | --- |
| GNOME, Budgie | The desktop's proxy settings only, with an automatic configuration (PAC) address too. `http_proxy` and the like are **not** used |
| KDE Plasma | `http_proxy`, `https_proxy` and `no_proxy`, then Plasma's proxy settings |
| Cinnamon, MATE, Pantheon | The same variables, then the desktop's proxy settings |
| Hyprland, Sway, Xfce, LXQt, COSMIC | The variables only |
| The Flatpak, on any desktop | What the desktop portal answers. It looks in the places above, with the variables of your login session |

- The variables must be set where the browser starts. A variable that a
  shell sets does not reach a browser started from the menu.
- **In the Flatpak**, a variable given to the application alone, with
  `flatpak run --env` or in the terminal you start it from, has no effect.
  Set it for the login session, or use **Manual**.
- `all_proxy` is not used. Set `http_proxy` and `https_proxy`.
- Hosts in `no_proxy`, or in the desktop's own list of exceptions, are
  reached directly.
- On GNOME a change of the settings applies at once. A change of a variable
  needs a new start of the browser, and for the Flatpak a new login.

The smoke test (`system_proxy` in `scripts/daily-smoke.py`) checks the
variables, the GNOME settings and the Plasma settings on the native browser,
and the portal on the Flatpak. The desktops in the other rows, the PAC
address and `all_proxy` were checked by hand with GLib's resolver, with the
desktop's name set, not in a session of that desktop. On openSUSE, libproxy
also reads `/etc/sysconfig/proxy`; that was not tried.

## Command line and default browser

```sh
bitter-ui https://example.org        # opens in the running window, if any
bitter-ui --version
bitter-ui --debug-info               # versions of WebKitGTK, GTK and libadwaita
bitter-ui --help
bitter-cli https://example.org       # launcher with the same behavior
bitter-cli --version
xdg-settings set default-web-browser br.com.bebitterbebetter.browser.Bitter.desktop
```

`--debug-info` prints the same versions as the Debugging Information of
the About dialog; add them to a bug report.

`bitter-cli agent` drives a separate browser for scripts and AI agents; see
[Automation](agents.md).

`bitter-cli` is a small launcher installed next to `bitter-ui`. It accepts
`-h`/`--help` and `-v`/`--version`, rejects unknown options with exit code 2,
and passes every other argument to `bitter-ui` (everything after `--` is
passed unchanged). It runs the `bitter-ui` next to it, or the program named
by `BITTER_BROWSER_BIN`, and returns its exit code. Both use the same
default profile. The supported launcher contract uses one profile.

Give full addresses with their scheme. A bare name such as `example.org` is
treated as a file in the current directory, as with other GTK
applications.

Under Flatpak, use `flatpak run br.com.bebitterbebetter.browser.Bitter` with the same
arguments. **Preferences > General > Default browser > Make Default** sets the
default browser from inside the browser; desktop environments can also set it
in their settings. [Distribution](distribution.md#make-bitter-browser-the-default-browser)
lists the setting on each desktop.

## Verification

Run the local WebKit smoke test and optionally collect startup samples. Install
OpenSSL to generate the certificates for the test. Its trusted-certificate
scenario runs the browser under `scripts/test-authority.sh`, which needs
bubblewrap that can run inside itself or passwordless `sudo`; see
[A trusted test authority](navigation-policy.md#a-trusted-test-authority).

```sh
cargo build -p bitter-ui -p bitter-cli --locked
scripts/headless-session.sh --screen 1440x1000x24 -- \
  python3 scripts/daily-smoke.py target/debug/bitter-ui --launcher target/debug/bitter-cli --benchmark-samples 5
```

The harness uses disposable profiles and loopback only. It checks navigation,
history suggestions, workspace synchronization, background link behavior,
reopening and reordering tabs, network error recovery, session restoration
after terminating the browser process, links handed over by a second
launch, downloads with hostile and repeated names, find in page, zoom, full
screen, favicons, window size persistence and the command-line options,
pop-ups that keep `window.opener` and close themselves, a notification
permission that is remembered and reported to the page, the context menu,
Bitter DevTools, element hiding by the built-in filter list and the site,
clearing and permissions panels. It also checks that a split view follows
Ctrl+F6 and a click, and comes back after a restart. Filter list downloads are disabled in the
test through `BITTER_OFFLINE_FILTER_LISTS`; the unit test
`content_blocking::tests::maintained_lists_are_downloaded_checked_kept_and_refreshed`
serves the lists from a loopback server instead and follows them through
download, blocking, three failed updates and a refresh of stale lists. It
also checks that the 50-tab and
100-tab fixtures request only the selected page at launch. Time ends when
the window becomes visible. RSS covers the browser process and excludes
separate WebKit helper processes. These are X11 local measurements.

The same command with `--wayland` after `scripts/headless-session.sh`
runs the smoke test on a headless Weston compositor, as the CI job *Tests
on Wayland* does (`BITTER_WESTON` names another Weston executable). There
is no `xdotool` or X Test on Wayland, and Weston's headless backend has no
keyboard or pointer. The harness opens addresses in a new tab and runs
commands such as Reload, Pin and Split View through the window's actions
on the session bus, and drives pages through the automation socket. The
steps that need real input are skipped: typing in the address bar, a
dialog or the command palette, clicks, and the key that allows control of
a person's window. Each prints `skipped on Wayland:` with its reason, and
the run ends with their count. On Wayland `--screenshots` takes no
pictures, and a benchmark's time ends when the window's actions are on
the session bus.

Local baseline on a Core i7-1255U with WebKitGTK 2.54.2 and a debug build.
Five fresh profiles per scenario ran serially under Xvfb. These timings
include GTK initialization and vary with host load.

| Saved tabs | Median to visible window | Range | Median browser RSS | Restored page requests per launch |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 339 ms | 322–1345 ms | 224.4 MiB | 0 |
| 50 | 811 ms | 572–843 ms | 220.3 MiB | 1 |
| 100 | 875 ms | 430–1931 ms | 222.9 MiB | 1 |
