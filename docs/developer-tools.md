# Developer tools

Use Bitter DevTools to follow a request, change a style or inspect data in
the current tab. Use WebKit's Web Inspector to pause JavaScript or record
a timeline. Both share the same dock.

## Start with a page

Enable developer tools in **Preferences → Advanced**. Open a web page,
then press **Ctrl+K** and choose **Open Bitter DevTools**. The browser
remembers the last panel. In a narrow dock, use the menu in place of the
tabs. Drag the divider to resize the dock, or use **Move Inspector to the
Other Side** to place it below or beside the page.

Open the tools **before** reloading the page. Turn on **Preserve log** if
the action you are investigating navigates away. Closing the dock ends
recording in an ordinary tab. Switching to **Web Inspector** and returning
with a panel command keeps the logs and filters; closing the inspector
directly ends the session.

## Find out why a button is too wide

1. Open **Elements**, enter a selector such as `#go` and press Enter.
   If several elements match, the panel selects the first. You can also
   move up or down the displayed branch of the tree.
2. In **Rules**, look for declarations that compete. A line through a
   declaration means it lost. A stripe on the left means only some parts
   of a shorthand lost. Select a declaration to edit an inline override.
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

Press the pencil beside a color declaration in **Rules**. The color strip
below the toolbar shows a swatch and red, green, blue and alpha sliders.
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

In **Elements**, select a container and turn on the grid icon at the end
of the style toolbar. Scroll the page or resize the window. The overlay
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
messages have a count. Expand a long message to read it in full. To check
the selected example from the page itself, enter
`document.querySelector('#go')?.offsetWidth`. In this example it returns
`62`. The Console runs JavaScript in the page, so only run code you trust.

![Console with a repeated warning and the result of evaluating 6 times 7](assets/devtools/console-light-compact.png)

**Ctrl+Shift+E** opens **Network**. Reload, filter by part of a URL and
select a row. Turn on **Details**. In the example, `/data` returned HTTP
200. Open **Response** to check that it returned the expected JSON, not
an HTML error page with a successful status. Use **Payload** for the
submitted data, **Headers** for redirects and **Timing** for delays.

![Network filtered to the single request for /data, with Details enabled](assets/devtools/network-light-compact.png)

The summary counts filtered rows. **Export** includes hidden requests
since the last clear. Check URLs and bodies before sharing a HAR: masking
credential headers does not remove private data from those fields.
**Offline**, throttling and blocking apply to **every tab in the window**.
Restore **No throttling**, turn off **Offline** and clear any blocks when done.

## Check what the site saved

Press **Shift+F9** for **Storage**. Choose cookies, local storage or
session storage. Select a row, change its value and press **Save**. To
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

This is a snapshot of up to 100 recent entries, not a CPU profile. For a
recording, open **Web Inspector → Timelines** before repeating the action.

## When to use Web Inspector

- **F12** or **Ctrl+Shift+I** opens Web Inspector. Use **Sources** for
  breakpoints and stepping, or **Storage** for IndexedDB.
- Right-click a page element and choose **Inspect Element** to start from
  the rendered page rather than a selector.
- Use **More rules in Web Inspector** for missing stylesheets, advanced
  nesting or container queries. The native view limits CSS work and can
  only recover cross-origin styles from responses the tab still holds.

For exact limits, see the [panel reference](daily-browsing.md#bitter-devtools).
For repeatable checks from a script, see [browser automation](agents.md).
