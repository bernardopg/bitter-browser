# Device permission checks for a release

Copy the table and steps into the release record. Only the owner fills in
the results. Use disposable profiles on two separate secure origins A and
B and a test call with a consenting peer or a local preview. Share a blank
test window. Never record the contents of a call or the names of devices.

| Package | Display | Camera | Microphone | Screen | Date, desktop, portal, version and issue |
| --- | --- | --- | --- | --- | --- |
| Native | Wayland | [ ] | [ ] | [ ] | |
| Native | X11 | [ ] | [ ] | [ ] | |
| Flatpak | Wayland | [ ] | [ ] | [ ] | |
| Flatpak | X11 | [ ] | [ ] | [ ] | |

Repeat each column independently in every row. Record pass, fail or
blocked and the step number. An absent portal or unavailable API is a
blocked result. Do not weaken the sandbox or grant extra Flatpak access.

1. Clear prior decisions. Request just one source on A. Verify the
   requesting origin and device type. Deny, check that no capture starts
   and check the result after reloading. Cancel the portal chooser too.
2. Reset the answer from the site panel. Allow the next request. Check
   the camera preview, microphone meter or selected test window and the
   desktop capture indicator. Confirm another origin B gets no access
   without its own prompt. Screen sharing must prompt on every request.
3. With a call active, disconnect the external camera or microphone.
   Check track termination or mute, indicator and call controls. For
   sharing, close the source and repeat using the portal's stop control.
   Verify the browser responds and never switches to another source
   without permission. Reconnect, explicitly request again and end the call.
4. Revoke on A through Preferences. Verify the next request prompts,
   including after restart. Repeat revocation from the address bar.
   Check B independently. Stop every stream and verify indicators turn off.
