# Automation tools

<!-- Written by `bitter-cli agent reference`. Do not edit: change `crates/bitter-agent/src/tools.rs` and run `BITTER_UPDATE_DOCS=1 cargo test -p bitter-agent generated_files`. -->

Every tool of [automation](agents.md), as the command line, the MCP server and the control protocol name it. The guide explains how they work together.

## Group `read`

### List tabs

List the open tabs with their ids, titles and addresses.

- Command line: `bitter-cli agent tabs`
- MCP tool: `browser_tabs`
- Protocol method: `tabs.list`
- The result holds text of the web page. The MCP server marks it as data.

It takes no parameters.

### Downloads

List the downloads with their file, source and state.

- Command line: `bitter-cli agent downloads [--cancel] [--to TO]`
- MCP tool: `browser_downloads`
- Protocol method: `browser.downloads`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `cancel` | boolean | no | Stop the downloads that are under way first. |
| `to` | string | no | Save the next downloads to this directory instead of the download directory (needs the grant files); an empty text ends that. |

### Wait

Wait until an element matches a selector, the page shows a text, a script returns a true value, the network is idle, or (with none of them) the page has loaded. Selectors and texts are looked for in the frames too, also those of other sites, and the result names the frame that matched.

- Command line: `bitter-cli agent wait [--selector SELECTOR] [--text TEXT] [--script SCRIPT] [--network-idle] [--tab TAB] [--timeout-ms TIMEOUT_MS]`
- MCP tool: `browser_wait`
- Protocol method: `page.wait`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `selector` | string | no | A CSS selector that must match an element. |
| `text` | string | no | A text the page must show. |
| `script` | string | no | An expression or a function that must return a true value. |
| `network_idle` | boolean | no | Wait until the page has loaded and no request has been under way for half a second. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `timeout_ms` | integer, 1 to 300000 | no | How long to wait, in milliseconds. The default is 30000. |

### Page snapshot

Describe the page as a tree of headings, text, links and form fields. Elements that can be used carry a reference such as [ref=e12] for `click`, `fill`, `select-option` and `press`.

- Command line: `bitter-cli agent snapshot [--tab TAB] [--max-chars MAX_CHARS] [--offset OFFSET]`
- MCP tool: `browser_snapshot`
- Protocol method: `page.snapshot`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `max_chars` | integer, 1 to 2000000 | no | The most characters to return. The default is 100000. |
| `offset` | integer, 0 to 100000000 | no | Where to go on from in a long page: the next_offset of the answer before. |

### Extract values

Read named values from the page into the shape of a JSON schema. A property says where its value is with `selector` (CSS) and, for something other than the text, `attribute`; an array takes one item per element its `selector` matches, and its items look inside that element. Without a selector, a property is looked for by name in the page's structured data, `itemprop` attributes and meta tags. Values are converted to the schema's types; what is not found is null.

- Command line: `bitter-cli agent extract SCHEMA [--tab TAB]`
- MCP tool: `browser_extract`
- Protocol method: `page.extract`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `schema` | object | yes | The JSON schema, as text: an object with `properties`. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Read the page

Return the page's content as Markdown, plain text or HTML.

- Command line: `bitter-cli agent read [--format FORMAT] [--main] [--tab TAB] [--max-chars MAX_CHARS] [--offset OFFSET]`
- MCP tool: `browser_read`
- Protocol method: `page.read`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `format` | one of markdown, text, html | no | markdown (the default), text or html. |
| `main` | boolean | no | Only the main content: without navigation, sidebars, banners and footers. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `max_chars` | integer, 1 to 2000000 | no | The most characters to return. The default is 100000. |
| `offset` | integer, 0 to 100000000 | no | Where to go on from in a long page: the next_offset of the answer before. |

### Screenshot

Take a picture of the page, of the whole document or of one element.

- Command line: `bitter-cli agent screenshot [--full-page] [--target TARGET] [--format FORMAT] [--quality QUALITY] [--tab TAB]`
- MCP tool: `browser_screenshot`
- Protocol method: `page.screenshot`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `full_page` | boolean | no | The whole page instead of the part on screen. |
| `target` | string | no | Only this element: a reference, a selector or a place. |
| `format` | one of png, jpeg, webp | no | png (the default), jpeg or webp. |
| `quality` | integer, 1 to 100 | no | From 1 to 100, for jpeg and webp. The default is 85. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Save as PDF

Print the page to a PDF file.

- Command line: `bitter-cli agent pdf [--tab TAB]`
- MCP tool: `browser_pdf`
- Protocol method: `page.pdf`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Console messages

List what the page wrote to its console and the errors its scripts did not catch, since the tab came under automation.

- Command line: `bitter-cli agent console [--clear] [--tab TAB]`
- MCP tool: `browser_console`
- Protocol method: `page.console`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `clear` | boolean | no | Forget the entries after listing them. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Network requests

List the requests the tab made, with their number, method, status, type, size and time. The number names a request for `body`.

- Command line: `bitter-cli agent network [--headers] [--values] [--bodies] [--timing] [--clear] [--tab TAB]`
- MCP tool: `browser_network`
- Protocol method: `page.network`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `headers` | boolean | no | Include the request and response headers, without the values of those that sign the person in (Cookie, Authorization and the like). |
| `bodies` | boolean | no | Include what the page sent with its own requests (fetch, XMLHttpRequest, beacons and forms), up to 65536 characters each. Passwords of forms are left out. |
| `timing` | boolean | no | Include the time each request spent waiting for a name, a connection, the first byte and the rest, as the page measured it. |
| `clear` | boolean | no | Forget the entries after listing them. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Response body

Return the body of one response of the network list.

- Command line: `bitter-cli agent body ID [--tab TAB]`
- MCP tool: `browser_body`
- Protocol method: `page.body`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `id` | integer, 0 to 18446744073709551615 | yes | The number of the request, from `network`. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Page performance

Measure how the page loaded: time to first byte, first and largest contentful paint, cumulative layout shift with the elements that moved, long tasks, interaction to next paint, load time, and the slowest and largest requests. With --reload, load the page again first for a clean measurement.

- Command line: `bitter-cli agent perf [--reload] [--record RECORD] [--tab TAB] [--timeout-ms TIMEOUT_MS]`
- MCP tool: `browser_perf`
- Protocol method: `page.performance`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `reload` | boolean | no | Load the page again before measuring. |
| `record` | one of start, stop | no | start records what the page does from now on; stop ends the recording and reports it: the pauses of the page's thread, the requests and the nodes added while it ran. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `timeout_ms` | integer, 1 to 300000 | no | How long to wait, in milliseconds. The default is 30000. |

### Memory use

Report the memory of the browser and its web and network processes, and how many tabs are open and loaded.

- Command line: `bitter-cli agent memory`
- MCP tool: `browser_memory`
- Protocol method: `browser.memory`

It takes no parameters.

### Accessibility audit

Check the page for common accessibility problems: images and controls without a name, a missing language or title, repeated ids and skipped heading levels. Each problem names an element reference.

- Command line: `bitter-cli agent audit [--tab TAB]`
- MCP tool: `browser_audit`
- Protocol method: `page.audit`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Record a video

Record a video of a tab: `start` begins, and `stop` returns it as a WebM file (VP8), with what the page showed a number of times a second. On the command line, `stop` saves it (-o FILE, bitter-video.webm by default).

- Command line: `bitter-cli agent video ACTION [--fps FPS] [--tab TAB]`
- MCP tool: `browser_video`
- Protocol method: `page.video`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `action` | one of start, stop | yes | start or stop. |
| `fps` | integer, 1 to 30 | no | Pictures a second, from 1 to 30. The default is 10. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Record a trace

Record the session: `start` begins, and `stop` returns every call made since, with its result and a picture of the page after it.

- Command line: `bitter-cli agent trace ACTION`
- MCP tool: `browser_trace`
- Protocol method: `browser.trace`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `action` | one of start, stop | yes | start or stop. |

## Group `navigate`

### Open a tab

Open an address in a new tab and wait until it has loaded.

- Command line: `bitter-cli agent open URL [--background] [--workspace WORKSPACE] [--timeout-ms TIMEOUT_MS]`
- MCP tool: `browser_open`
- Protocol method: `tabs.open`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `url` | string | yes | The address, starting with https:// or http://. |
| `background` | boolean | no | Keep the tab on screen where it is. |
| `workspace` | one of main, second, third, fourth, fifth | no | The workspace: main, second, third, fourth or fifth. Without it, the one on screen. |
| `timeout_ms` | integer, 1 to 300000 | no | How long to wait, in milliseconds. The default is 30000. |

### Select a tab

Put a tab on screen.

- Command line: `bitter-cli agent select TAB`
- MCP tool: `browser_select`
- Protocol method: `tabs.select`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | yes | The id of the tab, from `tabs`. |

### Close a tab

Close a tab.

- Command line: `bitter-cli agent close TAB`
- MCP tool: `browser_close`
- Protocol method: `tabs.close`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | yes | The id of the tab, from `tabs`. |

### Go to an address

Load an address in a tab and wait until it has loaded.

- Command line: `bitter-cli agent goto URL [--tab TAB] [--timeout-ms TIMEOUT_MS]`
- MCP tool: `browser_goto`
- Protocol method: `page.navigate`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `url` | string | yes | The address, starting with https:// or http://. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `timeout_ms` | integer, 1 to 300000 | no | How long to wait, in milliseconds. The default is 30000. |

### Go back

Go back one page in the tab's history.

- Command line: `bitter-cli agent back [--tab TAB] [--timeout-ms TIMEOUT_MS]`
- MCP tool: `browser_back`
- Protocol method: `page.back`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `timeout_ms` | integer, 1 to 300000 | no | How long to wait, in milliseconds. The default is 30000. |

### Go forward

Go forward one page in the tab's history.

- Command line: `bitter-cli agent forward [--tab TAB] [--timeout-ms TIMEOUT_MS]`
- MCP tool: `browser_forward`
- Protocol method: `page.forward`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `timeout_ms` | integer, 1 to 300000 | no | How long to wait, in milliseconds. The default is 30000. |

### Reload

Load the page again.

- Command line: `bitter-cli agent reload [--tab TAB] [--timeout-ms TIMEOUT_MS]`
- MCP tool: `browser_reload`
- Protocol method: `page.reload`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `timeout_ms` | integer, 1 to 300000 | no | How long to wait, in milliseconds. The default is 30000. |

### Stop loading

Stop the load of a page.

- Command line: `bitter-cli agent stop-loading [--tab TAB]`
- MCP tool: `browser_stop_loading`
- Protocol method: `page.stop`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Show a workspace

Show a workspace. Without a name, say which one is on screen and how many tabs each has.

- Command line: `bitter-cli agent workspace [WORKSPACE]`
- MCP tool: `browser_workspace`
- Protocol method: `browser.workspace`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `workspace` | one of main, second, third, fourth, fifth | no | main, second, third, fourth or fifth. |

### Emulate a device

Set what pages see of the device: the size of the page area, the user agent, the color scheme, the pixel ratio, touch, reduced motion, the place and the languages. Without options, report the current ones.

- Command line: `bitter-cli agent emulate [--width WIDTH] [--height HEIGHT] [--user-agent USER_AGENT] [--color-scheme COLOR_SCHEME] [--scale SCALE] [--touch TOUCH] [--reduced-motion REDUCED_MOTION] [--geolocation GEOLOCATION] [--languages LANGUAGES]`
- MCP tool: `browser_emulate`
- Protocol method: `browser.emulate`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `width` | integer, 1 to 8192 | no | The width of the page area in pixels. |
| `height` | integer, 1 to 8192 | no | The height of the page area in pixels. |
| `user_agent` | string | no | The user agent to send. An empty text restores the browser's own. |
| `color_scheme` | one of light, dark, system | no | light, dark or system. |
| `scale` | string | no | The device pixel ratio pages are told, from 0.5 to 4. |
| `touch` | boolean | no | on to tell pages the device has a touch screen, off to stop. |
| `reduced_motion` | boolean | no | on to tell pages the person prefers reduced motion, off to stop. |
| `geolocation` | string | no | The place pages are told the device is at, as latitude,longitude, or off. |
| `languages` | string | no | The languages pages are told the person prefers, such as pt-BR,en. |

## Group `input`

### Click

Click an element.

- Command line: `bitter-cli agent click TARGET [--double] [--tab TAB]`
- MCP tool: `browser_click`
- Protocol method: `page.click`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `target` | string | yes | The element: a reference from the last snapshot, such as e12, a CSS selector, text=NAME for the link, button or field of that name, or a place as x,y. |
| `double` | boolean | no | Click twice, as a double click. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Fill a field

Replace the text of an input, a text area or an editable element.

- Command line: `bitter-cli agent fill TARGET VALUE [--tab TAB]`
- MCP tool: `browser_fill`
- Protocol method: `page.fill`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `target` | string | yes | The element: a reference from the last snapshot, such as e12, a CSS selector, text=NAME for the link, button or field of that name, or a place as x,y. |
| `value` | string | yes | The new text. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Select an option

Choose an option of a drop-down list by its value or its label.

- Command line: `bitter-cli agent select-option TARGET VALUE [--tab TAB]`
- MCP tool: `browser_select_option`
- Protocol method: `page.select_option`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `target` | string | yes | The element: a reference from the last snapshot, such as e12, a CSS selector, text=NAME for the link, button or field of that name, or a place as x,y. |
| `value` | string | yes | The option's value or label. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Press a key

Press a key, such as Enter, Tab, Escape, ArrowDown or a character, on an element or on the element that has the focus.

- Command line: `bitter-cli agent press KEY [--target TARGET] [--tab TAB]`
- MCP tool: `browser_press`
- Protocol method: `page.press`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `key` | string | yes | The key's name, as in KeyboardEvent.key. |
| `target` | string | no | The element to press the key on. Without it, the element with the focus. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Type text

Type text key by key into an element, or where the focus is. Unlike `fill`, it keeps what the field holds and the page sees each key.

- Command line: `bitter-cli agent type TEXT [--target TARGET] [--tab TAB]`
- MCP tool: `browser_type`
- Protocol method: `page.type`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `text` | string | yes | The text to type. |
| `target` | string | no | The element to type into. Without it, the element with the focus. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Drag

Press the pointer on one element or place, move it to another and release it.

- Command line: `bitter-cli agent drag FROM TO [--tab TAB]`
- MCP tool: `browser_drag`
- Protocol method: `page.drag`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `from` | string | yes | Where the drag starts: a reference, a selector or x,y. |
| `to` | string | yes | Where it ends: a reference, a selector or x,y. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Fill a form

Fill several fields in one call. Give a target and its value for each field: text for a text field, an option for a list, true or false for a check box.

- Command line: `bitter-cli agent fill-form [FIELDS...] [--tab TAB]`
- MCP tool: `browser_fill_form`
- Protocol method: `page.fill_form`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `fields` | array of string or object | yes | Pairs: a target, then its value, for each field. MCP clients may also give objects: {"target": "#name", "value": "Ada"}. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Upload files

Give files to a file field. The files must be in the upload folder the browser was started with.

- Command line: `bitter-cli agent upload TARGET [FILES...] [--tab TAB]`
- MCP tool: `browser_upload`
- Protocol method: `page.upload`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `target` | string | yes | The element: a reference from the last snapshot, such as e12, a CSS selector, text=NAME for the link, button or field of that name, or a place as x,y. |
| `files` | array of string | yes | Paths of files in the upload folder. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Hover

Move the pointer over an element, as far as the page's scripts can tell.

- Command line: `bitter-cli agent hover TARGET [--tab TAB]`
- MCP tool: `browser_hover`
- Protocol method: `page.hover`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `target` | string | yes | The element: a reference from the last snapshot, such as e12, a CSS selector, text=NAME for the link, button or field of that name, or a place as x,y. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Scroll

Bring an element into view, or scroll the page (or the element) by a number of pixels.

- Command line: `bitter-cli agent scroll [--target TARGET] [--dx DX] [--dy DY] [--tab TAB]`
- MCP tool: `browser_scroll`
- Protocol method: `page.scroll`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `target` | string | no | The element to bring into view, or to scroll when --dx or --dy is given. |
| `dx` | integer, -1000000 to 1000000 | no | Pixels to the right; negative to the left. |
| `dy` | integer, -1000000 to 1000000 | no | Pixels down; negative up. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |

### Site permissions

List what sites asked permission for (location, camera, microphone, notifications, clipboard, screen) and how they were answered. With --allow or --deny, set how the next requests are answered; requests are denied unless allowed. With --hold on, the next requests wait for you: answer the oldest with --answer allow or deny. Allowing needs the grant `permissions`.

- Command line: `bitter-cli agent permissions [--allow ALLOW] [--deny DENY] [--hold HOLD] [--answer ANSWER] [--clear]`
- MCP tool: `browser_permissions`
- Protocol method: `browser.permissions`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `allow` | string | no | Permissions to allow, separated by commas, or all. |
| `deny` | string | no | Permissions to deny again, separated by commas, or all. |
| `hold` | boolean | no | on: the next requests wait for --answer (60 seconds at most, then the rule answers); off: the rule answers them at once. |
| `answer` | one of allow, deny | no | Answer the request that waits longest: allow or deny. |
| `clear` | boolean | no | Forget the entries after listing them. |

### Page dialogs

List the alert, confirm and prompt dialogs pages opened and how they were answered. With --accept or --dismiss, set how the next ones are answered; without a choice they are dismissed. With --hold on, the next ones wait for you instead: answer the oldest with --answer accept or dismiss.

- Command line: `bitter-cli agent dialogs [--accept] [--hold HOLD] [--answer ANSWER] [--dismiss] [--text TEXT] [--clear]`
- MCP tool: `browser_dialogs`
- Protocol method: `browser.dialogs`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `accept` | boolean | no | Answer the next dialogs with OK. |
| `hold` | boolean | no | on: the next dialogs wait for --answer (60 seconds at most, then the rule answers); off: the rule answers them at once. |
| `answer` | one of accept, dismiss | no | Answer the dialog that waits longest: accept or dismiss. --text is what an accepted prompt gets. |
| `text` | string | no | What to type in a prompt that is accepted. |
| `clear` | boolean | no | Forget the entries after listing them. |

## Group `script`

### Run a script

Run JavaScript in the page and return its value as JSON. The script is an expression or a function, which may be async.

- Command line: `bitter-cli agent eval SCRIPT [--isolated] [--tab TAB] [--timeout-ms TIMEOUT_MS]`
- MCP tool: `browser_eval`
- Protocol method: `page.evaluate`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `script` | string | yes | An expression such as `document.title`, or a function such as `() => location.href`. |
| `isolated` | boolean | no | Run apart from the page's own scripts: the document is shared, the JavaScript objects are not. |
| `tab` | string | no | The id of the tab, from `tabs`. Without it, the tab on screen. |
| `timeout_ms` | integer, 1 to 300000 | no | How long to wait, in milliseconds. The default is 30000. |

## Group `network`

### Block requests

Do not make requests whose address matches one of the patterns (`*` stands for any text). The list replaces the one before; without a pattern nothing is blocked any more.

- Command line: `bitter-cli agent block [PATTERNS...]`
- MCP tool: `browser_block`
- Protocol method: `network.block`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `patterns` | array of string | no | Address patterns such as *.png or https://ads.example/*. |

### Offline mode

Cut pages off from the network, or connect them again.

- Command line: `bitter-cli agent offline on|off`
- MCP tool: `browser_offline`
- Protocol method: `network.offline`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `offline` | boolean | yes | on to cut the network off, off to connect it again. |

### Mock responses

Answer the page's own requests (fetch and XMLHttpRequest) that match a pattern with a made-up response, without asking the network. Without a pattern, list the rules.

- Command line: `bitter-cli agent mock [PATTERN] [--status STATUS] [--content-type CONTENT_TYPE] [--body BODY] [--clear]`
- MCP tool: `browser_mock`
- Protocol method: `network.mock`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `pattern` | string | no | The address pattern, such as */api/user. |
| `status` | integer, 1 to 599 | no | The HTTP status. The default is 200. |
| `content_type` | string | no | The Content-Type. The default is application/json. |
| `body` | string | no | The body of the response. |
| `clear` | boolean | no | Remove every rule. |

### Redirect requests

Send the requests that match a pattern to another address instead: a local copy of a script, a test server in place of the real one. Without a pattern, list the rules.

- Command line: `bitter-cli agent redirect [PATTERN] [TO] [--clear]`
- MCP tool: `browser_redirect`
- Protocol method: `network.redirect`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `pattern` | string | no | The address pattern, such as https://cdn.example/app.js. |
| `to` | string | no | The web address to ask instead. |
| `clear` | boolean | no | Remove every rule. |

### Rewrite requests

Change the method or the body of the page's own requests to the addresses that match a pattern: fetch, XMLHttpRequest, beacons and form submissions. Fields given as name=value are set in a JSON, URL-encoded or form body; name=null removes one. Without a pattern, list the rules.

- Command line: `bitter-cli agent rewrite [PATTERN] [SET...] [--method METHOD] [--body BODY] [--clear]`
- MCP tool: `browser_rewrite`
- Protocol method: `network.rewrite`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `pattern` | string | no | The address pattern, such as https://shop.example/api/*. |
| `set` | array of string | no | Fields to set in the body, as name=value. The value is read as JSON when it is JSON (3, true, null, ["a"]), otherwise as text. |
| `method` | string | no | The method to send instead, such as PUT. A form is sent as GET or POST only. |
| `body` | string | no | The body to send instead, in place of the page's. |
| `clear` | boolean | no | Remove every rule. |

### Extra request headers

Add headers to the navigations you start and to the page's fetch and XMLHttpRequest calls. The list replaces the one before; without a header, list them.

- Command line: `bitter-cli agent headers [HEADERS...] [--clear]`
- MCP tool: `browser_headers`
- Protocol method: `network.headers`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `headers` | array of string | no | Headers written as 'Name: value'. |
| `clear` | boolean | no | Remove every extra header. |

### Throttle the network

Slow the network down: a delay for each connection and a limit on the speed. Without options, the network is as fast as it is.

- Command line: `bitter-cli agent throttle [--latency-ms LATENCY_MS] [--kbps KBPS]`
- MCP tool: `browser_throttle`
- Protocol method: `network.throttle`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `latency_ms` | integer, 0 to 60000 | no | Milliseconds each connection waits before it starts. |
| `kbps` | integer, 0 to 1000000 | no | The speed limit in kilobits per second. |

### List cookies

List the cookies of the automation profile, or those sent to one address, without their values: a value often signs the person in.

- Command line: `bitter-cli agent cookies [--url URL] [--values]`
- MCP tool: `browser_cookies`
- Protocol method: `cookies.list`
- The result holds text of the web page. The MCP server marks it as data.

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `url` | string | no | Only the cookies sent to this address. |

### Set a cookie

Store a cookie for the site of an address.

- Command line: `bitter-cli agent set-cookie URL NAME [VALUE] [--path PATH] [--secure] [--http-only] [--max-age MAX_AGE]`
- MCP tool: `browser_set_cookie`
- Protocol method: `cookies.set`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `url` | string | yes | The address, starting with https:// or http://. |
| `name` | string | yes | The cookie's name. |
| `value` | string | no | The cookie's value. |
| `path` | string | no | The path. The default is /. |
| `secure` | boolean | no | Send it over HTTPS only. |
| `http_only` | boolean | no | Hide it from the page's scripts. |
| `max_age` | integer, 0 to 34560000 | no | Seconds to live. Without it, until the browser closes. |

### Delete a cookie

Delete the cookies with a name, everywhere or for one address.

- Command line: `bitter-cli agent delete-cookie NAME [--url URL]`
- MCP tool: `browser_delete_cookie`
- Protocol method: `cookies.delete`

| Parameter | Type | Required | What it is |
| --- | --- | --- | --- |
| `name` | string | yes | The cookie's name. |
| `url` | string | no | Only the cookies sent to this address. |

### Clear cookies

Delete every cookie of the automation profile.

- Command line: `bitter-cli agent clear-cookies`
- MCP tool: `browser_clear_cookies`
- Protocol method: `cookies.clear`

It takes no parameters.
