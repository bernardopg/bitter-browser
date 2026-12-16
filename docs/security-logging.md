# Security, logging, and telemetry posture (draft)

> **State: draft until SEC-08.** It stays a draft until the log audit
> (SEC-08.1) and the written policy (SEC-08.2) are done; SEC-08.2 removes
> "(draft)" from the title. Until then it is not a policy, and the
> [task list](../TASKS.md) holds what is missing.

This document describes the current security/logging posture as implemented in
the codebase. It does not claim an independent security review, audit, or
production telemetry program.

## Telemetry

- No product telemetry, analytics, crash reporting service, or remote browsing
  data collection is implemented in the application code.
- The repository contains CI and release automation metadata, but no
  user-facing telemetry policy or opt-in/opt-out telemetry flow.
- Before adding any production telemetry, define a user-facing policy, data
  minimization, retention, access control, and explicit consent/expectations.

## Logging

- The GUI uses `tracing` and `tracing-subscriber` for runtime diagnostics.
- The CLI prints user-facing errors/help/version text to stdout/stderr.
- Logs are intended for operational/debug diagnostics, not as a data collection
  channel.

Download completion, destination validation, failure and launch diagnostics
emit fixed event messages. External address dispatch failures also use a fixed
message. The download UI still identifies the file and shows WebKit failure
details to the user. The loopback smoke test checks that completed filenames
are absent from the browser log.

## Sensitive data handling expectations

- Do not log credentials, passwords, form data, cookies, session tokens, or
  full browsing history.
- Avoid logging raw URLs when they may contain secrets; prefer origins, page
  classes, or redacted identifiers where practical.
- Treat download paths, file names, and site identifiers as potentially
  sensitive; include them only when needed for actionable diagnostics.
- Crash reports or future diagnostics bundles should be privacy-preserving and
  explicitly reviewed for browsing-data leakage before being enabled.

## Secrets

- No browser password manager or credential sync is implemented.
- The key of each profile is a secret the browser stores: in the Secret
  Service, derived from a password, or, by explicit choice, in a key file
  for the owner only ([Encryption](profile.md#encryption)). Keys never
  reach the log (`keys_round_trip_as_hex_and_never_print_their_value` in
  `crates/bitter-core/src/vault.rs`).
- Under automation, the control socket's token is a file for its owner
  only, and the browser's log of automation calls names each call without
  its parameters ([Automation](agents.md#safety-model)).

## Current gaps

- There is no formal log redaction/audit pass over all `tracing` call sites.
- There is no user-facing diagnostics bundle or crash-report policy.
- Security-sensitive logging expectations are not yet enforced by automated
  checks.
