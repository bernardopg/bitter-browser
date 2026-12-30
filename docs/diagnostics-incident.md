# Diagnostics and incident response basics (draft)

> **State: draft until OPS-04.** It stays a draft until the diagnostics
> bundle (OPS-04.1), the rollback steps (OPS-04.2) and the owner's answer
> on who handles reports and how fast (OPS-04.3) are done; OPS-04.3
> removes "(draft)" from the title. OPS-04 depends on SEC-08.

This document is an initial draft for OPS-04. It describes practical,
privacy-preserving diagnostics and incident handling expectations grounded in
current repository behavior. It is not a completed support, SRE, or security
incident program.

## Diagnostics

Close existing windows before capture so the new process receives the
logging setting. Use a disposable profile and synthetic page if possible.
In a POSIX shell, run the following commands together. Reproduce the
problem, close the browser and review the two files before sharing any
excerpts. Standard error stays on the terminal.

```sh
(
  set -eu
  umask 077
  report=$(mktemp -d)
  printf 'Private report directory %s\n' "$report"
  RUST_LOG=off bitter-ui --debug-info > "$report/versions.txt"
  RUST_LOG=bitter_ui=debug bitter-ui > "$report/browser-debug.log"
)
```

For Flatpak, replace each `bitter-ui` command with
`flatpak run br.com.bebitterbebetter.browser.Bitter`. Include the four
versions and only relevant, reviewed browser events in the bug form.
Include the selected level. If you cannot reproduce it safely, omit the
log. Delete the report directory after use. See the [logging policy](security-logging.md).

- Reproducible bug reports should include: Bitter version, package/build type,
  OS/distribution, display server/compositor, WebKitGTK version where relevant,
  steps to reproduce, expected result, actual result, and whether the issue
  reproduces in a clean profile.
- Diagnostics should be privacy-preserving by default. Do not ask users to
  share passwords, cookies, session data, or unrelated browsing history.
- Logs, screenshots, and recordings may contain sensitive site content; users
  should redact them before sharing.
- If future automated diagnostics are added, they must have explicit scope,
  redaction, retention, and user consent/documentation.

### Clipped controls on X11

If the workspace numbers or bottom of the page disappear, compare a
restored window with a maximized one. Close Bitter between runs and
compare `GSK_RENDERER=cairo bitter-ui` with `GSK_RENDERER=gl bitter-ui`
at the same size. Record the GTK version, display backend, GPU and driver.

For local X11 on NVIDIA 390, Bitter defaults to Cairo when Linux reports
the NVIDIA card as the boot display. An explicit `GSK_RENDERER` takes
precedence. The check skips Wayland sessions and leaves GTK's default
in place if the driver or boot display is unavailable, including in
restricted sandboxes. This setting affects GTK drawing. WebKit keeps its
own graphics settings and sandbox.

## Crash and failure handling

- The browser has recovery pages for some navigation/certificate/process
  failures and reports some storage failures through UI messages.
- There is no centralized crash-report collection or incident dashboard.
- Bug triage should distinguish product bugs, packaging/environment issues,
  WebKitGTK/runtime issues, and security-sensitive reports.

## Incident response basics

- Security vulnerabilities should follow `SECURITY.md` private reporting
  channels; do not open public issues for suspected vulnerabilities.
- Maintainers should record: report source, affected versions, reproduction,
  severity assessment, mitigation, fix, release, and user communication.
- A security fix release should include versioned notes, checksums/SBOM/
  provenance where applicable, and a clear rollback/upgrade path.
- Post-incident follow-up should capture regression tests or documentation
  updates needed to prevent recurrence.

## Current gaps

- No defined maintainer ownership/rotation for triage or incidents.
- No documented support SLA or severity/response targets.
- No tested rollback drill or incident tabletop exercise is recorded.
