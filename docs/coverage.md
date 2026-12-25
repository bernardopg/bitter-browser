# Coverage policy

This document says how automated test coverage is measured for Bitter
Browser, which floors a change must keep, and what the numbers do not prove.
It is the policy for TEST-04.

## What is measured

- Tool: `cargo llvm-cov`, line coverage.
- Scope: the workspace tests that CI runs, in the headless session
  plus the WebKit inspector test in a private network namespace. Run
  these commands in order so the second report includes both runs.

  ```sh
  export GTK_A11Y=none GDK_BACKEND=x11 GSK_RENDERER=cairo
  scripts/run-tests.sh --coverage lcov.info
  scripts/devtools-engine-check.sh --coverage lcov.info
  python3 scripts/check-coverage.py lcov.info
  ```

- Artifact: `lcov.info`, uploaded by CI and kept for 14 days.
- Current measurement (2026-11-29, 304 tests):

| Crate | Lines | Covered | Floor |
| --- | ---: | ---: | ---: |
| `bitter-adblock` | 690 | 99.86% | 99.8% |
| `bitter-cli` | 223 | 95.52% | 95.5% |
| `bitter-core` | 4,675 | 99.40% | 99.5% |
| `bitter-ui` | 11,281 | 85.48% | 85.4% |
| Workspace | 16,869 | 90.06% | 90.0% |

  The workspace was at 50.63% on `main` that morning and at 40.24% on
  2026-11-19. `bitter-core` is 0.1 point under its floor, inside the
  tolerance: the profile work added error branches for failing writes that
  the tests do not reach yet.

## The ratchet

On 2026-12-17 the DEV-11.2 run covered 89.64% of `bitter-ui` lines,
raising its floor from 88.2% to 89.6%. The workspace measured 92.58%.

On 2026-12-24 the tests of UI-01.1 and UI-02.1 brought `bitter-ui` to
90.09%, raising its floor to 90.0%, and the floor of `bitter-cli` rose to
96.4%. The workspace measured 92.66%.

`scripts/coverage-floors.json` records a floor for the workspace and for
each crate. CI runs `scripts/check-coverage.py lcov.info` after the tests,
and the job fails when a measurement is below its floor.

- **Tolerance.** A measurement may be up to 1.0 point below a floor.
  WebKit's timing differs between machines, and a few lines in asynchronous
  handlers run on one runner and not on another.
- **Floors only go up.** After adding tests, run
  `scripts/check-coverage.py lcov.info --update`: it raises each floor to
  the new measurement, rounded down to one decimal, and never lowers one.
- **Lowering a floor** is a hand edit of the JSON file in a pull request
  that says why, for example when tested code was removed. A drop caused by
  new, untested code is fixed with tests.
- **A new crate** must get a floor: the check fails for a crate that is
  measured but has none.
- The script tests itself with `--self-test`, which CI also runs.

## Exclusions

Every exclusion is listed with its reason in the `exclude` section of
`scripts/coverage-floors.json`, where the check reads it:

| File | Reason | Owner |
| --- | --- | --- |
| `crates/bitter-ui/src/main.rs` | The process entry point: five lines that start the GTK application. The smoke test runs it; a unit test cannot. | Maintainer |
| `crates/bitter-ui/src/test_support.rs` | Test helpers, not product code. | Maintainer |

cargo-llvm-cov also leaves test-only files (`*_tests.rs`) and dependencies
out of the totals. Review the list when a file is added to it and at each
minor release.

**Branch coverage is not measured.** `cargo llvm-cov --branch` needs a
nightly toolchain, and the project builds with stable Rust. Until branch
coverage is available on stable, the floors are line coverage only.

## What is not measured

- The Xvfb smoke test is not instrumented. It drives the installed binary
  with real pointer and keyboard events, which the coverage run does not.
- The largest gaps left are in `bitter-ui`: device permission requests
  (`window/web.rs`), the page context menu
  (`webview/context_menu.rs`), filter list downloads
  (`content_blocking.rs`), file choosers and application startup
  (`app.rs`). They need a click inside a page, a system dialog or network
  access.
- Coverage does not prove graphical correctness, accessibility,
  compatibility with live websites, security properties or the absence of
  regressions. No release or quality gate is satisfied by a percentage
  alone ([release gates](release-gates.md)).

## How the browser is covered

- Browser tests (`crates/bitter-ui/src/window/browser_tests.rs`) drive the
  real window on a temporary profile. They load internal pages, loopback
  addresses that refuse the connection, and small loopback servers
  (`test_support::Server`) for cookies, downloads and the proxy. Nothing
  leaves the machine.
- Widget tests sit next to each component.
- New behavior gets behavior-driven tests; coverage is a supporting signal,
  not the goal.

## Updating this policy

When the measurement command, the scope, the exclusions or the floors
change, update this document, `docs/ci-release.md` and the `TASKS.md` status
in the same change.
