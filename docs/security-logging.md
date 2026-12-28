# Security, logging and telemetry

Bitter Browser has no product analytics or automatic crash reporting.
It sends no logs to the project. Browsing, filter updates and requests
you make through automation still use the network.

## Browser diagnostics

Run `RUST_LOG=bitter_ui=debug bitter-ui` in a terminal. The browser accepts
a single level, with or without the `bitter_ui=` prefix. The default is
`info`. Each level includes the ones above it in this table.

| Level | Browser events |
| --- | --- |
| error | Startup, persistence and filtering failures |
| warn | Failed operations, policy refusals, unavailable features |
| info | Lifecycle, aggregate counts, completed actions and parsed automation method names |
| debug | Startup timings, filter preparation and idle tab events |
| trace | All browser events. There are currently no additional trace-only events. |

Use `off` to disable browser traces. They go to standard output, with
no file or expiry managed by the browser. A terminal, journal, launcher
or redirected file can keep them under its own retention rules.
The subscriber excludes dependency targets. GTK, WebKit, drivers and the
sandbox can write their own diagnostics directly to standard error.
Command errors, requested CLI output, developer tools and explicit
exports can contain private data. Review every attachment before sharing.
Never attach an entire terminal session, profile, token file or crash dump.

## Automation record

The [control directory](agents.md) holds an owner-only `agent-audit.log`.
Each row contains Unix seconds, a local connection number (zero for
context cleanup), a method and an outcome. Connection numbers restart
with the server. A refused client cannot write a chosen name there.
The next entry after 4 MiB rotates the file to `agent-audit.log.1`,
replacing the previous copy. Stopping the browser leaves the record.
Runtime directories normally disappear at logout. In a persistent control
directory, remove old logs yourself with the browser stopped.

## Review rules

Never log URLs, titles, typed text, headers, cookies, local paths,
client labels, credentials, profile keys, parameters, results or raw
errors. Use fixed event names, counts and durations. Show actionable
profile errors in the local dialog. See [profile protection](profile.md)
for key storage. Diagnostic logs from older releases can contain paths
and names. Updating leaves those files untouched.

The 2026-12-28 audit covered browser tracing sites, startup and command
errors, the launcher, test-only output and automation records. The
`agent_automation` scenario of `scripts/daily-smoke.py` runs a real
loopback session at trace level. It checks the captured streams and audit
record for private markers. The test
`what_clients_do_is_recorded_without_what_they_send` covers accepted and
refused clients, the file mode and the fields of each line.
