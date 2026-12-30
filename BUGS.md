# Browser regressions

## UI-08 · Restored windows clipped on NVIDIA 390

On 2026-12-29 a GeForce GTX 460 with driver 390.157, GTK 4.24.2
and Xfce on X11 cut the top of the workspace numbers and the bottom
of the page in Bitter 0.9.7. The profile avatar lost its background.
The bands persisted in a smaller window clear of the desktop panels,
without the custom theme and with GTK GPU optimizations disabled.
Maximizing removed the edge bands. Square corners alone left the
avatar incomplete. Cairo drew all three areas correctly.

To reproduce on this hardware, run `GSK_RENDERER=gl bitter-ui` on a
1366×768 display. Compare a restored 1060×608 content area before
and after maximizing. Close the browser and repeat with the renderer
unset. Check all five workspace numbers, the avatar and the page
down to its bottom edge. See [renderer selection](docs/diagnostics-incident.md#clipped-controls-on-x11).

On 2026-12-29 the original package showed 0 of 600 light pixels in a
100×6 sample near the bottom of the new tab page. With the patched
package the same area showed 600 of 600 after restoring, exiting
fullscreen and reopening. All five numbers and the blue avatar were
visible again. The final run left both `GDK_BACKEND` and `GSK_RENDERER`
unset at launch. The WebKit process still reported seccomp mode 2.

## [#247](https://github.com/bernardopg/bitter-browser/issues/247) · SIGILL on older x86-64

WebKitGTK 2.54.6 can run SSE4.1 rounding instructions in optimized
clamped-array stores and WebAssembly on a Phenom II. At single-threaded
startup set each missing JavaScriptCore option independently. Keep explicit
values, including empty ones. Only an automatic WebAssembly change triggers
the first interactive window's notice. Other processors keep engine defaults.

2026-12-28 · The startup helper under QEMU's Phenom CPU reported both zeros,
preserved an explicit DFG value and returned the notice only once. Native
x86-64 with SSE4.1 kept both options unset. The daily smoke scenario exercises
three million clamped stores. Physical Phenom hardware remains unverified.

## [#248](https://github.com/bernardopg/bitter-browser/issues/248) · First-run protection

With no keyring the password form hid the key-file choice below the
scroll boundary. The two actions now live in the fixed bottom bar. The
length hint uses the existing English and Brazilian Portuguese catalog entry.
The button counts Unicode characters, and Enter checks the same minimum.

2026-12-28 · The regression failed on the original enabled button and
passed at 1366×768 with the change. The GTK test also checks the position
of both actions after an error, a mismatched confirmation and each choice.

## SEC-08.1 · Private information in diagnostic output

On 2026-12-29 the Flatpak smoke test failed to parse the profile list.
With `RUST_LOG=trace`, `bitter-ui --inspect-profile profiles` wrote a
startup event before its JSON. The Flatpak harness shared the verbose
environment between the browser and inspector. The native harness had
used separate environments, hiding the failure. Browser diagnostics now
go to stderr. Both harnesses request trace output during inspection and
parse the complete stdout as JSON.

Before 2026-12-28, the automation audit accepted user-supplied names even
on failed authentication. Trace messages included control, filter, export
and temporary profile paths, along with arbitrary error text. Session-local
connection numbers now replace names. Browser traces use fixed descriptions
for failures. The daily smoke scenario checks both streams and the audit
file with synthetic data. Prior logs are unchanged.

## DIST-09 · Missing HTTPS trust store on minimal Debian installations

The original package could be installed without a certificate bundle.
APT then failed to verify the update repository. The generated package
now declares `ca-certificates` and installation checks the nonempty bundle.
On 2026-12-28 a clean Debian 13 container installed the amd64 package
without recommendations with `ca-certificates 20250419+deb13u1`. The
uninstall check passed and preserved the disposable profile.

## Upload test shared a parent directory with other applications

On 2026-12-28 the upload regression expected a missing file one level
above its temporary directory. A file with the same name already existed
there, so the browser correctly reported a forbidden path. The test now
owns both directories and exercises both cases in
`typing_dragging_forms_and_uploads_work_by_script`. Browser behavior is
unchanged.

## UI-07.1 · Cold media startup delayed the compatibility page

On 2026-12-29 the page rendered but never sent its ready event within
20 seconds on a busy machine. Deferring only preload still blocked the
load event. Assigning both sources on Play isolated the delay to the
first seek, while GStreamer scanned plugins in the fresh profile.
The smoke test allows 60 seconds for that seek and still requires the
WebSocket echo, clipboard round trip, both seeks and fullscreen transitions.
The X11 smoke run passed all five checks.

## UI-07.1 · Clipboard smoke test missed the pasted value

On 2026-12-29 [X11 integration on #266](https://github.com/bernardopg/bitter-browser/actions/runs/52605135402/job/162781217524)
timed out waiting for the pasted text on WebKitGTK 2.52.6. The harness
sent the entire sequence without checking focus, selection or copy.
The log did not distinguish which step failed. The harness now waits for
each page event and for X11 clipboard ownership before pasting with XTest.
Only the expected fixture text or a mismatch marker reaches the server.
Six fresh-profile runs passed on WebKitGTK 2.54.6. Omitting Ctrl+C in a
negative control stopped at the copy check before the paste shortcut.

## DEV-04.6 · Hidden Network panel retained cleared requests

On 2026-12-29 [CI on #249](https://github.com/bernardopg/bitter-browser/actions/runs/52602657421/job/162772429830)
timed out waiting for an empty Network panel after clearing history.
The original scenario passed five times locally on `e4c61c5`. The CI
trace did not establish whether the panel was visible.

Switching to Console before clearing history reproduced stale Network
rows deterministically. The recorder was empty, but the 300 ms refresh
only ran while Network was visible. A second regression exposed retained
response text when the details pane was closed. The dock now refreshes
Network immediately on clear, discards hidden response data and rejects
late callbacks for the previous selection. The two enhanced tests failed
before their respective fixes and passed on both X11 and Wayland.

## SEC-08.1 · A busy Agent profile lost its retry signal

On 2026-12-29 [X11 integration](https://github.com/bernardopg/bitter-browser/actions/runs/52607320712/job/162788712967)
failed when a fresh Agent session started immediately after sign-in
transfer. The previous browser can still hold the profile lock while
shutting down. Redacting the startup error also removed the signal used
by the launcher's bounded retry.

Two headless browsers with separate control directories and one disposable
profile reproduced the missing signal. The second now emits the launcher's
fixed message for `ProfileError::InUse` without the profile path. Other
startup errors do not trigger a retry. The daily smoke test checks the
real failure, and the launcher test covers retry and timeout.
