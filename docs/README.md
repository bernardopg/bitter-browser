# Documentation map

Every document of the project: what it covers, who reads it, whether the
website publishes it, its state, and what makes it change. Read this
before adding a document or looking for where a fact belongs.

**State:** *Current* describes the latest release. *Stale* still
describes an earlier version, and its task is named. *Draft* is not yet a
policy. *Generated* is written by a script; change the script. *Record*
is kept as written.

## Planning

| Document | Covers | Changes when |
| --- | --- | --- |
| [ROADMAP.md](../ROADMAP.md) | Goal, priorities, phases, decision log | A priority or decision changes |
| [MILESTONES.md](../MILESTONES.md) | Outcomes, exit criteria, releases, the owner track | A milestone is planned or closed |
| [SPRINTS.md](../SPRINTS.md) | The weekly plan and its log | Every sprint and every merged task |
| [TASKS.md](../TASKS.md) | Open tasks: scope, acceptance, status | A status or scope changes |
| [BACKLOG.md](../BACKLOG.md) | Unscheduled work and engine limits | An idea is recorded, promoted or dropped |
| [.tasks](../.tasks/README.md) | Work index and local verification commands | A verification record is added |
| [BUGS.md](../BUGS.md) | Reproductions, fixes and remaining limits | A regression is confirmed or fixed |
| [completed-tasks.md](completed-tasks.md) | Closed tasks with their evidence (*Record*) | A task closes |
| [task-playbook.md](task-playbook.md) | How to take, do and close a task | The way of working changes |
| [AGENTS.md](../AGENTS.md) | The rules for every coding agent; `CLAUDE.md` only imports it | A rule changes |

## For people who use the browser

Published on <https://browser.bebitterbebetter.com.br/docs/>.

| Document | Covers | State | Changes when |
| --- | --- | --- | --- |
| [daily-browsing.md](daily-browsing.md) | Shortcuts, profiles, tabs, pins, folders, split view, memory saver, layout, permissions, private tabs, privacy, downloads, bookmarks, proxy, Bitter DevTools, command line | Current | Any visible behavior changes |
| [developer-tools.md](developer-tools.md) | Illustrated workflows in the native Bitter DevTools dock | Current | Panels or inspection workflows change |
| [distribution.md](distribution.md) | Every install channel, verifying a download, the default browser, repositories, upgrading, uninstalling, packaging for maintainers, secrets | Current | A channel, package or desktop integration changes |
| [profile.md](profile.md) | Where data is, encryption, key protection, moving from earlier versions, recovery | Current | A store, path or key behavior changes |
| [backup.md](backup.md) | Export and import of bookmarks and history | Current | The formats or limits change |
| [navigation-policy.md](navigation-policy.md) | Which addresses load and who may ask for them; certificates, mixed content and downgrades | Current; independent review open (SEC-02) | The policy or a scheme rule changes |
| [../CHANGELOG.md](../CHANGELOG.md) | What changed in each release | Current | A person would notice the change |

## For people and agents who automate it

Published on the website.

| Document | Covers | State | Changes when |
| --- | --- | --- | --- |
| [agents.md](agents.md) | Safety model, grants, command line, sessions and profiles, MCP server, headless mode, control protocol, limits | Current | A tool, grant, protocol or limit changes |
| [agent-setup.md](agent-setup.md) | Connecting the browser to each agent tool | Current | A client's configuration changes |
| [agent-tools.md](agent-tools.md) | Every tool with its command, MCP name, method and parameters | Generated from the tool schemas; a test keeps it current | Never by hand |
| [agent-benchmark.md](agent-benchmark.md) | The MCP server measured against Playwright MCP and Chrome DevTools MCP | Current as of its date | `scripts/agent-benchmark.py` is run again |

## Project policy and evidence

| Document | Covers | Published | State | Changes when |
| --- | --- | --- | --- | --- |
| [support.md](support.md) | What "supported" means, the matrix of channels, distributions, architectures and displays with the CI job behind each, runtime policy, default privacy behavior | Yes | Sandbox decision and package evidence updated on 2026-12-18 | A CI job, the supported set or a default changes |
| [threat-model.md](threat-model.md) | Trust boundaries, threats, controls, and the test or task behind each | Yes | Sandbox decision and package evidence updated on 2026-12-18 | A boundary, control or verification changes |
| [sandbox.md](sandbox.md) | What confines the web processes, what a page and a web process can still reach, the Flatpak's sandboxes and the reason for each permission of its manifest, results per configuration | Yes | Sandbox decision and package evidence updated on 2026-12-18 | The probe is run on a new configuration, or a layer or a finding changes |
| [device-checklist.md](device-checklist.md) | Manual permission checks in release records | No | Owner runs on hardware | Device or portal behavior changes |
| [release-gates.md](release-gates.md) | What a production release must show | No | Current; to be aligned with the support matrix (PRD-04.1) | A gate changes |
| [security-logging.md](security-logging.md) | What is logged; no telemetry | Site build | Logging levels, retention and audit | A log line or policy changes |
| [diagnostics-incident.md](diagnostics-incident.md) | Bug reports, crashes, incidents, rollback | No | Diagnostics capture verified. Rollback and incident ownership remain drafts | The procedure changes |
| [web-compatibility.md](web-compatibility.md) | What was checked on fixtures and real sites | No | Current; many rows manual only (UI-07) | A scenario is added or run |
| [performance.md](performance.md) | How startup, navigation, memory and soak are measured; latest results | Yes | Current as of its date | A measurement is run again |
| [coverage.md](coverage.md) | How coverage is measured, floors, exclusions | No | Current | A floor or exclusion changes |
| [regression-audit.md](regression-audit.md) | Every bug fix and the check that would fail without it | No | Current | A bug fix merges, or a gap is closed |
| [flathub.md](flathub.md) | The steps the owner follows to submit to Flathub | No | Current; the submission is the owner's (DIST-05) | Flathub's process changes |
| [../SECURITY.md](../SECURITY.md) | How to report a vulnerability | — | Current; procedure to be finished in SEC-09.1 | The process changes |

## For contributors

| Document | Covers | State | Changes when |
| --- | --- | --- | --- |
| [../README.md](../README.md) | What the browser is, install, build, the list of documents | Current | A release, or the list of documents changes |
| [../CONTRIBUTING.md](../CONTRIBUTING.md) | Setup, checks, what to commit | Current | The checks change |
| [architecture.md](architecture.md) | Crates and their boundaries, processes, startup, where data lives, the paths of a navigation, a download and an automation call, and which file to change | Current (0.9.1) | A crate boundary, process or main path changes |
| [components.md](components.md) | Each crate's responsibility and owner, runtime, stores, entry points | Current | A crate or store is added |
| [ci-release.md](ci-release.md) | CI, packaging jobs, the release procedure | Current | A workflow or the release procedure changes |
| [adr/](adr/) | Architecture decision records, numbered (*Record*) | 0001: automation interface; 0002: developer tools | A decision that is hard to reverse is made |
| [upstream/webkit-inspector.md](upstream/webkit-inspector.md) | Reports drafted for the WebKit project | Drafts for the owner to file | A report is filed or a limit changes |
| [../branding/README.md](../branding/README.md) | The brand book; assets generated by `branding/build.py` | Generated assets | The brand code changes |
| [../GOVERNANCE.md](../GOVERNANCE.md), [../CODE_OF_CONDUCT.md](../CODE_OF_CONDUCT.md) | How the project is run | Current | Governance changes |

Not in the repository: `release-checks/vX.Y.Z.md`, the check record of
each release, kept on the release machine (see
[AGENTS.md](../AGENTS.md#release-check-records)).

## Where does a fact go?

| The fact | Goes in |
| --- | --- |
| How a person uses a feature | `daily-browsing.md`, or the guide of its area |
| A limit of the engine | The guide that meets it, and *Engine limits* in `BACKLOG.md` |
| What is supported | `support.md`, and nowhere else |
| A threat, and what holds against it | `threat-model.md`, with the test or task named |
| A measurement | `performance.md` or `agent-benchmark.md`, with machine, versions and date |
| A decision that is hard to reverse | A new record in `adr/` |
| A decision about priorities | The decision log of `ROADMAP.md` |
| What is left to do | `TASKS.md` or `BACKLOG.md`, never a "TODO" in a guide |
| A pitfall found while working | The project memory (see `AGENTS.md`) |

## Writing rules

- **Say what is true today.** A guide describes the released behavior, not
  a plan. What is not done yet is in `TASKS.md`.
- **Name the evidence.** A claim about security, compatibility or
  performance names its test, script, pull request or task.
- **Dates are absolute** (`2026-12-12`), and a measurement carries its
  machine and versions.
- **Plain English**: short sentences, the same word for the same thing,
  the product's own names for its features (*Zen Mode*, *split view*).
- **Links are relative** between documents, so they work on GitHub and
  after the website build rewrites them.
- **One home per fact.** Link to it; do not copy it. A copied number goes
  stale in the copy first.
- **No AI attribution**, and nothing from `.env`.

## Adding or changing a document

1. Add its row here, with its state.
2. Add it to the table in the README.
3. If people who use or automate the browser should read it, add it to
   `GUIDES` in `scripts/build-site-docs.py`; the *Website* workflow builds
   it on the pull request and publishes it on `main`. The website loads
   nothing from third parties: no remote images, fonts or scripts.
4. Remove a document only with the links to it, and say where its content
   went.
