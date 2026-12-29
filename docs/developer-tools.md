# Developer tools

Use Bitter DevTools to follow a request, change a style or inspect data in
the current tab. **F12** or **Ctrl+Shift+I** toggles the same native dock.
Use **Ctrl+Shift+C** and click the page to select an element. Press
the shortcut again to cancel.

## Start with a page

Enable developer tools in **Preferences → Advanced**. Open a web page,
then press **Ctrl+K** and choose **Open Bitter DevTools**. The browser
remembers the last panel. In a narrow dock, use the menu in place of the
tabs. Drag the divider to resize the dock. The button beside the close
button, or **Move Inspector to the Other Side**, places it below or beside
the page.

Open the tools **before** reloading the page. Turn on **Preserve log** in
Console or Network if the action you are investigating navigates away. Closing the dock ends
recording in an ordinary tab. Switching panels keeps the filters and logs.

## Debug

Open **Debug** or click a source in Console to filter recorded messages
by their location. Search for part of the message or source, then press
Enter. **Errors only** limits the results to errors. Refresh to include
new messages. Debug reads the current tab's recorder without fetching
source files or opening a second inspector.

### Debug the current tab

Open **F12 → Debug → Sources**. The page keeps its current state, login
and network session. Bitter connects the dock directly to this WebKit view.
It does not open a network listener or grant access to automation clients.

1. Choose a script. Click its line number to add or remove a breakpoint.
   For a conditional breakpoint, enter a line and a JavaScript condition,
   then click **Toggle breakpoint**. Conditions run with page privileges.
2. Trigger the action on the page. The dock shows the call stack and marks
   the paused line. Use **Step into**, **Step over**, **Step out** or
   **Resume**. A pending breakpoint needs an executable line.
3. From **Performance → CPU and memory** or the same **Sources** panel,
   click **Start profiling**. Exercise the page, then click **Stop profiling**.
   Recording continues until you stop it, detach or leave the page. The report shows
   process CPU usage, memory by category and the 25 most frequent JavaScript
   leaf frames. A shared web process can include work from other documents.
4. **Heap snapshot** shows the 30 largest classes by shallow size. This
   excludes objects referenced through properties. Large snapshots can
   briefly slow down the page.
5. Turn off **Sources** or close the dock to detach and release a pause.
   Reloading or navigating can reset scripts, breakpoints and measurements.
   The viewer limits each script to 50,000 lines or two million characters.

The Sources view uses the engine's local inspector channel and a Bitter
frontend loaded as a private GLib resource. The feature requires a writable
runtime directory and a WebKitGTK build supporting that frontend interface.

### Debug a trusted local project

In **Debug** or **Performance**, choose **Debug local project…** and
select an HTML entry point. Bitter opens the same native dock in a
disposable browser with a temporary profile. The project must be trusted.
The directory containing the HTML file is served over loopback inside
a private network namespace. External resources and servers on the host
are unavailable. Close the project window to end the session.

WebKit's remote inspector has no authentication. Bitter starts it only
inside this isolated session. The launcher needs Python 3, iproute2,
util-linux and permission to create user and network namespaces. It never
falls back to a listener in the personal browser. This is network and
profile isolation, not a sandbox for running untrusted local projects.

1. Choose a script under **Sources**, enter a one-based line and optionally
   a JavaScript condition. Click **Toggle breakpoint**. Repeat to remove it.
2. Trigger the action in the page. The panel shows the call stack and marks
   the current line with an arrow. Use **Step into**, **Step over**,
   **Step out** and **Resume**. A pending breakpoint needs executable code.
3. Under **Performance → CPU and memory**, click **Start profiling**, run the
   workload, then **Stop profiling**. There is no fixed recording duration.
   CPU shows mean and peak process utilization. Memory shows first, current
   and peak values by category. The JavaScript table groups leaf samples
   by function and location and shows the 25 most frequent entries.
4. **Heap snapshot** groups live JavaScript objects by class, ordered by
   shallow bytes. These sizes exclude objects referenced through properties.
   The panel keeps the top 30 classes. The transport limits each message
   to 32 MiB. A larger snapshot can disconnect the debugger.

Toggle **Sources** or **CPU and memory** off to see the log or timeline.
The debugger attaches to the selected entry URL. Use one tab for it.
The source view displays up to 50,000 lines or two million characters.

### What the profiler measures

On 2026-12-28, WebKitGTK 2.54.6 on Arch Linux under X11 returned the
following results. Repeat the isolated debugger test with
`scripts/devtools-engine-check.sh` and check the daily smoke output for
`frame_timing`.

| Question | Instrument and observed result |
| --- | --- |
| Is the process busy? | CPUProfiler provided two utilization samples in a short capture. Mean 19.3%, peak 38.5%. These numbers describe the test run only. |
| Which JavaScript ran? | ScriptProfiler recorded the busy function `hot` in sampled stacks. Resource bars measure requests separately. |
| What occupies memory? | Memory events returned category totals and a heap snapshot included Object instances. The summary ranks shallow sizes. |
| Did a display frame arrive late? | Two requestAnimationFrame callbacks supplied increasing timestamps. PerformanceObserver exposed neither `frame` nor `long-animation-frame`. Callback spacing cannot establish delivery to the screen. |

For a rendering investigation, reproduce the page in a WebKit Web
Inspector build with the Rendering Frames timeline available. Record the
interaction under Timelines, select its interval and inspect layout and
paint work. If the target lacks that instrument, report frame delivery
as unavailable. The native dock has no compositor presentation trace.

### Long CPU and memory recordings

Both profiling modes collect CPU and memory measurements continuously.
Every five seconds Bitter asks WebKit to finish a batch of JavaScript
stacks and immediately starts the next. The report accumulates the batches
and includes the final partial batch when you stop. There can be a short
gap in JavaScript sampling at each boundary.

Bitter counts leaf samples for up to 2,048 distinct labels. Each label
uses at most 512 characters of the function name and location. Additional
labels share the **…** row. The table shows the top 25 by sample count.
This bounds the retained summary. Page allocations, WebKit buffers and
explicit heap snapshots can still consume additional memory. The five
second interval is a scheduling target and can vary under load.

### Inspect offline data

Open **Storage → Caches and workers** on a web page. For example, cache
a local asset in the console with
`caches.open("demo").then(c => c.put("/example", new Response("test")))`.
Choose **Refresh** to see its request and the service worker scopes,
script paths and states for the top document. The toolbar scrolls to show
the selected area and its refresh button in the side dock. Scroll sideways
to reach the other controls. A read error and an empty store have different
labels. A snapshot shows at most 100 cache rows from the first 100 caches
and 100 registrations. Paths omit queries and fragments. Cache names and
paths can still identify a site. No response bodies or headers are read.

**Clear Site Data** asks for confirmation and clears the site's other
data too. Reload before testing whether an existing worker still controls
an already open page.

### Browse IndexedDB

In any ordinary web tab, open **Storage → IndexedDB**. Select a database
and an object store. The arrows page through 25 primary keys at a time.
Values are bounded previews. Refresh to read changes. Navigation discards
the previous document's results. The viewer uses read-only transactions.

## Read the page's HTML

**Elements** shows the document as it is now, after the page's scripts
changed it: the doctype, every tag with its attributes, text, comments and
closing tags, one level of nesting further right each time.

- Click an arrow to open or close an element. With **Alt**, it opens or
  closes everything inside. A small page opens whole; a large one opens to
  about a screen of lines.
- Click a line to select its element and read its rules. A selector or the
  picker opens the way to its element and scrolls to it.
- With the keyboard, **Up** and **Down** move between lines. **Right**
  opens a line or enters it, **Left** closes it or goes to its parent, and
  **Enter** selects it.
- `flex` and `grid` mark the elements that lay out their children that way.

What you open stays open when you refresh and while you edit. Loading a
page starts again. The list shows 200 children of an element at a time
(the last line shows more), 1,000 lines in all, and shortens values after
1,024 characters. It does not show the inside of frames, shadow trees and
`<template>` elements.

![The HTML of a page with its attributes in color, beside the rules of body](assets/devtools/elements-dark-compact.png)

## Find out why a button is too wide

1. Open **Elements**, enter a selector such as `#go` and press Enter.
   If several elements match, the panel selects the first. You can also
   click its line in the HTML.
2. In **Rules**, look for declarations that compete. A line through a
   declaration means it lost. A stripe on the left means only some parts
   of a shorthand lost. Select a declaration to edit an inline override.
   The rule that wins comes first, and the inline style comes before all.
3. Check **Computed** for the value the browser actually uses. An inline
   change can still lose to an important declaration. The minus button
   removes the inline declaration, not the rule in the stylesheet.

![Rules for a grid button, including its color and two column widths](assets/devtools/rules-dark-compact.png)

In **Layout**, read from the center out: content, padding, border, margin.
The button below has two columns of 20 and 30 pixels. Its content is 50 px
wide. Add 4 px of padding and a 2 px border on **each** side and the
border box is 62 px wide. Margins sit outside that width.

![Box model showing 50 by 17 pixels of content, four pixels of padding and two pixels of border](assets/devtools/layout-dark-compact.png)

Hover over a number to locate that region on the page. Click a value,
type `12` or `12px` and press Enter. Leave the field without pressing
Enter to cancel. With `border-box`, the center displays the content size
but the editor starts from the CSS size, including padding and borders.
The grid button toggles a persistent [layout overlay](#inspect-the-layout-on-the-page).
Reload to discard style edits.

## Compare CSS rules

**Rules** lists every rule that is for the selected element now, the ones
that win first. That includes rules in `@media`, `@supports`, `@layer`,
`@container` and `@scope` whose conditions hold.

Clear the checkbox beside a declaration in **Rules** to disable it in
the live stylesheet. This affects every element matching that rule.
Check it again to restore the original value and `!important` priority.
A rule recovered from a cross-origin response is read-only. Reload to
discard edits; undo and disabled declarations are kept in the open session.

![Rules showing a blue important declaration and an overridden red one](assets/devtools/cascade-editor.png)

In `1–0–1`, the columns count IDs, classes (including attributes and
pseudo-classes), and types. `:is()` uses the highest specificity of its
arguments; `:where()` contributes zero. Unsupported selectors have no
score. WebKit resolves the winner independently of this hint.

Expand **Inherited values** to compare common inheritable properties with
the parent. This lists matching computed values without a local author
declaration; equal values alone do not prove where a style came from.

## Pick a color

Click a color declaration in **Rules**. The color strip below the toolbar
shows a swatch and red, green, blue and alpha sliders.
Moving a slider updates the draft value only. **Apply** writes it as an
inline style; **Cancel** restores the previous value and leaves the page
unchanged.

**Sample** turns the pointer into a crosshair over the page. Click a pixel
to take its red, green and blue values; the alpha and any `!important`
remain. The sampler reads only the visible page in this tab, not other
windows or the desktop. If WebKit cannot capture the page, the strip
shows *Sample unavailable* and keeps the draft.

![Color strip with sliders and a sampled blue preserving half alpha](assets/devtools/color-editor.png)

## Edit the DOM

Select a container in **Elements** and press **DOM**. Enter a basic HTML
tag such as `div` and plain text, then press **+** to append a child.
The new child becomes the selection. The pencil replaces text on a leaf,
the arrows move the element between siblings, and the trash button removes
it and selects its parent. Use the curved arrow to undo up to 25 edits.
Undo belongs to this document and panel session. Reloading loses edits.

![DOM toolbar with the updated div selected above its sibling](assets/devtools/dom-editor.png)

## Compare document order with layout

Select a grid or flex container in **Elements → Layout**. The numbered
rectangles below the box model show rendered child positions. The numbers
follow the order of elements in the DOM, not their position on screen.
Hover over a rectangle for its size and offset from the container's top
left in CSS pixels. Each axis scales independently to fit the diagram.

In this grid, item 1 spans both columns. Items 2 and 3 occupy 100 and
200 pixels with a 10-pixel gap. Scroll down for track sizes, named areas
and non-default alignment values.

![Four grid items, the first and last spanning both columns](assets/devtools/grid-map.png)

With `flex-direction: row-reverse`, the first child is on the right in
this left-to-right example. The blank space on the left is unused space,
not another child.

![Reversed flex row with item 2 highlighted and its position shown](assets/devtools/flex-map.png)

This is a snapshot. Refresh after a page script changes the layout. The
map considers the first 100 direct child elements, skipping absolute and
fixed positioning and zero-sized boxes. Text nodes, generated content and
empty grid tracks have no numbered box. Overflow is clipped at the edges.

## Inspect the layout on the page

In **Elements**, select a container and turn on the grid icon beside the
selector. Scroll the page or resize the window. The overlay
follows the current selector and lets clicks reach the page. Change the
selector to compare another container without closing the tool.

- For **Grid**, purple lines mark the track boundaries, centered in the
  gaps. Numbers start at 1. Named areas such as `header` appear inside
  the grid, even when one area spans multiple tracks.
- For **Flexbox**, follow the arrows labeled `main` and `cross` to check
  the direction of flow. With `row-reverse` on a left-to-right page,
  the main arrow points left.
- A regular element gets a border-box outline. For transformed containers,
  vertical writing modes or unresolved tracks, only the geometry that can
  be read is drawn. The overlay limits each axis to 128 tracks and checks
  at most 100 direct children.

Here `header` spans two tracks. The second vertical line runs through
the gutter separating `sidebar` from `content` below it.

![Numbered grid lines over a page with header, sidebar and content areas](assets/devtools/grid-overlay.png)

In this reversed row, the first item, Store, sits at the right. The
horizontal arrow points toward Products; the cross axis points down.

![Main and cross arrows over three flex items in reverse order](assets/devtools/flex-overlay.png)

Turn the icon off to remove the overlay. Leaving Elements, closing the
dock or navigating to another document also removes it. The drawing is
part of the browser, not an element inserted into the page.

## Follow a request from Console to Network

**Ctrl+Shift+J** opens **Console**. Filter by message or source. Repeated
messages have a count. A source is the file, the line and the column; hover
over it for the whole address, and over a message for its time. The format
marks of `console.log` (`%s`, `%d`, `%i`, `%f`, `%o`, `%O` and `%c`) are
applied. Of the styles of `%c`, the colors, bold, italic and lines are
shown; a color that could not be read on the panel is left out. Expand a
long message to read it in full.

`console.group` starts a group: its messages are indented below its title,
and the arrow beside the title hides and shows them. A search also finds
messages in a closed group. `console.table` shows an array or an object in
columns, up to 200 rows and 20 columns. A failed `console.assert` is an
error. `console.count`, `console.time`, `console.dir` and `console.trace`
are listed as messages. `console.clear` does not empty the panel; use
**Clear**.

To check
the selected example from the page itself, enter
`document.querySelector('#go')?.offsetWidth`. In this example it returns
`62`. The Console runs JavaScript in the page, so only run code you trust.

![Console with a repeated warning and the result of evaluating 6 times 7](assets/devtools/console-light-compact.png)

**Ctrl+Shift+E** opens **Network**. Reload, filter by part of a URL and
select a row. Turn on **Details**. In the example, `/data` returned HTTP
200. The list names a request by its file; hover over the name for the
address. Open **Response** to check that it returned the expected JSON, not
an HTML error page with a successful status. Use **Payload** for the
submitted data, **Headers** for redirects and **Timing** for delays.

![Network filtered to the single request for /data, with Details enabled](assets/devtools/network-light-compact.png)

The summary counts filtered rows. **Export** includes hidden requests
since the last clear. Check URLs and bodies before sharing a HAR: masking
credential headers does not remove private data from those fields.
**Offline**, throttling and blocking apply to **every tab in the window**.
Restore **No throttling**, turn off **Offline** and clear any blocks when done.

## Check what the site saved

Press **Shift+F9** for **Storage**. Choose cookies, local storage, session
storage, caches and workers or IndexedDB at the top; the first three say how many entries they
hold. Select a row, change its value in the fields below the list and press
**Save**. To
verify a local storage edit, read the same key in Console, for example
`localStorage.getItem('theme')`. Cookie flags such as `HttpOnly` explain
why a cookie visible here might not appear in `document.cookie`.

![Storage showing the cookie name, value, host, path, expiry and flags](assets/devtools/storage-light-compact.png)

These edits change the site's data. **Clear All** affects the selected
area. **Clear Site Data** also removes databases, service workers and
caches for that site and can sign you out.

## Read the timeline

Open **Performance** after reproducing the action and press **Refresh**.
Bars share one time scale. Select an event for its start, duration,
initiator and transferred bytes when available. A short mark may be an
instantaneous event. Read the numeric duration before drawing conclusions.

![Performance with the navigation event selected and its transfer size shown](assets/devtools/performance-dark-compact.png)

Click **Record**, perform the action and click **Stop recording**.
The timeline shows entries started during that interval. Times are relative
to its start. Navigation resets the interval. Refresh returns to the page
timeline. A snapshot contains up to 100 entries retained by the engine. It does not measure CPU
samples or heap allocations. Use [the tab profiler](#debug-the-current-tab) for those.
Incomplete stylesheet
coverage is indicated in Elements. Only retained responses can supply
cross-origin styles.

For exact limits, see the [panel reference](daily-browsing.md#bitter-devtools).
For repeatable checks from a script, see [browser automation](agents.md).
