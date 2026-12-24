use gtk4::{glib, prelude::*};
use libadwaita as adw;

const APP_CSS: &str = r#"
/* Motion: short, eased transitions; GTK disables them when animations are off. */

/* Secondary text: a step behind the main text that still reaches 4.5:1 on
   every background it is shown on, in the light and the dark style.
   libadwaita's .dim-label (55%) gives 3.2:1 in the light style, so text
   never uses it; it is for icons. With high contrast, libadwaita's
   --dim-opacity (90%) is used instead. See branding/README.md. */
.secondary-text {
  color: color-mix(in srgb, currentColor 75%, transparent);
}

@media (prefers-contrast: more) {
  .secondary-text {
    color: color-mix(in srgb, currentColor var(--dim-opacity), transparent);
  }
}

/* Window chrome: one continuous surface for the toolbar and sidebar. */
.browser-chrome headerbar {
  background-color: @window_bg_color;
  box-shadow: none;
  border-bottom: 1px solid alpha(currentColor, 0.07);
  min-height: 50px;
}

.browser-chrome headerbar button {
  border-radius: 9px;
  transition: background-color 150ms ease, opacity 150ms ease;
}

.browser-chrome headerbar button:disabled {
  opacity: 0.35;
}

/* Loading progress: a thin accent line that fades in and out. */
.navigation-progress {
  opacity: 0;
  transition: opacity 320ms ease;
}

.navigation-progress.loading {
  opacity: 1;
  transition: opacity 120ms ease;
}

.navigation-progress trough,
.navigation-progress progress {
  min-height: 2px;
  border: none;
  border-radius: 0 2px 2px 0;
}

.navigation-progress trough {
  background: transparent;
}

.navigation-progress progress {
  background-image: linear-gradient(to right, alpha(@accent_bg_color, 0.55), @accent_bg_color);
  transition: min-width 200ms ease;
}

/* Address bar. */
.omnibar {
  min-height: 36px;
  border-radius: 11px;
  border: none;
  background-color: alpha(currentColor, 0.065);
  color: @window_fg_color;
  padding: 0 12px;
  box-shadow: inset 0 0 0 1px transparent;
  transition: background-color 160ms ease, box-shadow 160ms ease;
}

.omnibar:hover {
  background-color: alpha(currentColor, 0.09);
}

.omnibar:focus-within {
  background-color: @view_bg_color;
  box-shadow: inset 0 0 0 2px alpha(@accent_color, 0.75), 0 0 0 4px alpha(@accent_color, 0.14);
}

.omnibar image {
  opacity: 0.6;
  margin-right: 4px;
  transition: opacity 160ms ease, color 160ms ease;
}

.omnibar.secure image {
  color: @success_color;
  opacity: 0.9;
}

.omnibar.insecure image {
  color: @warning_color;
  opacity: 1;
}

/* Sidebar. */
.browser-chrome .sidebar {
  min-width: 220px;
  background-color: @sidebar_bg_color;
  color: @sidebar_fg_color;
  border-right: 1px solid alpha(currentColor, 0.07);
}

.sidebar .sidebar-creation {
  margin: 0 8px;
}

.sidebar .pins {
  margin: 0 10px 6px 10px;
}

.workspace-switcher {
  margin: 5px 8px;
  padding: 0;
}
.workspace-switcher button {
  min-width: 0;
  min-height: 24px;
  padding: 0;
  margin: 0 2px;
  border-radius: 7px;
  border: none;
  background: transparent;
  box-shadow: none;
  font-weight: 600;
  font-feature-settings: "tnum";
}
.workspace-switcher button:hover { background-color: alpha(currentColor, 0.08); }
.workspace-switcher button:checked {
  background-color: alpha(@accent_bg_color, 0.18);
  color: @accent_color;
  box-shadow: inset 0 -2px @accent_bg_color;
}
.sidebar > separator { margin: 0 10px 5px; }
.sidebar .quick-access {
  border-top: 1px solid alpha(currentColor, 0.15);
  margin: 0 8px;
  padding: 5px 0;
}
.sidebar .quick-access button {
  min-width: 0;
  min-height: 32px;
  padding: 0;
  margin: 0;
  border-radius: 9px;
}
.sidebar .quick-access button:hover { background-color: alpha(currentColor, 0.10); }

.sidebar .new-tab {
  margin: 2px 0 6px 0;
  min-height: 34px;
  border-radius: 10px;
  font-weight: 500;
  opacity: 0.85;
  transition: background-color 150ms ease, opacity 150ms ease;
}

.sidebar .new-tab:hover {
  opacity: 1;
}

.sidebar separator {
  background-color: transparent;
  min-height: 0;
}

.tab-list {
  background-color: transparent;
}

.tab-item {
  min-height: 38px;
  border-radius: 10px;
  margin: 1px 8px;
  transition: background-color 160ms ease, box-shadow 160ms ease;
}

.tab-item:hover {
  background-color: alpha(currentColor, 0.055);
}

.tab-item:selected,
.tab-item:selected:hover {
  background-color: alpha(@accent_bg_color, 0.16);
  box-shadow: inset 0 0 0 1px alpha(@accent_bg_color, 0.22);
}

.tab-item .tab-title {
  font-size: 0.95em;
  opacity: 0.86;
  transition: opacity 160ms ease;
}

.tab-item:selected .tab-title {
  opacity: 1;
  font-weight: 600;
}

/* A tab whose page was unloaded to save memory: faded until it is shown. */
.tab-item.unloaded .tab-title,
.tab-item.unloaded .tab-icon {
  opacity: 0.5;
}

.tab-item.unloaded:hover .tab-title,
.tab-item.unloaded:hover .tab-icon {
  opacity: 0.72;
}

/* A window that a program can control: a line all around says so. */
window.automated {
    box-shadow: inset 0 0 0 2px @warning_color;
}

/* A tab shown in the split view: an accent bar on its leading edge. */
.split-row .tab-item { padding: 0; margin: 0; }
.split-row .tab-item .tab-close { min-width: 16px; padding: 0; }
.tab-item.split {
  box-shadow: inset 3px 0 0 0 alpha(@accent_bg_color, 0.75);
}

.tab-item.split:selected,
.tab-item.split:selected:hover {
  box-shadow:
    inset 3px 0 0 0 @accent_bg_color,
    inset 0 0 0 1px alpha(@accent_bg_color, 0.22);
}

/* The two panes of the split view: a line on top marks the one in use. */
.split-pane {
  border-top: 2px solid transparent;
  transition: border-color 160ms ease;
}

.split-pane.active {
  border-top-color: @accent_bg_color;
}

.split-panes > separator {
  background-color: alpha(currentColor, 0.14);
  min-width: 1px;
}

/* The native developer dock: a hairline like the split view's, with room
   to grab it. */
.inspector-dock > separator {
  background-color: alpha(currentColor, 0.14);
  min-width: 1px;
  min-height: 1px;
}

.tab-item .tab-close {
  min-width: 24px;
  min-height: 24px;
  padding: 0;
  opacity: 0;
  transition: opacity 140ms ease, background-color 140ms ease;
}

.tab-item:hover .tab-close,
.tab-item:selected .tab-close,
.tab-item .tab-close:focus-visible {
  opacity: 0.7;
}

.tab-item .tab-close:hover {
  opacity: 1;
  background-color: alpha(currentColor, 0.1);
}

.tab-item .tab-audio {
  min-width: 24px;
  min-height: 24px;
  padding: 0;
  opacity: 0.75;
  transition: opacity 140ms ease, background-color 140ms ease;
}

.tab-item .tab-audio:hover {
  opacity: 1;
  background-color: alpha(currentColor, 0.1);
}

/* Folders in the tab list. */
.tab-folder {
  min-height: 32px;
  border-radius: 10px;
  margin: 3px 8px 1px 8px;
  border-left: 2px solid alpha(currentColor, 0.12);
  transition: background-color 160ms ease;
}

.tab-folder.folder-blue { border-left-color: var(--blue-3); background-color: alpha(var(--blue-3), 0.10); }
.tab-folder.folder-green { border-left-color: var(--green-3); background-color: alpha(var(--green-3), 0.10); }
.tab-folder.folder-amber { border-left-color: var(--yellow-4); background-color: alpha(var(--yellow-4), 0.10); }
.tab-folder.folder-rose { border-left-color: var(--red-3); background-color: alpha(var(--red-3), 0.10); }
.tab-folder.folder-violet { border-left-color: var(--purple-3); background-color: alpha(var(--purple-3), 0.10); }

.tab-folder:hover {
  box-shadow: inset 0 0 0 1px alpha(currentColor, 0.12);
}

.tab-folder image {
  opacity: 0.6;
}

.tab-folder .tab-folder-name {
  font-weight: 600;
  font-size: 0.9em;
}

.tab-folder .folder-options > button {
  min-width: 22px;
  min-height: 22px;
  padding: 0;
}

.tab-folder .folder-icon,
.pins .pin-custom {
  font-size: 1.15em;
}

.tab-item.nested {
  margin-left: 22px;
}

/* Quick-access pins: a grid of site icons above the tabs. */
.pins button.pin {
  min-width: 40px;
  min-height: 40px;
  padding: 0;
  border-radius: 11px;
  background-color: alpha(currentColor, 0.065);
  transition: background-color 150ms ease;
}

.pins button.pin:hover {
  background-color: alpha(currentColor, 0.13);
}

.pins .pin-initial {
  font-weight: 700;
  opacity: 0.75;
}

.pins flowboxchild {
  padding: 0;
}

/* The profile in use, at the foot of the sidebar. */




/* Private tabs and the address bar while one is shown. */
.tab-item.private-tab {
  background-image: linear-gradient(to right, alpha(#7c4ddb, 0.13), transparent 70%);
}

.tab-item.private-tab:selected,
.tab-item.private-tab:selected:hover {
  background-color: alpha(#7c4ddb, 0.2);
  box-shadow: inset 0 0 0 1px alpha(#7c4ddb, 0.4);
}

.omnibar.private {
  background-color: alpha(#7c4ddb, 0.16);
}

.omnibar.private:focus-within {
  box-shadow: inset 0 0 0 2px alpha(#7c4ddb, 0.8), 0 0 0 4px alpha(#7c4ddb, 0.16);
}

/* Keyboard focus is always visible on tab rows, also when selected. */
.tab-item:focus-visible {
  outline: 2px solid alpha(@accent_color, 0.8);
  outline-offset: -2px;
}

/* Bookmark star at the end of the address bar: tinted when saved. */
.omnibar image.right {
  margin-right: 0;
  margin-left: 4px;
}

.omnibar image.right:hover {
  opacity: 1;
}

.omnibar.bookmarked image.right {
  color: @accent_color;
  opacity: 1;
}

/* Keys in the keyboard shortcuts dialog. */
.shortcut-keys {
  padding: 3px 9px;
  border-radius: 7px;
  font-size: 0.9em;
  font-feature-settings: "tnum";
  background-color: alpha(currentColor, 0.08);
  box-shadow: inset 0 -1px 0 alpha(currentColor, 0.12);
}

.command-palette-empty {
  padding: 28px 0;
}

/* Find bar. */
.find-bar > revealer > box {
  background-color: @window_bg_color;
  border-bottom: 1px solid alpha(currentColor, 0.07);
  box-shadow: none;
}

.find-bar entry {
  border-radius: 10px;
}

/* Address suggestions. */
.omnibar-suggestions > contents {
  border-radius: 14px;
  padding: 6px;
}

.omnibar-suggestions list {
  background-color: transparent;
}

.omnibar-suggestions row {
  min-height: 48px;
  border-radius: 9px;
  margin: 1px 0;
  transition: background-color 120ms ease;
}

.omnibar-suggestion-detail {
  font-size: 0.9em;
}

/* Downloads. */
.downloads-active {
  color: @accent_color;
}

.downloads-popover > contents {
  border-radius: 16px;
}

.download-list {
  background: transparent;
}

.download-row {
  transition: background-color 140ms ease;
}

.download-row .download-name {
  font-weight: 600;
}

.download-row .download-icon {
  opacity: 0.8;
}

.download-failed .download-icon {
  opacity: 0.55;
}

.download-progress trough,
.download-progress progress {
  min-height: 4px;
  border-radius: 99px;
}

.downloads-empty {
  padding: 12px 0;
}

/* Command palette. */
.command-palette searchentry {
  min-height: 42px;
  border-radius: 12px;
}

.command-palette .boxed-list row {
  min-height: 42px;
  transition: background-color 120ms ease;
}

/* Permission requests: a bar above the page, tinted with the accent. */
.permission-bar {
  padding: 10px 14px 10px 16px;
  background-color: mix(@window_bg_color, @accent_bg_color, 0.1);
  border-bottom: 1px solid alpha(@accent_bg_color, 0.25);
}

.permission-bar image {
  color: @accent_color;
}

.permission-bar button {
  min-height: 30px;
  padding: 0 16px;
}

/* Where a hovered link goes, in the page's bottom corner. */
.link-status {
  margin: 0 0 6px 6px;
  padding: 4px 10px;
  border-radius: 8px;
  font-size: 0.88em;
  color: @window_fg_color;
  background-color: alpha(@window_bg_color, 0.94);
  border: 1px solid alpha(currentColor, 0.1);
  box-shadow: 0 2px 8px alpha(black, 0.16);
}

/* The address bar's connection icon opens the site panel. */
.omnibar image:first-child {
  transition: opacity 120ms ease;
}

.omnibar image:first-child:hover {
  opacity: 0.7;
}

/* Auto-hide: the sidebar and toolbar float over the page as cards. The
   transparent padding leaves room for the shadow inside the revealer. */
.sidebar-frame.floating {
  padding: 6px 14px 6px 6px;
}

.browser-chrome .sidebar-frame.floating .sidebar {
  border-radius: 12px;
  border: 1px solid alpha(currentColor, 0.09);
  box-shadow: 0 10px 30px alpha(black, 0.24), 0 1px 4px alpha(black, 0.12);
}

.toolbar-frame.floating {
  padding-bottom: 8px;
}

.browser-chrome .toolbar-frame.floating headerbar {
  border-bottom-color: alpha(currentColor, 0.1);
  box-shadow: 0 4px 8px alpha(black, 0.14);
}

/* Compact: shorter rows and a lower toolbar. */
.density-compact headerbar {
  min-height: 42px;
}

.density-compact .omnibar {
  min-height: 32px;
  border-radius: 10px;
}

.browser-chrome .density-compact .sidebar {
  min-width: 204px;
}

.density-compact .workspace-switcher {
  margin: 4px 8px;
}

.density-compact .workspace-switcher button {
  min-height: 24px;
}

.density-compact .sidebar .new-tab {
  margin: 0 0 4px 0;
  min-height: 30px;
}

.density-compact .sidebar .sidebar-creation {
  margin: 0 6px;
}

.density-compact .tab-item {
  min-height: 31px;
  margin: 0 6px;
  border-radius: 8px;
}

.density-compact .tab-folder {
  min-height: 28px;
  margin: 2px 6px 0 6px;
  border-radius: 8px;
}

.density-compact .tab-item.nested {
  margin-left: 18px;
}

.density-compact .pins button.pin {
  min-width: 34px;
  min-height: 34px;
  border-radius: 9px;
}

.density-compact .sidebar .pins {
  margin: 0 8px 4px 8px;
}



/* Ultra compact: the smallest controls that stay readable. */
.density-ultra-compact headerbar {
  min-height: 36px;
}

.density-ultra-compact headerbar button,
.density-ultra-compact headerbar menubutton > button {
  min-height: 26px;
  min-width: 26px;
  padding: 0 4px;
}

.density-ultra-compact .omnibar {
  min-height: 28px;
  border-radius: 8px;
  padding: 0 10px;
}

.browser-chrome .density-ultra-compact .sidebar {
  min-width: 196px;
}

.density-ultra-compact .workspace-switcher {
  margin: 3px 8px;
  padding: 0;
  border-radius: 9px;
}

.density-ultra-compact .workspace-switcher button {
  min-height: 21px;
  border-radius: 7px;
  font-size: 0.9em;
}

.density-ultra-compact .sidebar .new-tab {
  margin: 0 0 2px 0;
  min-height: 26px;
  border-radius: 7px;
  font-size: 0.9em;
}

.density-ultra-compact .sidebar .sidebar-creation {
  margin: 0 4px;
}

.density-ultra-compact .tab-item {
  min-height: 26px;
  margin: 0 4px;
  border-radius: 7px;
}

.density-ultra-compact .tab-item .tab-title,
.density-ultra-compact .tab-folder .tab-folder-name {
  font-size: 0.88em;
}

.density-ultra-compact .tab-item .tab-close,
.density-ultra-compact .tab-item .tab-audio {
  min-width: 20px;
  min-height: 20px;
}

.density-ultra-compact .tab-folder {
  min-height: 24px;
  margin: 1px 4px 0 4px;
  border-radius: 7px;
}

.density-ultra-compact .tab-folder .folder-options > button {
  min-width: 20px;
  min-height: 20px;
}

.density-ultra-compact .tab-item.nested {
  margin-left: 14px;
}

.density-ultra-compact .pins button.pin {
  min-width: 30px;
  min-height: 30px;
  border-radius: 8px;
}

.density-ultra-compact .sidebar .pins {
  margin: 0 6px 3px 6px;
}



/* Bitter DevTools in the tab's dock: toolbars on the window background,
   panels on the view background, toolbar heights per density
   (branding/README.md, "Row heights per density"). One size of text for
   everything, a little smaller than the interface's, in whole pixels:
   GTK's GPU renderers cut the top row of pixels off the letters at some
   fractional sizes. */
.devtools {
  background-color: @view_bg_color;
  font-size: round(0.82em, 1px);
  --monospace-font-size: 1em;
}
.devtools .caption, .devtools .numeric, .devtools .heading,
.devtools columnview > header > button { font-size: 1em; }
.devtools button, .devtools columnview > header > button { font-weight: normal; }
.devtools .heading { font-weight: 600; }
.devtools statuspage.compact .title { font-size: 1.25em; }
.devtools statuspage.compact .icon { -gtk-icon-size: 48px; }
.devtools statuspage.low > scrolledwindow > viewport > box { margin: 6px 12px; border-spacing: 8px; }
.devtools statuspage.low > scrolledwindow > viewport > box > clamp > box { border-spacing: 6px; }
.devtools checkbutton { min-height: 20px; padding: 0 3px; border-spacing: 4px; }
.devtools checkbutton > check {
  min-height: 12px;
  min-width: 12px;
  padding: 1px;
  -gtk-icon-size: 12px;
  border-radius: 4px;
}

.devtools-toolbar {
  background-color: @window_bg_color;
  border-bottom: 1px solid alpha(currentColor, 0.09);
  min-height: 28px;
  padding: 0 4px;
}
.devtools-toolbar button, .devtools stackswitcher > button,
.devtools-toolbar entry, .devtools-toolbar searchentry {
  min-height: 22px;
  min-width: 14px;
  padding: 0 6px;
  margin: 2px 0;
  border-radius: 5px;
}
.devtools-toolbar dropdown > button { padding: 0 4px 0 6px; }
.devtools-toolbar entry > image, .devtools-toolbar searchentry > image { -gtk-icon-size: 14px; }
.devtools-toolbar button.image-button {
  padding: 0 4px;
  -gtk-icon-size: 14px;
}
.devtools stackswitcher > button {
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  min-height: 24px;
  margin: 0;
  padding: 1px 8px;
}
.devtools stackswitcher > button:hover { background: alpha(@view_fg_color, 0.06); }
.devtools stackswitcher > button:checked {
  background: alpha(@accent_bg_color, 0.10);
  color: @accent_color;
  box-shadow: inset 0 -2px @accent_color;
}
.density-compact .devtools-toolbar { min-height: 26px; }
.density-ultra-compact .devtools-toolbar { min-height: 24px; }
.density-ultra-compact .devtools-toolbar button,
.density-ultra-compact .devtools-toolbar entry,
.density-ultra-compact .devtools-toolbar searchentry {
  min-height: 20px;
  margin: 1px 0;
}
.devtools .css-selector {
  color: @accent_color;
  font-family: var(--monospace-font-family);
  padding: 2px 8px;
}
.devtools .css-name { color: @accent_color; }
.devtools .css-overridden label { text-decoration-line: line-through; opacity: 0.68; }
.devtools .css-mixed { border-left: 2px solid @warning_color; }
.devtools .box-layer {
  border: 1px dashed alpha(currentColor, 0.52);
  padding: 0 2px;
}
.devtools .box-margin { background: mix(@view_bg_color, #ed8329, 0.32); color: @view_fg_color; margin-top: 6px; }
.devtools .box-border { background: mix(@view_bg_color, #e5b500, 0.38); border-style: solid; }
.devtools .box-padding { background: mix(@view_bg_color, #28b45b, 0.32); }
.devtools .box-content { background: mix(@view_bg_color, #258eea, 0.35); padding: 3px; }
.devtools entry.box-number {
  min-width: 0; min-height: 20px; padding: 0; border: none;
  font-variant-numeric: tabular-nums;
  background: transparent; color: @view_fg_color;
}
.devtools entry.box-number:hover, .devtools entry.box-number:focus-within { background: @view_bg_color; }
.devtools .layout-facts { padding: 4px 6px; }
.devtools .layout-facts .caption { color: @accent_color; }

/* The panels' lists: row heights per density, no row backgrounds, and a
   selected row's text in the plain text color (branding/README.md,
   "Colors of levels and statuses"). */
.devtools-list > listview > row {
  min-height: 22px;
  padding: 0 6px;
}
.devtools-list.data-table > listview > row > cell { padding: 1px 6px; }
.devtools-list > header > button { min-height: 22px; padding: 0 6px; }
scrolledwindow.devtools-list > listview { padding: 2px 0; }

/* The network columns already pad their cells. Extra row padding
   makes their combined width exceed the allocation on a narrow dock. */
#network-list > listview > row {
  padding-left: 0;
  padding-right: 0;
}
.density-compact .devtools-list > listview > row {
  min-height: 20px;
}

.density-ultra-compact .devtools-list > listview > row {
  min-height: 18px;
}

.devtools-list > listview > row:selected label.devtools-message {
  color: @view_fg_color;
}

.devtools-count {
  background-color: alpha(@view_fg_color, 0.08);
  color: @view_fg_color;
  border-radius: 9999px;
  padding: 0 6px;
}

/* The Console's expander and the link of a source, which opens the Web
   Inspector. A source is accent-colored, as links to sources are, and
   plain on a selected row like the message. */
.devtools-list button.devtools-expander,
.devtools-list button.devtools-source {
  min-width: 0;
  min-height: 0;
  padding: 0 2px;
}

.devtools-list button.devtools-source label {
  color: @accent_color;
}

.devtools-list > listview > row:selected button.devtools-source label {
  color: @view_fg_color;
}

.devtools-list > listview > row:selected label.error,
.devtools-list > listview > row:selected label.warning {
  color: @view_fg_color;
}

.devtools-prompt {
  padding: 2px 6px;
  border: 1px solid alpha(@view_fg_color, 0.16);
  border-radius: 8px;
}
.devtools-prompt:focus-within {
  border-color: @accent_color;
}
.devtools .snapshot-row {
  padding: 0 7px;
  min-height: 20px;
  border-radius: 4px;
}
.density-compact .devtools .snapshot-row { min-height: 18px; }
.density-ultra-compact .devtools .snapshot-row { min-height: 16px; padding: 0 5px; }
.density-compact .devtools entry.box-number { min-height: 18px; }
.density-ultra-compact .devtools entry.box-number { min-height: 16px; }
.devtools .snapshot-row.timeline-selected { background: alpha(@accent_bg_color, 0.15); }
.devtools .dom-line { border-radius: 0; padding: 0 6px 0 2px; min-height: 18px; }
.density-compact .devtools .dom-line { min-height: 17px; }
.density-ultra-compact .devtools .dom-line { min-height: 16px; }
.devtools .dom-arrow { margin-top: 1px; }
.devtools .dom-current { background: alpha(@accent_bg_color, 0.16); }
.devtools .devtools-note { padding: 3px 8px; border-top: 1px solid alpha(currentColor, 0.09); }
.devtools .devtools-footer .devtools-toolbar {
  border-bottom: none;
  border-top: 1px solid alpha(currentColor, 0.09);
}
.devtools-toolbar entry:focus-within {
  outline-color: @accent_color;
}
.devtools-summary {
  background-color: @window_bg_color;
  border-top: 1px solid alpha(currentColor, 0.07);
}
"#;

pub fn load() {
    let Some(display) = gtk4::gdk::Display::default() else {
        tracing::warn!("Cannot load application CSS before a GTK display is available");
        return;
    };

    let provider = gtk4::CssProvider::new();
    provider.load_from_string(APP_CSS);
    follow_contrast(&provider);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// Keeps the `prefers-contrast` rules of `provider` in step with the
/// desktop. Each provider answers that media query for itself, and
/// libadwaita only tells its own ones. GTK before 4.20 has no such query.
fn follow_contrast(provider: &gtk4::CssProvider) {
    let Some(property) = provider.find_property("prefers-contrast") else {
        return;
    };
    let Some(values) = glib::EnumClass::with_type(property.value_type()) else {
        return;
    };
    let provider = provider.downgrade();
    let apply = move |style: &adw::StyleManager| {
        let name = if style.is_high_contrast() {
            "more"
        } else {
            "no-preference"
        };
        if let (Some(provider), Some(value)) = (provider.upgrade(), values.to_value_by_nick(name)) {
            provider.set_property_from_value("prefers-contrast", &value);
        }
    };
    let style = adw::StyleManager::default();
    apply(&style);
    style.connect_high_contrast_notify(apply);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GTK's GPU renderers cut the top row of pixels off the letters at
    /// some fractional sizes (13.5 px of Adwaita Sans, 12.1 px of Adwaita
    /// Mono), which the software renderer of these tests does not show.
    #[gtk4::test]
    fn text_of_the_developer_tools_has_a_whole_number_of_pixels() {
        let _guard = crate::test_support::gtk_lock();
        load();
        let window = gtk4::Window::new();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("devtools");
        window.set_child(Some(&panel));
        for class in ["", "monospace", "caption", "numeric", "heading"] {
            let label = gtk4::Label::new(Some("Áb"));
            label.add_css_class(class);
            panel.append(&label);
            let font = label.pango_context().font_description().unwrap();
            assert!(font.is_size_absolute(), "{class}: {font}");
            let size = f64::from(font.size()) / f64::from(gtk4::pango::SCALE);
            assert_eq!(size.fract(), 0.0, "{class}: {size}");
            assert!((10.0..=14.0).contains(&size), "{class}: {size}");
        }
        window.destroy();
        // 11 pt times 0.92 is 13.49 px.
        assert!(!APP_CSS.contains("0.92em"));
    }

    #[gtk4::test]
    fn application_css_parses_without_errors() {
        let _guard = crate::test_support::gtk_lock();
        let provider = gtk4::CssProvider::new();
        let errors = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = errors.clone();
        provider.connect_parsing_error(move |_, section, error| {
            seen.borrow_mut()
                .push(format!("{}: {error}", section.to_str()));
        });
        provider.load_from_string(APP_CSS);
        assert!(errors.borrow().is_empty(), "{:?}", errors.borrow());
        // Loading twice for the display is harmless.
        load();
        load();
    }
}
