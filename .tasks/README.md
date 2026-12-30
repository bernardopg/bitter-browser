# Bitter Browser work index

See [open tasks](../TASKS.md) for acceptance and current status,
[the sprint plan](../SPRINTS.md) for scheduling, [completed tasks](../docs/completed-tasks.md)
for closed work, [regressions](../BUGS.md) for causes and checks, and
[the backlog](../BACKLOG.md) for unscheduled work.

## Display regression on 2026-12-29

UI-08 · [Restored windows on NVIDIA 390](../BUGS.md#ui-08--restored-windows-clipped-on-nvidia-390).
Compare full desktop captures before and after restoring the browser.
The driver and session selection test is in
[`renderer.rs`](../crates/bitter-ui/src/renderer.rs).

## Release regression on 2026-12-29

DEV-04.6 · [Hidden Network panel](../BUGS.md#dev-046--hidden-network-panel-retained-cleared-requests).
Both `clearing_browsing_data_empties_the_open_panels` and
`details_show_headers_parameters_bodies_and_timing` reproduced stale
data before the fixes and passed with the fixes on X11 and Wayland.

## Local verification on 2026-12-28

The two user reports are separate from the ten items below.
[#247](https://github.com/bernardopg/bitter-browser/issues/247) covers
JavaScriptCore startup defaults on older CPUs.
[#248](https://github.com/bernardopg/bitter-browser/issues/248) covers
the two first-run protection choices and the password length hint.
[BUGS.md](../BUGS.md) records the reproduction and hardware limits.

| Task | What to verify | Evidence |
| --- | --- | --- |
| SEC-08.1 | No session secrets or client labels in browser traces and the automation record | [Log audit](../docs/security-logging.md#review-rules), verbose loopback session |
| SEC-09.3 | Renaming a referenced test fails the suite | [Threat table](../docs/threat-model.md#boundaries), [inventory check](../scripts/check-threat-model.py) |
| OPS-04.1 | Collect four version lines and reviewed diagnostics | [Bug form](../.github/ISSUE_TEMPLATE/bug.yml), [capture procedure](../docs/diagnostics-incident.md#diagnostics) |
| SEC-05.1 | Cover camera, microphone and screen sharing across packages and displays | [Owner checklist](../docs/device-checklist.md), blank in the release template |
| DEV-16.2 | Inspect caches and workers, refresh and clear only the selected site | [Storage guide](../docs/developer-tools.md#inspect-offline-data), two-origin GTK regression |
| UI-07.1 | Exercise local playback, seek, fullscreen, clipboard, WebSocket, sign-in, storage and workers | [Compatibility matrix](../docs/web-compatibility.md), [fixtures](../scripts/fixtures/README.md) |
| UI-07.2 | Probe 19 web APIs and list engine gaps | [WebKitGTK 2.54.6 results](../docs/web-compatibility.md#api-availability) |
| DEV-17.2 | Separate CPU samples, heap data and frame callback timing | [Profiler guide](../docs/developer-tools.md#what-the-profiler-measures), isolated engine test |
| DIST-09 | Install the certificate bundle without recommended packages | [Debian package](../packaging/debian/build-deb.sh), [install check](../packaging/linux/test-install.sh) |
| DIST-10 | Fetch locked dependencies before switching Cargo offline | [Native build](../packaging/linux/build-stage.sh), [RPM spec](../packaging/rpm/bitter-browser.spec) |

## Reproduce locally

Use the [headless session precautions](../AGENTS.md#display-tests-headless-session).
Run the builds and smoke tests in sequence so Cargo cannot replace a
launcher while the smoke test starts it.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked
cargo audit
GTK_A11Y=none GDK_BACKEND=x11 GSK_RENDERER=cairo scripts/run-tests.sh
GTK_A11Y=none GSK_RENDERER=cairo scripts/run-tests.sh --wayland
cargo build --locked -p bitter-ui -p bitter-cli
scripts/headless-session.sh --screen 1440x1000x24 -- timeout 300s python3 scripts/daily-smoke.py target/debug/bitter-ui --launcher target/debug/bitter-cli
scripts/headless-session.sh --wayland --screen 1440x1000x24 -- timeout 300s python3 scripts/daily-smoke.py target/debug/bitter-ui
GTK_A11Y=none GDK_BACKEND=x11 GSK_RENDERER=cairo scripts/run-tests.sh --coverage lcov.info
scripts/devtools-engine-check.sh --coverage lcov.info
python3 scripts/check-coverage.py lcov.info
```

The local coverage check measured 92.63% of workspace lines. The nominal
floor is 92.7% and the configured tolerance is one percentage point.
The agent and core crates also used that tolerance (97.68% and 98.82%).
No floor was lowered. The sandbox probe reported every layer present.
The local website build produced 17 guides including the logging policy
and preserved the source `.htaccess`. SEC-08.2 still requires publication.

The device checklist is preparation for the owner. No physical device,
real account or physical Phenom II result is implied by these tests.

The X11 and Wayland suites each listed 694 tests. Each run passed 688,
failed none and ignored six. The isolated engine test ran separately.
The X11 smoke test exercised the launcher and automation. The Wayland
smoke test reported 11 skipped steps that need X11 or window management.
An initial Wayland smoke run overlapped with a launcher rebuild and
failed with `ETXTBSY`. A separate run passed. The last X11 run logged
a client disconnect in the disposable proxy while sending its reply.
The environment, GNOME, KDE and private-tab proxy assertions passed.

The Debian and Fedora builds tested the packaging changes on x86-64
using local development snapshots before the final toolbar adjustment,
with Cargo release optimization level 1 and Rust LTO disabled. These are
package checks, not release artifacts. Debian passed the minimal install
and removal test. Fedora passed the desktop, metadata and version checks.
The RPM linter reported zero errors and one warning. See [the distribution
backlog](../BACKLOG.md#distribution) for the build warnings and the
`field-offset` advisory check.
