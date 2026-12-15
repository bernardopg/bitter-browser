# WebKitGTK Web Inspector: reports for upstream

Drafts of four reports for the WebKit bug tracker
(<https://bugs.webkit.org>, component *Web Inspector* or *WebKitGTK*),
found while hosting the Web Inspector in Bitter Browser (DEV-02 in
[completed tasks](../completed-tasks.md)). The owner files them; each has a reduced case
that needs no Bitter Browser code.

Seen with WebKitGTK 2.54.4, GTK 4.24.2 and libadwaita 1.10.0 on Arch Linux,
under X11 (Xvfb); not yet checked under Wayland. Check each against the newest WebKitGTK before
filing, and link the bug here once it exists.

## 1. No API to set the docked inspector's size

**Component:** WebKitGTK.

**Summary:** `WebKitWebInspector` has `webkit_web_inspector_get_attached_height()`
but no setter, and the docked inspector opens at its default size every
time. An application cannot restore the size a person chose.

**Steps:**

1. In a GTK 4 application with a `WebKitWebView` and developer extras on,
   call `webkit_web_inspector_show()`; the inspector docks under the page.
2. Drag the inspector's top edge to make it taller.
3. Call `webkit_web_inspector_close()`, then `webkit_web_inspector_show()`.

**Expected:** a way to give the inspector the size it had, such as
`webkit_web_inspector_set_attached_height()` (and a width for the side
dock), or WebKit keeping the size itself.

**Actual:** it opens at the default height again.

**Notes:** Bitter Browser works around it by handling the `attach` signal and
placing the inspector's view in its own `GtkPaned`, which it sizes itself.

## 2. No API to start the element picker

**Component:** WebKitGTK.

**Summary:** applications cannot start the inspector's element selection
(the crosshair button), so the common Ctrl+Shift+C shortcut of other
browsers cannot be offered from the page.

**Steps:**

1. Show the inspector of a `WebKitWebView`.
2. With the keyboard focus in the page, look for a call that starts element
   selection, as `WebInspectorUIProxy::toggleElementSelection()` does inside
   WebKit.

**Expected:** a public call, such as
`webkit_web_inspector_toggle_element_selection()`.

**Actual:** none. The inspector's own Ctrl+Shift+C works only while the
keyboard focus is in the inspector.

**Notes:** Bitter Browser forwards the key press to the inspector's view
with `gtk_event_controller_key_forward()`. When the inspector is closed, its
page loads after the key press is gone, so the first press only opens it.

## 3. The inspector's form controls use the GTK font size

**Component:** Web Inspector (GTK port).

**Summary:** text fields and buttons in the inspector (the filter fields,
"Classes", "Pseudo", "Show unused CSS variables") are drawn at the GTK
font size, about 15 px, while the rest of the inspector uses 11 px.

**Steps:**

1. Open the inspector of any page.
2. Look at the Elements tab: the style filter field at the bottom, the
   "Classes" and "Pseudo" buttons, and a rule with unused CSS variables.

**Expected:** the same size as the surrounding inspector text.

**Actual:** they are noticeably larger. A screenshot is in the DEV-02
review of pull request #143.

## 4. `console.table()` logged before the inspector opens shows an empty row

**Component:** Web Inspector.

**Steps:**

1. Load a page with
   `<script>console.table([{name: "alpha", size: 1}])</script>`.
2. Open the inspector afterwards and select the Console tab.

**Expected:** the table, as when `console.table()` runs with the inspector
open.

**Actual:** the message has a source link (`page.html:1`) but an empty
body. Running the same call in the console prompt shows the table.
