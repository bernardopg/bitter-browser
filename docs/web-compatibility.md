# Web compatibility matrix

Record the candidate SHA, browser build, WebKitGTK version, installed package
and display backend before running this checklist. The first column names
the behavior users rely on. The automated column describes reproducible
loopback fixtures in [daily-smoke.py](../scripts/daily-smoke.py).

| Scenario | Automated evidence | Native release check |
| --- | --- | --- |
| Forms and redirects | Required field, form-encoded POST with spaces and an ampersand, then a 303 confirmation page recorded in history | Submit a form on a public test/preview service with synthetic values |
| Drop-down lists | A list the page colors shows the page's background and text; an unstyled list keeps the system look (`a_list_the_page_colors_is_drawn_in_its_colors`) | Open the filters of a dark site and pick an option |
| Authentication pop-ups | A related tab retains `window.opener`, posts a synthetic code and state to the expected origin and closes. The opener verifies both and saves the account in session storage | Open a sign-in or consent pop-up with a dedicated test account and complete the return flow |
| Uploads and downloads | Upload a local disposable file, save to a chosen destination and verify the recorded download | Repeat with the Flatpak portal and open the downloaded fixture |
| Notifications | Permission prompt, persistence after reload and page observation of the granted state | Grant, deny and revoke on a test origin, then confirm the site sees the changes |
| Clipboard | Native copy and paste between page fields on the private X display | Check paste prompts with disposable text |
| WebSocket | A loopback server verifies the masked client text and echoes it back | Confirm a live update without reloading |
| Storage | Local and session changes, reload and cross-site isolation in the Storage panel tests | Check a fresh profile and a private tab |
| Service workers | Register a worker, cache an asset and clear one of two sites in `cache_entries_and_workers_refresh_and_clear_only_for_this_site` | Reload after clearing offline data |
| Video and audio | Both elements play and seek past two seconds, then video enters and exits full screen on X11 | Play, seek and enter full screen in a public media sample. Record codecs and formats tested. |
| Video calls | Manual coverage only | Join a call in a disposable room and exercise camera/mic consent, mute and disconnect |

Record one result per package/display pair from the
[support contract](support.md). Include the fixture or public site and its
version or check date. Mark an unrun or unsupported scenario explicitly.
Keep personal browsing profiles, accounts and credentials out of release
evidence. Use the [issue reporting guidance](../CONTRIBUTING.md) to file a
reproducible result.

## API availability

Measured on 2026-12-28 on native Arch Linux, X11, WebKitGTK 2.54.6,
using a fresh automated profile at an HTTP loopback origin. The
`web_apis` object in the daily smoke output comes from
[the fixture](../scripts/fixtures/web-apis.html). This checks interface
presence and a 2D context. It does not grant device access or establish
that every method works.

| Result | Interfaces |
| --- | --- |
| Exposed | Cache Storage, IndexedDB, service workers, WebSocket, Clipboard, Media Source, WebAssembly, WebRTC, View Transitions, SharedWorker, WebCodecs, Canvas 2D |
| Absent | WebGPU, WebUSB, Web Serial, WebHID, Web Bluetooth, WebTransport, File System Access picker |

WebAssembly may be absent on x86-64 processors without SSE4.1 (#247).
Retest on the target package. Engine options and the origin can affect
the result.
