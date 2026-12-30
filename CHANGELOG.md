<!-- markdownlint-disable MD024 -->
# Changelog

All notable changes to Bitter Browser are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.9.8] - 2026-12-30

### Fixed

- On local X11 displays with NVIDIA's 390 driver on the primary GPU,
  Bitter uses Cairo for GTK so workspace numbers, sidebar controls and the
  bottom of the page stay visible in restored windows.

## [0.9.7] - 2026-12-29

### Added

- View cache entries and service worker registrations for the current
  site in the Storage panel. Refresh the list or clear the site's data.

### Changed

- Browser diagnostics omit raw errors and paths. Automation audit logs
  identify connections by local numbers. Older log files remain unchanged.
- Debian, RPM and portable builds fetch locked crates before compiling
  with Cargo offline.

### Fixed

- Clearing browsing data now empties the DevTools Network panel
  immediately, including hidden requests and response details.

- Minimal Debian and Ubuntu installations now pull in the certificate
  bundle required for HTTPS and repository updates.

- On first launch without a keyring, both profile protection choices
  stay visible. The password length rule appears before submission (#248).

- On x86-64 processors without SSE4.1, avoid a WebKit crash in canvas
  and WebAssembly code by disabling the DFG JIT and WebAssembly unless
  explicitly configured. A notice explains the limitation (#247).

## [0.9.6] - 2026-12-24

### Security

- A page asks for permissions, such as location or notifications, in its own
  name while another one is on its way. For a moment after you opened a new
  address, a request of the old page counted as one of the new site and used
  the answers you gave to that.

### Changed

- With the interface in Portuguese, about 160 texts that were still in
  English are translated: error messages of the profile, the passwords and
  the settings, the menus of the Network panel, names of keys, tooltips,
  notes in dialogs, and the help and the errors of `bitter-cli`.
- The encryption of the profiles uses OpenSSL 4.1.0 instead of 3.6.3, whose
  series is out of support. Profiles stay as they are.

### Fixed

- `bitter-cli --help` lines up the options again.
- Screen readers say what every list, field and button is for. The tab
  lists, the search of the command palette, the close button of *Find in
  Page*, the address suggestions, several lists in Preferences and dialogs,
  and the filters and outputs of Bitter DevTools had no name. On systems
  with GTK 4.22, such as Ubuntu 26.04, neither did the items of the menus.
- With the desktop's high contrast on, the pages of the browser (New Tab,
  *Bookmarks*, *History*, private tabs and problem pages) and the secondary
  text of the window follow it.
- In a small window, or on a screen at 200%: the rules of the *Elements*
  panel stay inside the window, an empty panel of Bitter DevTools shows its
  text instead of only an icon, and the notes of a private tab fit in split
  view.
- A web page that answers with an error and sends no page, such as a *404*
  or a *500*, says so instead of leaving the window blank.
- Going back inside a site that changes its address without loading, as
  many web applications do, updates the address of the tab. The saved
  session and the bookmark star used the address before.
- Stopping a page right after opening it returns to the page on the screen
  and its address. The tab could keep loading for good.
- *Bookmarks* or *History*, opened right after a new tab, no longer stay
  blank at times and leave the tab without an address. A new tab that you
  stop before its page arrives keeps its address too.
- A link that you open from another program while the browser asks for the
  profile's password opens after it. It was lost before.
- The arrow keys walk the whole tab list. The first one moved the keyboard
  to the page. Enter, or a click on a tab, goes to its page.

## [0.9.5] - 2026-12-23

### Fixed

- The Flatpak bundle of a release, and the installer with `--method
  flatpak`, install on a system that does not have the browser. Flatpak
  refused the bundles of 0.9.4 there, because they name the signed
  repository but had no signature of their own. Updating from an older
  Flatpak and installing from the repository worked.
- *Bookmarks*, *History* and the New Tab page no longer stay blank at times
  when their list changes several times while they load.

## [0.9.4] - 2026-12-22

### Added

- Each release publishes what its Flatpak bundles were built with: the
  commits of the GNOME runtime, the GNOME SDK and the Rust extension, in a
  `.flatpak-build.txt` file beside each bundle.
- Packages for Arch Linux ARM (aarch64): the AUR recipes, and a signed
  pacman repository, `[bitter-browser-aarch64]`, that the one-line installer
  sets up.
- The Flatpak updates with `flatpak update`, from a signed repository on the
  website. If you have the Flatpak of 0.9.3 or older, run the installer with
  `--method flatpak` once more, or see
  [Flatpak](docs/distribution.md#flatpak).

### Changed

- The *Elements* panel shows the whole HTML of the page: doctype, tags with
  their attributes, text, comments and closing tags, in color and indented.
  Several branches can be open at once, and they stay open on a refresh.
  See [the guide](docs/developer-tools.md#read-the-pages-html).
- *Bitter DevTools* is smaller and tidier in every panel: one size of text,
  lower rows and toolbars, and fewer lines of buttons. Requests, sources
  and performance entries are named by their file; hover over one for its
  address. Each area of *Storage* says how many entries it holds, and the
  fields for editing sit below the list.
- On openSUSE Tumbleweed the one-line installer installs the `.rpm` and adds
  its signed repository, so `zypper dup` updates the browser. It replaces
  the portable copy that earlier installers put there; the profile stays.
  The package needs a font, without which GTK crashes at start.

### Fixed

- Letters in *Bitter DevTools* are no longer cut at the top on screens
  drawn by the graphics card.
- *Elements* finds the rules of an element on sites with large style
  sheets, such as YouTube, and lists the ones that win first. It stopped
  after 3,000 rules and could leave them out.
- The Console applies the format marks of `console.log`, such as `%s` and
  `%c`, instead of showing them. The colors of `%c` are shown where they can
  be read.
- The Console lists what a page writes with `console.group`,
  `console.table`, `console.assert`, `console.count`, `console.time`,
  `console.dir` and `console.trace`. They were missing. Groups can be
  closed, and tables have columns.
- *Rules* lists the rules inside `@container` and `@scope` that are for the
  element, instead of saying that some rules are missing.
- An edit in *Elements* is no longer lost when the dock changes size before
  the page answers.
- An empty field or a wrong selector in *Elements* is no longer listed as an
  error of the page in the Console and Debug.
- Drop-down lists that a site colors look as the site means them, such as
  white text on a dark page. The engine painted its own light box over the
  site's background, so white text could not be read. Lists without a
  background of their own keep the system look.
- `bitter-cli agent` and the MCP server reach a browser that runs in the
  Flatpak from outside its sandbox and from another `flatpak run`. The
  browser refused every such client as another user.
- In the Flatpak, the automation calls `mock`, `redirect` and `headers`
  reach every request, as they say. The web processes could not load
  the browser's extension there, so the engine's own requests went out
  unchanged.
- `install.sh --uninstall` on Arch Linux no longer deletes other
  repositories from `/etc/pacman.conf`. If the address in our section had
  been changed, it removed everything after it.
- *Clear Browsing Data* removes cached files for every time range. For any
  range but "All time", the cache stayed on disk.
- The website data of a removed profile stays removed. The engine could
  write some of it again just after the removal.
- *Clear Browsing Data* leaves no addresses behind. The site icons, the list
  of sites that asked for HTTPS only and the storage directory of an open
  site kept the names of visited sites, and tracking prevention noted the
  sites again after a time range was cleared. The icons in the sidebar
  and on the New Tab page come back with the next visit.
- Uninstalling leaves less behind: `install.sh --uninstall` also removes the
  RPM repository's key, pacman's copy of the repository and the package's
  entry in dpkg, and no empty license directory stays. The guide has a new
  section, [Uninstall](docs/distribution.md#uninstall).

## [0.9.3] - 2026-12-18

### Added

- Five numbered workspaces, custom profile photos and configurable sidebar
  shortcuts. Right-click the shortcuts to pin or unpin them.
- US English and Brazilian Portuguese in Preferences. The selection applies
  across profiles on the next launch.
- JavaScript breakpoints, stepping, CPU and memory profiling and heap
  snapshots in the current tab. An optional isolated mode opens trusted
  local HTML projects. Storage can browse IndexedDB records read-only.

### Changed

- Split tabs share a sidebar row. The command palette opens inside the
  browser window. Window controls are on the right.
- F12 opens Bitter DevTools. Use Debug → Sources for the current tab.
  Profiling aggregates JavaScript samples in batches with no fixed stop time.

### Limitations

- This experimental release uses WebKitGTK's local inspector frontend
  interface. The isolated project launcher additionally needs Python 3,
  iproute2, util-linux and permission to create network and user namespaces.
- Flatpak remains a test channel. See the support contract and sandbox
  report for the configurations checked.

## [0.9.2] - 2026-12-17

### Security

- **HTTPS-only mode stops downgrades before they leave.** When a secure
  page redirected to `http:`, the browser asked for the HTTPS version only
  after the plain request had already been sent, so the address and any
  cookies not marked secure crossed the network in the clear. The redirect
  is now replaced before the plain request is sent.
- **HTTPS-only mode upgrades every page before the first request.** An
  `http:` address you typed or chose, a link, a script, a form, a bookmark,
  Back and Forward, a restored tab and an address from another application
  first went out over plain HTTP, and the browser asked for the HTTPS
  version only after that; a script on a page that had been upgraded could
  even load the plain page. The engine now asks for the HTTPS version
  instead, before any request is sent, and a form keeps what it sends.

### Added

- **Rules** edits colors with red, green, blue and alpha sliders and
  samples a pixel from the visible page, keeping alpha and `!important`.
  Nothing changes on the page until you apply.

- **Rules** shows specificity and parent values. Disable a declaration
  in a writable rule and enable it again with its original priority.

- **Elements → DOM** adds children, edits leaf text, reorders siblings,
  removes elements and undoes the last 25 DOM edits.

- **Elements** can keep a layout overlay on the page while you scroll or
  resize, with numbered grid lines, named areas and Flexbox direction arrows.

- **Elements → Layout** maps Grid and Flexbox children in document order.
  Hover over an item for its measured dimensions and position.

- [Developer tools](docs/developer-tools.md) walks through all five panels
  with screenshots, including how to edit the CSS box model, follow a
  request and interpret the performance timeline.

- **A command and a key for each panel of Bitter DevTools.** **Show
  Console** (Ctrl+Shift+J), **Show Network** (Ctrl+Shift+E) and **Show
  Storage** (Shift+F9) open the tab's dock on that panel, or switch to it,
  and move the keyboard into it. They are in the command palette and in
  **Keyboard Shortcuts**, where you can change the keys. **Open Bitter
  DevTools** stays in the palette and opens the panel shown last; it gave
  Ctrl+Shift+J to **Show Console** and has no key of its own now.

### Changed

- **Tabs on local files are restored.** A tab that shows a file from
  your computer (a `file:` address) now comes back after a restart, as in
  Firefox, instead of as a New Tab. The session keeps the file's path and
  title in the encrypted profile. Private tabs are still never saved, and
  history and quick access still leave local files out. A file that is
  gone, or that the Flatpak cannot read, shows the usual "Could not load
  this page".
- **Bitter DevTools opens in the tab's dock.** The panels no longer open
  in a window of their own. They take the dock where the Web Inspector
  docks, on its side and at its size, with tabs for Console, Network,
  Storage, Elements and Performance. The dock remembers the last panel and
  its size for each profile, and the **Web Inspector** button opens the
  inspector in the same place. Empty lists, a filter that hides every
  row, storage that cannot be read and pages of the browser itself each
  say so.
- **The Network panel lists requests in a table.** Each request has its
  address, method, status, type, initiator, size, time and a waterfall
  bar, in a list that draws only the rows on screen. Errors and 4xx answers are marked with an icon and color, failed
  requests say *Failed*, and requests the browser blocked after a
  redirect say *Blocked*. Filter by type (document, script, style, image,
  font, fetch and XHR, media, other), by status or by text. A line at the
  bottom counts the requests, the bytes transferred and decoded, and the
  load time, with "3 of 12 requests" when a filter is on.
- **The Network panel shows the details of a request.** Select a request
  and turn on **Details**: *Headers* lists the address, status, redirects,
  type, size and time and both sets of headers; *Payload* the query
  string and the form fields or body the page sent; *Response* the body,
  with colors for JSON, HTML, CSS and JavaScript (JSON is formatted), a
  picture for an image, and a message for a binary body or one over
  2 MiB; *Timing* the phases the page measured. The menu of a row (right
  click, or the menu key) copies the request as a `curl` command, without
  cookies or authorization unless you choose the item that includes them,
  copies its address, and blocks or unblocks its address. **Export** saves
  or copies the requests as HAR, with the bodies the page sent and secret
  headers masked. **Offline** and a throttling profile (Fast 4G, Slow 4G,
  3G, Slow 3G) slow the window's tabs down, as `bitter-cli agent offline`
  and `agent throttle` do, and the panel shows limits a program set.
- **The Storage panel shows every cookie of the site and clears site
  data.** Bitter DevTools' **Storage** panel now lists the site's cookies
  from the browser's cookie store, so cookies hidden from scripts
  (`HttpOnly`) show too, with their domain, path, expiry and the
  `HttpOnly`, `Secure` and `SameSite` flags. Choose a row to change its
  value or expiry, delete it, or clear all of them. Local and session
  storage are a list too, with the same editing, and the panel reads them
  again after the page reloads. **Clear Site Data…** asks first, then
  removes the site's cookies, storage and databases, as **Clear Browsing
  Data** does for cookies and site data, and leaves other sites alone.
- **The Console is a list.** Each message is a row with an icon and a
  color for its level, its source, the time and how many times it
  repeated; a long message shows its first line, and all of it on Enter or
  a double click. Messages can be filtered by level as well as by text.
  **Copy Message** (Ctrl+C or the row's menu), **Copy All** and **Save as
  Text** take the messages the filter shows. When a page logs more than
  the panel keeps, the list says how many older messages were dropped.
  **Clear**, a navigation without **Preserve log** and the JavaScript line
  change only the panel: a program that drives the tab through automation
  still reads every message the page logged, and none of the panel's own.
- **The Console's input line takes several lines and shows objects as a
  tree.** Enter runs the JavaScript in the page, Shift+Enter starts a new
  line, and Up and Down go through earlier commands. An object, an array
  or an element opens to show its properties, which the page reads when
  you open it, and `await` works in an expression. An error a command
  throws shows its stack.
- **Errors show their stack.** An error no script caught and a rejected
  promise with no handler carry the stack of where they were made, in the
  Console and in what automation reads; the Console shows it when you
  open the row. A click on a message's source opens the Web Inspector,
  which cannot be sent to the line itself, as the source's tooltip says.
- **A refused certificate says why.** The "Secure connection failed" page
  now names the problem: an expired certificate, one not valid yet, one
  issued for another site, or one from an authority the system does not
  trust. It still has no way past it.

### Fixed

- **Keys keep working after a window closes with the command palette
  open.** The palette stayed behind, unseen, and took the keys of the
  browser's other windows. It now closes with its window.
- **Clear Browsing Data empties Bitter DevTools.** The Console and
  Network panels of open tabs kept showing the messages, addresses and
  bodies they had recorded after you cleared your browsing data. They are
  now emptied with it.
- **Throttling reaches private tabs and outlasts a change of settings.**
  The throttling of `bitter-cli agent throttle` slowed only the window's
  ordinary tabs, and a change of the network preferences turned it off.
  It now covers the private session too and stays until it is ended.
- **The body of a redirected `fetch` can be read.** The page's copy of a
  response that followed a redirect was dropped, so `bitter-cli agent
  body` and the Network panel often had no body for it.
- **Clear in the Network panel no longer empties what a program reads.**
  It hid the requests from an automation client that watched the same
  tab. It now hides them in the panel only, and so does a navigation
  while **Preserve log** is off.
- **Closing Bitter DevTools stops the page's reports.** The page on
  screen kept copying each `fetch` response and console message to the
  browser, which dropped them, until the tab navigated. It now stops when
  the panels close and starts again when they open.
- **A request without an announced length no longer reports an enormous
  size.** The automation tools reported 18,446,744,073,709,551,615 bytes
  for media requests whose server announced no length; they now report 0.
- **A removed profile's cache stays removed.** The engine keeps the
  session of a profile you switched away from for a while, and it wrote
  that profile's web cache to disk again a few seconds after the profile
  was removed. It then also called into a watch of that cache, which
  would crash the engine's network process, and the pages of the profile
  you have open with it, if the old session had ended by then. The
  cache of a removed profile is now moved aside and emptied at once, and
  what is left is removed at the next start.
- **Secondary text is easier to read.** Addresses under suggestions,
  shortcuts in the command palette, tab counts of folders, download
  statuses, the number of matches in the find bar and the messages of
  empty lists were dimmed to about 3:1 against their background in the
  light style, and on selected rows in the dark style too. They now reach
  at least 5:1 in both styles, on normal, hovered and selected rows.
- **"Allow ads on this site" stays on its own site.** The browser chose a
  page's content-blocking filters from the address the engine reported
  when the load started, and for a link or a script that leaves one site
  for another the engine still reports the page being left at that moment.
  A site where blocking was turned off could pass that exception to the
  next site, and a site's own exception could be missed. The filters are
  now chosen when the page's document arrives, from its own address, so
  what the page loads is blocked or allowed for the right site.
- **Element hiding follows the site a link or a script leads to.** The
  engine chooses which elements a page hides when it asks for the page,
  with the filters of the page that starts the navigation: a site where
  blocking was turned off passed that to the next site, and the next site
  could keep ads its own rules hide. Hiding is now a filter of its own in
  every page, with the sites where blocking is off written into it, so the
  engine applies each site's own hiding. Turning blocking off or on for a
  site takes a moment longer, while the hiding filter is prepared again
  (about 2 seconds with EasyList); the page reloads after that.
- **A restored tab opens at its site's zoom.** A tab restored after a
  restart, reopened, opened as a new tab or loaded again after being
  unloaded took its site's saved zoom only once the page had started to
  arrive. On a busy computer the page first showed at the default zoom,
  its scripts saw that width, and then it jumped. The zoom is now set
  before the page loads.
- **A made-up answer of the automation tools no longer reloads the page
  before it.** The browser served a mocked document from an address with a
  fixed host, which the engine does not let a page's process use; the
  engine then ended that process and, at times, loaded the previous page
  again in a new one. Mocked documents now carry the host of the address
  they stand for.
- **Clearing browsing data now notes in the log when it is done.** Site
  data is removed after the history, in the engine's network process; the
  log line says when all of it is gone.
- **A program's wait for an idle network no longer hangs after a page
  change on a busy computer.** WebKitGTK forgets the requests under way
  when a new page starts loading, so it never reports the end of a
  request the old page cancelled if that news comes after the start of
  the new load. The browser counted such a request as under way for
  good, and `page.wait` with `network_idle` ran out after 30 seconds.
  Those requests now end when the new load starts, and the network log
  says why.
- **A click by a program keeps what only a person's gesture allows.**
  After a real click the browser asked the page every few milliseconds
  whether it had handled the click. When the click took longer than a
  moment to arrive, as on a busy computer, a question came between the
  press and the click, took the click's user activation away, and the
  engine refused what the page asked for, such as a notification
  permission. The page now reports the input it handled, and the browser
  asks it nothing until then.
- **Headless mode no longer takes over a desktop's display.** The
  browser started its private Xvfb with `-displayfd`, which turns the X
  lock file off and takes the first display number without an abstract
  socket. On Hyprland that is `:0`: the private server replaced the
  desktop's Xwayland socket and deleted it when the browser ended, so new
  X11 programs could not open the desktop's display. Headless mode now
  starts at `:99`, skips any number with a lock file or a listening
  socket, lets the server's own lock file decide between browsers that
  start at the same moment, and gives the server a new cookie of its own,
  so only the browser can connect to it.
- Test sessions started at the same moment no longer share a display.
  `scripts/headless-session.sh` starts an Xvfb of its own on a free display
  number, with a cookie of its own, instead of `xvfb-run -a`, which on Arch
  Linux put such sessions on one display and lost or doubled their clicks.
  `scripts/headless-session-check.py` checks it in CI.
- **A temporary profile of automation (`--temporary`) no longer stays on
  disk after its browser ends.** The engine's network process wrote the
  sites' data (cookies, storage, the cache, tracking prevention) on its
  own schedule, also after the browser had removed the profile, and made
  some of its directories again. The engine now keeps the sites' data of
  a temporary profile in memory and writes none of it to disk.

## [0.9.1] - 2026-12-16

### Security

- **The page sandbox can no longer be turned off from the environment.**
  WebKitGTK reads two variables that turn its sandbox off or loosen it.
  The browser now removes them at start and notes it in its log; before,
  a browser started with one of them set ran pages unconfined and said
  nothing.
- **Pages no longer get the whole cache directory.** The engine let the
  processes that run pages write to all of `~/.cache`, because of where
  the media library keeps its list of plug-ins. The browser now keeps that
  list in a directory of its own, and that is all those processes get of
  the cache.

### Added

- **Bitter DevTools, a first set of panels.** With developer tools
  turned on, **Ctrl+Shift+J** or **Open Bitter DevTools** in the command
  palette opens a window for the tab with five panels. **Console** groups
  repeated messages, filters by text, source or level, and runs
  JavaScript you type, with Up and Down for earlier commands.
  **Network** shows timing bars, status, method, type and address, with
  headers and a preview of text responses under **Details**, and copies
  the whole log as HAR. **Elements** shows the first match of a selector
  with its box, children and computed styles and edits inline styles;
  **Storage** reads and writes local storage, session storage and the
  cookies a page's scripts can see; **Performance** takes a snapshot of
  navigation timing and recent entries. Recording stops when the window
  closes, and the log keeps the last 500 messages and 500 requests. The
  Web Inspector stays the place for breakpoints, the full tree and
  timelines. See [Bitter DevTools](docs/daily-browsing.md#bitter-devtools).
- **A JavaScript debugger for AI agents, for developers of web
  applications.** `scripts/mcp-js-debug.sh` in the source tree is an MCP
  server that debugs a local build in disposable tabs of an isolated
  browser: breakpoints, stepping and frames on the TypeScript lines
  through source maps, also after a rebuild or a Vite hot update without
  reloading the page. With `--attached` it reads the scripts, console and
  network of your own tabs after you allow it in the window, never
  private tabs and without pausing them. See
  [docs/agents.md](docs/agents.md#your-own-tabs).

### Changed

- **A system that cannot confine pages is explained.** Where bubblewrap
  cannot make a sandbox (unprivileged user namespaces turned off, or a
  container that forbids them), the browser ended at its first page with
  no window and no message. It now says "Web pages cannot be confined on
  this system" with bubblewrap's own reason, and ends with status 1 under
  automation. It still loads no page without the sandbox.
- **The portable archive's installer checks for a font.** On a system
  with no font at all the browser could not start; `install.sh` now says
  so and names a package to install.

### Fixed

- **The MCP server works in Codex.** Codex ended the connection during
  discovery because the server left out cache hints its client requires;
  they are now sent.
- **Response bodies of fetch and XHR requests are kept.** WebKit drops
  some of them before an automation client asks; the browser now keeps a
  bounded copy, so `browser_body` no longer answers with an empty or
  broken body.
- **A navigation result names its fields.** `browser_goto` answered with
  the tab, title and address on bare lines, and an agent took a page title
  that looked like an ID for the tab; the result now names each field.
- **A hidden toolbar no longer slides away while you type an address.**
  With the toolbar set to hide, it left as soon as the pointer crossed it
  and moved on, although the address bar had the focus. It now stays
  until the focus leaves the address bar.

## [0.9.0] - 2026-12-11

### Added

- **The Web Inspector docks in the browser.** It opens in the tab, under
  the page or beside it, with a handle to resize it; the side and the
  size are kept in the profile and come back after closing it or
  restarting. **Move Inspector to the Other Side** in the command palette
  switches sides. Its own window is the browser's: a header bar with the
  site and buttons to dock it again, a remembered size, and the app's
  name and icon. A tab with its inspector open is not unloaded, and a
  page in full screen hides the docked inspector.
- **Ctrl+Shift+C picks an element to inspect**, as in other browsers:
  pressed on a page, it starts the Web Inspector's element picker (with
  the inspector closed, the first press opens it). **Inspect Element** is
  also in the command palette, and its shortcut can be changed.
- **Updates through the package manager on Debian, Ubuntu and Fedora.**
  Signed APT and RPM repositories at
  `https://browser.bebitterbebetter.com.br/packages/` carry every release.
  The `.deb` and the `.rpm` add them when they are installed, so
  `apt upgrade` and `dnf upgrade` update the browser, and remove them with
  the package. The one-line installer also adds the signed pacman
  repository on Arch Linux and trusts its key, so no step is left by hand.
- **Your own keyboard shortcuts.** **Preferences › General › Customize
  Keyboard Shortcuts** (also Ctrl+? and the command palette) lists every
  command with its keys. Click one and press new keys, or Backspace to
  remove them. A shortcut another command uses is marked, and taking it
  moves it from that command. Each change can be undone on its own, or all
  at once with **Restore All**. The shortcuts belong to the profile, and
  tooltips, the New Tab hints and the main menu show the ones in use.
- **A New Tab page of your own.** Its sites show their icons. Hover a tile
  to move, edit or remove it, drag it to another place, or add a site;
  after the first change the grid is your own list, and **Use frequently
  visited** goes back. **Preferences › General › New tabs open** can open
  a web address of your choice (a search engine, GitHub, any page)
  instead. History and Bookmarks show site icons too.
- **`bitter-ui --debug-info`.** Prints the versions of the browser,
  WebKitGTK, GTK and libadwaita, as in the About dialog. The smoke
  test records them with each run and in the CI job summary.
- **A soak test.** `scripts/soak.py` drives a headless browser through
  cycles of opening, navigating and closing tabs on loopback pages for a
  set time, and fails when memory or processes keep growing. The method
  and results are in the new guide [Performance and soak](docs/performance.md).
- **Answer dialogs and permission requests one by one.** With
  `dialogs --hold on` and `permissions --hold on`, the next ones wait
  for `--answer`, so a client can read a prompt's question before it
  replies; the rule answers after 60 seconds.
- **Uploads of any size.** `upload` clicks the file field and answers
  the file chooser the engine opens with the files, so the engine reads
  them from the disk and the page gets a person's events; the 16 MiB
  limit holds only for a field that opens no chooser.
- **A real device pixel ratio in headless mode.** `start --headless
  --scale 2` (or 3) draws pages at that many device pixels for each CSS
  pixel: `devicePixelRatio`, screenshots and real input follow.
- **Any character as a real key.** In headless mode, `type` gives a
  character the US keyboard has no key for (`ç`, `ã`, `€`) a free key
  code for its press, so pages get a person's key event for it.
- **The engine's own console messages.** In a browser started for
  automation, `console` also lists what the engine writes to a page's
  console (failed loads, security and content policy messages), which
  no script in the page sees.
- **The pointer in videos.** A video draws the pointer where the last
  click, hover or drag of its tab put it.
- **Response bodies after the page is gone.** `body` reads a response of
  up to 2 MiB also after its page was left: the browser keeps small
  bodies when they arrive.
- **Script input in your window behaves more like a person's.** A click
  made by script still counts as a gesture (pop-ups, full screen,
  sound), CSS `:hover` now follows `hover` and `click`, and with touch
  emulation a click is a tap with touch events, while `pointer: coarse`,
  `hover: none` and the emulated resolution apply to style sheets and
  `matchMedia`.
- **More of a site in the storage state.** `state save` also keeps the
  storage of frames of other sites (for the site they are in), Cache
  Storage and service workers, and `state load` gives them back.
- **Frames in `read --format html`.** Each `<iframe>` of the HTML carries
  its document as `srcdoc`, also for frames of other sites.
- **Resource subscriptions over HTTP.** `bitter-cli agent mcp --http`
  serves the event stream a client opens with `GET /mcp`, and tells it
  there when a resource it subscribed to changes.
- **Phone sizes in `emulate`.** A page area narrower or lower than the
  window can be, such as 390 by 700 pixels, is given to the pages
  themselves, in the middle of the area, so pages, media queries and
  screenshots see a phone's width.
- **Videos of automated tabs.** `bitter-cli agent video start` and
  `video stop -o FILE` (MCP `browser_video`) record what a tab shows as a
  WebM file with VP8 video, 1 to 30 pictures a second. The engine records
  no video: the browser draws the page as screenshots do and GStreamer,
  which WebKitGTK already uses, encodes the pictures. Building the browser
  now needs the GStreamer development files.
- **`text=NAME` in frames of other sites.** A name that no element of
  the page has is looked for in its frames of other sites, such as an
  embedded payment or sign-up form, and the frame that has it does the
  click, the fill or the key press.
- **IndexedDB in the storage state.** `state save` keeps the IndexedDB
  databases of the sites, with their stores, indexes and records (dates,
  binary data, blobs, maps and sets included), and `state load` writes
  them before the page's own scripts open them. Sites that are not open
  in a tab are saved too: the browser reads their storage in an empty
  document of the site, loaded from no server.
- **`rewrite`: another method or body for a request.** The page's own
  fetch, XMLHttpRequest, beacon and form submission requests to the
  addresses that match a pattern are sent with another method, another
  body, or fields set or removed in their JSON, URL-encoded or form body
  (`rewrite '*/api/order' qty=3 note=null --method PUT`), and
  `network --bodies` shows what was really sent. The engine has no way
  to change a request's method or body; the browser does it in the page.
- **Layout shift, long tasks and interaction to next paint in `perf`.**
  WebKitGTK reports neither layout shifts nor long tasks, so the browser
  measures them itself from the start of every load, the way Chrome
  scores them, and names the elements each large shift moved.
  Interaction to next paint comes from the engine's event timing, in
  `perf` and in `perf --record`.
- **Your sign-ins for the agent.** `bitter-cli agent sign-ins HOSTS` asks
  in your open window and, when you allow it, copies the cookies of those
  sites into the `Agent` profile, so agents can work where you are signed
  in without driving your own browser (AGT-19).
- **`mcp --prewarm`.** The MCP server starts the browser with itself, in
  the background, so the first tool call does not wait for it (0.3 s
  instead of 1.8 s on the owner's machine) (AGT-17).
- **Set up for AI agents.** A guide that installs the browser and connects
  it to Claude Code, Codex, Gemini CLI, Qwen Code, Cursor, Windsurf, Cline,
  Kilo Code, Copilot CLI, VS Code, Zed, OpenCode, Goose, Continue and
  clients that take an address, with any model provider
  ([docs/agent-setup.md](docs/agent-setup.md)).

### Changed

- **Faster clicks, keys and fills in automation.** A click, a key or a
  typed text waits until the page has handled the input, and the page
  says whether its listeners started a navigation, instead of fixed
  pauses: a click takes about 125 ms instead of 400 ms, a fill about
  30 ms instead of 200 ms. A navigation that a page starts by a timer
  later than 25 ms after the input is no longer waited for. A click at
  the place of the click before it waits out the double-click time, so
  two clicks never become a double click.
- **Shorter snapshots.** A link to the page's own site shows its path
  (`[href=/about]`), a table cell that holds one element is that element,
  and the text of a label that only repeats its field's name is left
  out. A table of 1500 rows takes 30% fewer characters.
- **One filter store for every profile.** The filter lists and the
  engine's compiled form of them are shared by all profiles, also those
  of automation, so a new or temporary profile no longer downloads and
  compiles them again: that took more than 10 seconds of processor time
  and 200 MB at every start of `--temporary`.
- **The start tab of an automation profile is replaced.** When the first
  tab a program opens in a profile of automation has loaded, the unused
  new tab page closes: one tab, one web process and five sandbox
  processes fewer.
- **A real benchmark.** `scripts/agent-benchmark.py` measures Bitter
  Browser, Playwright MCP, Chrome DevTools MCP and Lightpanda on the same
  pages, over several starts, with whole tasks, processor time, peak
  memory, screenshot fidelity and features; `scripts/benchmark-report.py`
  makes the tables and charts of [the benchmark](docs/agent-benchmark.md).
- **The soak test covers the page tools and several sites.** Each cycle
  spreads its tabs over four loopback sites and uses snapshot, read,
  script, screenshot, PDF, fill, click, console and network.
- **Filter list updates are tested end to end.** A test serves EasyList
  and EasyPrivacy from a loopback server and checks download, blocking,
  failed updates that keep the saved lists, and the refresh of old lists.
- **A full disk is reported for the session too.** When the session
  cannot be saved, the notice now says to check disk space and profile
  permissions, like the history and bookmark notices. A browser test
  fills the profile's databases and checks every notice, that the data
  saved before is intact and that saving works again with space.
- **Mocked answers keep their address.** Pages read the address a
  mocked answer stands for in `response.url` and `responseURL`, a mocked
  HTML document gets a `<base>` of it, and clients see it in place of
  `bitter-mock:`.
- **Agent tool inputs.** `browser_fill_form` also takes its fields as
  objects, `[{"target": "#name", "value": "Ada"}]`, the shape other MCP
  servers use, and every `bitter-cli agent` command prints its usage with
  `--help` (AGT-18).
- **One context per MCP server.** Each `bitter-cli agent mcp` sees and
  uses only the tabs it opens, so two agents on one browser no longer
  navigate each other's pages, and its tabs close when it ends.
  `mcp --shared` uses every tab, as before. Protocol clients get the same
  with `"context"` in `session.hello` (AGT-16).
- **Faster automated starts.** A browser with automation on no longer
  reopens the tabs of its last run, and a browser whose owner ended stays
  while other clients are connected, so an MCP server restarted at once
  does not lose it in the middle of a call (AGT-17).

### Fixed

- **Windows carried the program name instead of the application ID.**
  Their X11 class was `bitter-ui`, not the
  `br.com.bebitterbebetter.browser.Bitter` the desktop file names, so X11
  desktops could not match the window to its launcher. The Web
  Inspector's own window had no application ID on Wayland and was called
  `bitter-ui` in window lists; it is now "Web Inspector — " and the site.
- **Sites opened by their address (`127.0.0.1`) showed a digit** as their
  New Tab, History and Bookmarks icon. They show the initial of their
  title.
- **The New Tab grid sat to the left** of wide windows. It is centered now.
- **The palette's Reload had no shortcut** in the shortcuts list, which
  showed the one without keys of the two commands with that name.
- **Content blocking said it was ready too soon.** When both lists were
  updated, the status turned to ready as soon as the first one was
  compiled, while the other still blocked with its old rules. It now
  waits for every list.
- **Frames of other sites that answer late.** A frame that missed the
  first greeting while busy is greeted again until it answers, for up to
  three seconds, and the operation it runs has a time of its own; a frame
  that does not answer is reported as such, not as a script error.
- **`navigate` to an address that never starts loading** reported
  success with the address of the page before. It now fails with
  `NavigationFailed`: "The page at … did not start loading."
- **The address bar after a tab stops responding.** When a page's
  process ended, the address bar went blank, or kept showing where the
  page was going, such as a refused redirect target. It now shows the
  tab's address.
- **Redirects away from the web.** A server redirect was checked against
  its own target, so the navigation policy let a site redirect to a
  `bitter:` page (the engine refused it instead), and after a refused
  redirect the tab showed and kept the refused address: trying again or
  restoring the session then opened it as the person's own navigation.
  Redirects now follow `http:` and `https:` only, are checked against the
  page that redirected, and end on "This page was blocked" at that page's
  address.
- **Closed tabs kept their web processes in automation.** The network
  log of a browser started for automation kept every closed page alive,
  with its web process: a soak run reached 441 processes and 17 GiB in
  two minutes. Closed pages are now released.
- **Long control directories.** A control socket path longer than the
  107 bytes of a socket address was refused; the browser and
  `bitter-cli` now reach it through its directory in `/proc/self/fd`.
- **`eval` of a promise that never settles** reported a script error
  when the engine collected the promise before the time was up; it now
  reports a timeout, as it does otherwise.
- **Sign-ins are kept.** Cookies were held in memory only and every
  sign-in ended with the browser: WebKitGTK stores them in a file only when
  it is given one. Each profile now keeps its cookies in
  `cookies.sqlite` in its website data directory.
- **Waiting inside frames.** `wait --selector` and `wait --text`
  (`browser_wait`) look in the frames of the page too, also those of other
  sites such as an embedded form, and the result names the frame that
  matched. Before, they looked at the page alone and ended with `timeout`
  while the text was on screen (AGT-15).

## [0.8.0] - 2026-12-07

### Added

- **Split view.** Two tabs of a workspace side by side, with a divider you
  can drag: Ctrl+Alt+S, or **Open in Split View** in a tab's menu. Ctrl+F6
  moves to the other pane, the pane in use drives the toolbar, and the pair
  is restored with the session.
- **Automation.** Scripts and AI agents drive the browser through
  `bitter-cli agent`, a command line with one command per tool, and through
  an MCP server (`bitter-cli agent mcp`). The browser accepts commands only
  when it was started with `--automation`, and then uses a separate profile
  that is kept apart from yours, so both browsers run at the same time. The
  guide is [docs/agents.md](docs/agents.md); the
  [tool reference](docs/agent-tools.md) lists every tool.
  - Tabs, navigation and waiting; a page as a snapshot with element
    references, as Markdown, text or HTML, in parts, as its main content
    only, or as values in the shape of a JSON schema.
  - Clicks, typing, keys, drags, forms and uploads, as real input in
    headless mode; scripts, the console, the network list with bodies and
    HAR export; blocked, made-up and slowed requests, extra headers and
    cookies.
  - Screenshots in PNG, JPEG and WebP, PDF, session traces, device
    emulation, page performance, memory and an accessibility audit.
  - The MCP server offers tools, resources and prompts, reports progress
    and can be cancelled, over standard input and output or over HTTP on
    loopback with a token.
  - A headless mode on a private display (Xvfb, or GTK's Broadway where
    there is no Xvfb); named sessions that run side by side, temporary
    profiles, a browser that ends with its client, and a storage state
    file for cookies and local storage.
  - `attach` asks you, in your open browser window, whether a program may
    control it; nothing is granted without your answer.
  - Grants the person gives when starting the browser (`--allow`, or
    `--yolo` for all of them); without them a client opens web addresses
    only and sites are refused what they ask permission for.
  - `redirect` sends the requests that match a pattern to another address;
    `network --bodies` shows what a page sent and `--timing` the time of
    each phase.
  - A record of connections and calls in `agent-audit.log`: time, client,
    method and outcome, never parameters or page content.
- **Shell completions and a manual page** for `bitter-cli` (bash, zsh and
  fish), installed by every package.
- **Memory saver.** **Unload Tab** in a tab's menu and **Unload Inactive
  Tabs** in the command palette free a tab's page; Preferences → General →
  Memory unloads tabs that were not used for 15 or 30 minutes or 1, 2 or 4
  hours (off by default). An unloaded tab keeps its row, loads again when
  shown and keeps its Back and Forward history. Pages with text you typed,
  pages that load, play sound or use the camera, microphone or screen, and
  sign-in pop-ups stay loaded.
- **Layout and Zen Mode.** A new **Appearance** page in Preferences with
  three densities (Comfortable, Compact and Ultra Compact), a sidebar and a
  toolbar that hide until the pointer reaches their window edge (F9 shows
  the sidebar), and switches for the Back and Forward, Reload and sidebar
  buttons. Zen Mode (Ctrl+Alt+Z) turns both hiding options on or off.
- **Folders you can customize and pin.** A folder has a name, an emoji and
  one of six colors. **Pin Folder** sorts it first and keeps it and its
  tabs across restarts, also when **Restore previous tabs** is off. **Open
  All Tabs** loads every tab of a folder. A New Folder button sits beside
  **New Tab**.
- **Quick-access pins you can customize.** **Customize Pin…** changes the
  name and sets an emoji; a pin without a site icon shows the first letter
  of the site's name.
- **Packages for 64-bit ARM (aarch64):** `.deb`, `.rpm`, the portable
  archive and the Flatpak bundle, built and installed on ARM runners.
- `install.sh` chooses the package for `x86_64` or `aarch64`, supports
  `zypper`, installs the portable archive to `/usr/local` when run as root
  and checks that the release and its asset exist with `--dry-run`.
- `packaging/linux/build-update-repositories.sh` builds signed APT and RPM
  repositories from the assets of a release
  ([docs/distribution.md](docs/distribution.md#apt-rpm-and-flatpak-repositories)).
  The project does not publish them yet.
- The usage guides are published on the website, under
  `https://browser.bebitterbebetter.com.br/docs/`.

### Changed

- The color scheme and the default zoom moved from the General page of
  Preferences to the new Appearance page.
- Quick-access pins are kept across restarts when **Restore previous tabs**
  is off.

### Fixed

- **Make Default** also updates the desktop's own list
  (`<desktop>-mimeapps.list`), so GNOME no longer keeps another browser as
  the default.
- The menu of a quick-access pin no longer disappears when the pin is
  moved or removed.

### Security

- `serde_json` was updated for the advisory RUSTSEC-2026-0649.

## [0.7.0] - 2026-11-29

### Added

- **Profiles.** Each profile has its own settings, history, bookmarks,
  tabs, folders, pins, permissions, sign-ins and site data. **Profiles** in
  the main menu, the command palette or the button at the foot of the
  sidebar switches, creates, renames and removes them;
  `bitter-ui --profile NAME` starts with one.
- **Encrypted local data.** History, bookmarks, settings, session, zoom
  levels, site permissions and the download list are in SQLCipher databases
  (AES-256) below `~/.config/bitter-browser/profiles/`, one key per profile.
  The key is kept in the system keyring; a profile can be protected by a
  password instead, asked each time it is opened. Without a keyring the
  browser asks for a password, or a key file on request.
- **Sidebar folders** group the tabs of a workspace, can be closed, renamed
  and deleted, and come back after a restart, also when empty.
- **Quick-access pins**: a grid of site icons at the top of the sidebar
  (Ctrl+Shift+B). A click goes to the site's open tab or opens it.
- `bitter-ui --inspect-profile WHAT` prints part of a profile as JSON, for
  diagnostics and test harnesses.
- A main menu at the end of the toolbar (F10) with the browser's actions,
  their shortcuts, zoom buttons, **Keyboard Shortcuts** (Ctrl+?) and
  **About Bitter Browser**.
- A bookmark star in the address bar of web pages: hollow when the page is
  not saved, filled when it is. Pressing it saves or removes the bookmark.
- Bookmarks can be removed from the Bookmarks page with × on each row.
- A menu on each sidebar tab (secondary button, Menu key or Shift+F10):
  reload, duplicate, mute, copy address, move to the other workspace, close
  and close other tabs. Middle-click closes a tab.
- A speaker button on tabs that play sound, and Ctrl+M, mute a tab.
- New shortcuts: Ctrl+1 to Ctrl+9 select a tab, Alt+1 and Alt+2 show a
  workspace, Ctrl+Shift+R reloads without the cache, Alt+Home opens the New
  Tab page, Alt+D and F6 focus the address bar, Ctrl+Shift+O opens
  bookmarks.
- New commands in the palette: duplicate tab, close other tabs, move tab to
  the other workspace, show a workspace, mute tab, reload without cache,
  keyboard shortcuts and about.
- **Private tabs** (Ctrl+Shift+N). They load in a separate engine session
  that is discarded with the last private tab, and keep no history, session
  entry, zoom level, permission answer or saved download record. Links,
  copies and windows opened from a private tab are private too.
- **Backup, export and import** in Preferences → Advanced: bookmarks as an
  HTML file other browsers read, and a JSON backup of bookmarks and
  history. Imports are validated, ask first, keep existing bookmarks and
  merge history. See `docs/backup.md`.
- **Edit Bookmark** changes the address as well as the title, from the page
  or with ✎ on the Bookmarks page.
- **Proxy** settings in Preferences → Advanced: system settings, no proxy,
  or a manual `http`, `https` or `socks` proxy with exceptions.
- **Permission expiry**: an unused "Allow" for location, camera, microphone
  or the clipboard is forgotten after 90 days. Preferences shows the days
  left.
- **Offline recovery**: a page that fails while the computer is offline
  says so and reloads when the connection returns.
- A written **navigation policy** (`docs/navigation-policy.md`). A web page
  can no longer navigate to `file:` or `bitter:` addresses, and a link for
  another application (`mailto:`, `tel:`) asks before it is opened.
- A **coverage ratchet**: `scripts/check-coverage.py` fails CI when a
  crate's line coverage falls below its floor in
  `scripts/coverage-floors.json`.

### Changed

- **Data from earlier versions moves into the Default profile on the first
  start**: each plain file is copied into the encrypted databases, checked,
  and then deleted. Website data stays where it was. See
  `docs/profile.md#moving-from-an-earlier-version`.
- Website data kept by the engine (cookies, site storage, cache) is separate
  for each profile, and is still not encrypted.
- SQLite is now SQLCipher, built with its own static OpenSSL: building needs
  `perl` and `make`, and no new library at run time.
- The Flatpak may talk to `org.freedesktop.secrets`, to keep profile keys in
  the keyring.
- A keyring key belongs to one configuration directory: its item carries a
  `store` attribute, read from `keyring-id` next to the list of profiles.
  The Flatpak and a system package on the same account each keep the key
  of their own Default profile.
- A wrong password no longer makes SQLCipher print errors on the terminal.
- `scripts/headless-session.sh` sets `BITTER_BROWSER_KEY_STORAGE=file`, so
  test sessions never start or use a keyring.
- The command palette, the window actions, the accelerators and the
  keyboard shortcuts dialog read one command table, so they cannot disagree.
- The command palette shows "No commands match" for a search without
  results, and its list ends at its last row.
- Copying the page address confirms with a toast.
- Keyboard focus is visible on sidebar tabs, including the selected one.
- The toolbar's Preferences button moved into the main menu.
- Internal pages forbid `<base>` and form targets in their Content Security
  Policy, in addition to network access.
- Remembered permission answers record when they were given. Answers from
  earlier versions count from the first start of this version.
- The product scope now includes private tabs (`docs/support.md`).

### Fixed

- A restored or reopened History or Bookmarks tab showed its address as the
  tab title until the page was opened again.

### Tests

- Browser tests drive the real window on a temporary profile: tabs,
  workspaces, session restore, bookmarks, zoom, full screen, find in page,
  address suggestions, permission questions, downloads from a loopback
  server and clearing data. The preferences test is no longer ignored.
- New browser tests: private tab isolation, a hostile page against the
  navigation policy, hostile stored titles, the third-party cookie policy
  with two loopback sites, a loopback proxy, a crashed page, offline retry,
  a profile that cannot be written, and the export and import round trip.
- Profile tests: encrypted databases that hold no readable address and
  reject other keys, the move from earlier versions (also interrupted or
  with damaged files), the keyring client against a fake Secret Service,
  the first start, switching, passwords, removal and starts without a
  keyring, and folders and pins that survive reopening the window.
- The smoke test reads the encrypted profile through `--inspect-profile`,
  checks that nothing readable is left on disk, and makes a pin and a
  folder in the real browser and finds them after a restart.
- The smoke test opens a private tab in the real browser and checks that it
  leaves no history or session entry and is not restored.

## [0.6.2] - 2026-11-25

This release contains the changes listed under 0.6.1. The 0.6.1 tag exists,
but its release workflow could not start, so 0.6.1 was never published.

### Fixed

- The release workflow granted the package build fewer permissions than its
  new changes job requests, so GitHub refused to start the 0.6.1 release.

## [0.6.1] - 2026-11-25 (not published)

### Changed

- New product screenshots captured from the real browser at 2× scale with
  demo sites, framed for the website and README, and six screenshots in the
  AppStream metainfo.
- The website was rebuilt mobile first: no horizontal scrolling from 360 px
  up, a feature tour with the new screenshots, and install cards per
  distribution.
- AUR publication is its own workflow (`aur.yml`), called by the release and
  runnable by hand for a published release.
- The *Packages* workflow runs on every pull request that changes more than
  documentation, the website or the brand book, and its *Packages result*
  job is a required check, so packaging changes cannot merge before every
  package is built and installed.
- Auto-merge is enabled only for pull requests into `main`; stacked pull
  requests no longer merge into their base branch at once.

### Fixed

- In the Flatpak, Preferences > General > Default browser claimed that Bitter
  Browser opens web links, because the sandbox only sees the application's
  own desktop file. It now points to the system settings, as intended.
- The release check of the portable archive looked for the installed browser
  in `~/.local` when the installer runs as root, where it installs into
  `/usr/local`. The failed check skipped the AUR publication of 0.6.0.


## [0.6.0] - 2026-11-24

### Added

- Native packages for every release: `.deb` for Debian 13, Ubuntu 25.10+ and
  Linux Mint 23; `.rpm` for Fedora 43+; a portable `.tar.xz` with its own
  `install.sh`; and the Arch packages `bitter-browser`, `bitter-browser-bin`
  and `bitter-browser-git` on the AUR.
- A signed pacman repository served from the latest GitHub release.
- A one-line installer (`curl -fsSL https://browser.bebitterbebetter.com.br/install.sh | sh`)
  that picks the native package and checks its SHA-256 checksum before
  installing.
- Preferences > General > Default browser makes Bitter Browser the default
  browser for web links and HTML files.
- A visual identity: the drop-of-bitters mark, the Fraunces wordmark, a
  new application icon and symbolic icon, the espresso and bitter-orange
  palette, and the slogan "The web, unsweetened." `branding/build.py`
  generates every asset; `branding/README.md` is the brand book.
- The website https://browser.bebitterbebetter.com.br/ with install
  commands and the media kit, published by the *Website* workflow. It loads
  nothing from third parties.
- Better desktop integration: PNG icons in every common size, an Xfce
  preferred-applications helper, the Debian `x-www-browser` alternative,
  `StartupWMClass`, keywords and software-center metadata.

### Changed

- The application ID is now `br.com.bebitterbebetter.browser.Bitter`
  (was `com.bitterbrowser.Browser`, whose domain belongs to another product).
  Native profiles are unchanged; Flatpak users copy their data once, as
  described in `docs/distribution.md`.
- The release workflow builds every package from the source archive, installs
  each one on Debian, Ubuntu, Linux Mint, Fedora, Arch and openSUSE, publishes
  the release, installs the published release again, and only then updates
  the AUR.
- The Arch recipes' `check()` runs the tests that need no display, so they
  build in clean chroots.

## [0.5.0] - 2026-11-23

### Added

- Edit a saved bookmark title with Ctrl+Shift+D or the command palette.
- Sidebar tabs and close buttons expose accessible names. Tab rows report
  their loading state.
- Published the support contract, threat model, release gates, and web
  compatibility matrix.

### Fixed

- Escape restores the active tab's address when cancelling an address draft.
- Download and external-address diagnostics omit filenames, destination paths,
  and raw addresses from the affected log events.

### Changed

- Display tests, the ignored preferences test and the smoke test run through
  `scripts/headless-session.sh`, in CI and locally. It wraps
  `xvfb-run -a dbus-run-session` with a private `XDG_RUNTIME_DIR` and
  without the desktop session variables. A bare `dbus-run-session` on a
  desktop let the test bus take over `/run/user/<uid>/doc`, which left the
  desktop's `xdg-document-portal` failed (Flatpak apps lost file access),
  and crashed `xdg-desktop-portal-hyprland` on every run.

- WebKitGTK owns networking and Web Inspector. The two unused workspace
  scaffolds were removed.
- Expanded regression tests for session and download recovery, launcher
  handoff, last-tab behavior, form submission, TLS rejection, notifications,
  and site-specific content blocking.

## [0.4.0] - 2026-11-22

### Added

- Remove a single page from history with the × button on its row of the
  History page (`bitter://history`). Only the History page itself can
  trigger the removal; links on web pages cannot.
- `bitter-cli`, a launcher installed next to `bitter-ui` by Meson, the
  Flatpak and the Arch packages. It accepts `-h`/`--help` and
  `-v`/`--version`, rejects unknown options with exit code 2 and passes
  addresses (and everything after `--`) to `bitter-ui`, returning its exit
  code. `BITTER_BROWSER_BIN` overrides the browser it runs.
- `AGENTS.md` and `CLAUDE.md` with the checks to run before pushing and the
  rule that merged branches are deleted on GitHub and locally.

### Security

- Updated `url` to 2.5.9 for RUSTSEC-2026-0592 (stack overflow in
  `Url::origin()` on nested `blob:` URLs). Bitter only calls `origin()` on
  `http` and `https` addresses, so the advisory was not reachable.
- Downloaded filter lists larger than 8 MiB are rejected before they are
  read into memory.

### Fixed

- Addresses with embedded credentials (`user:pass@`) are no longer recorded in
  history.
- Cycling tabs and reordering tabs no longer panic when a workspace has no
  tabs.

### Changed

- An hourly maintenance workflow deletes the branches of merged pull
  requests and starts CI and CodeQL on `main` after automatic merges, which
  start no workflows by themselves.
- Fixed intermittent CI failures: WebKit unit tests no longer share the GLib
  main context across test threads, and the smoke test waits for history
  writes and retries window focus.
- Expanded the test suite from 58 to 158 tests; line coverage is 46.77%
  (`cargo llvm-cov`), up from 32.7% in 0.3.0.

## [0.3.0] - 2026-11-19

### Added

- Pages opened with `window.open` become the next tab and keep
  `window.opener` and `postMessage`, so sign-in and payment pop-ups work;
  `window.close()` returns to the page that opened them.
- Site permissions: notifications, location, camera, microphone and
  clipboard are asked in a bar above the page and remembered per site;
  screen sharing is asked every time. Remembered answers are reported
  through `navigator.permissions` and managed from the address bar and
  Preferences.
- Ad and tracker blocking with a built-in list, EasyList and EasyPrivacy,
  converted to WebKit content blockers, refreshed every four days, with a
  per-site switch.
- HTTPS-only mode, with a warning page for sites that have no secure version.
- Cross-site tracking prevention and third-party cookie settings, and
  clearing history, cookies and site data, cache and the download list by
  time range (Ctrl+Shift+Delete).
- Context menu items that open links, images and media in a new or
  background tab, and search for the selected text. Hovered links show
  their address.
- Web Inspector (F12, Ctrl+Shift+I), printing (Ctrl+P) and spell checking in
  the system languages.
- A site panel behind the address bar's connection icon.
- Choosing where each download is saved; the download list and per-site
  zoom are kept between launches, with a default zoom setting.
- Redesigned New Tab, History and Bookmarks pages with frequent sites and
  filters, a security indicator, loading progress and a collapsible sidebar
  (F9).

### Changed

- Preferences are split into General, Privacy, Permissions and Advanced
  pages, with search. The placeholder privacy rows are gone.
- WebRTC is enabled. The Flatpak can play sound and use the microphone, and
  the Arch package lists GStreamer plugins for video and hardware decoding
  as optional dependencies.

### Fixed

- Enter in the command palette search field runs the highlighted command.
- Error pages no longer show the secure connection icon.

## [0.2.1] - 2026-11-19

### Fixed

- The Arch `PKGBUILD` attached to the release downloaded GitHub's generated
  archive, whose checksum differs from the published source archive, so
  `makepkg` rejected it. It now downloads the release asset, and the release
  workflow verifies every published asset and the `PKGBUILD` source after
  publishing.

## [0.2.0] - 2026-11-19

### Added

- Downloads to the XDG download directory with safe, unique file names,
  progress, cancel, open and show in folder (Ctrl+J).
- Find in page (Ctrl+F), per-tab zoom (Ctrl+Plus, Ctrl+Minus, Ctrl+0) and full
  screen (F11) for the browser, videos and pages.
- Site icons in the sidebar, including restored tabs before their page loads.
- Window size and maximized state are kept between launches.
- Main and Second workspaces with their own tab order and selection, keyboard
  reordering, reopening closed tabs and background links.
- Session restore after normal exits and crashes, creating WebKit views only
  when a tab is first selected.
- Address bar suggestions from history, bookmarks and open tabs, queried off
  the interface thread.
- Loading progress with Stop and native error pages with retry.
- Native preferences for the search provider, color scheme and startup.
- Links opened by other applications open in the running window.
- `--version` and `--help` command-line options.
- Release pipeline that publishes a Flatpak bundle, a source archive, an Arch
  `PKGBUILD`, an SPDX SBOM, checksums and build provenance attestations.

### Changed

- The Flatpak builds offline from vendored Cargo sources.
- Arch packaging gains a release `PKGBUILD` next to the development one, both
  following the Arch Rust package guidelines.
- Unused dependencies were removed, shrinking the dependency graph from 310 to
  159 crates, and the Flatpak no longer requests the Secret Service.

### Fixed

- The window background and the sidebar text colors in the light scheme.
- A GTK warning when closing the window with the address bar focused.

## [0.1.1] - 2026-11-17

### Changed

- Updated Cargo dependencies, including rustls 0.23.46 and rusqlite 0.43,
  addressing RUSTSEC-2026-0459.
- Updated the Flatpak runtime to GNOME 51.

### Fixed

- Meson installation of the executable and the application icon.

[0.9.3]: https://github.com/bernardopg/bitter-browser/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/bernardopg/bitter-browser/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/bernardopg/bitter-browser/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/bernardopg/bitter-browser/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/bernardopg/bitter-browser/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/bernardopg/bitter-browser/compare/v0.6.2...v0.7.0
[0.6.2]: https://github.com/bernardopg/bitter-browser/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/bernardopg/bitter-browser/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/bernardopg/bitter-browser/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/bernardopg/bitter-browser/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/bernardopg/bitter-browser/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/bernardopg/bitter-browser/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/bernardopg/bitter-browser/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/bernardopg/bitter-browser/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/bernardopg/bitter-browser/releases/tag/v0.1.1
[0.9.4]: https://github.com/bernardopg/bitter-browser/compare/v0.9.3...v0.9.4
[0.9.5]: https://github.com/bernardopg/bitter-browser/compare/v0.9.4...v0.9.5
[0.9.8]: https://github.com/bernardopg/bitter-browser/compare/v0.9.7...v0.9.8
[0.9.7]: https://github.com/bernardopg/bitter-browser/compare/v0.9.6...v0.9.7
[0.9.6]: https://github.com/bernardopg/bitter-browser/compare/v0.9.5...v0.9.6
