# Task playbook

How a coding agent, or a person, takes a task of Bitter Browser from the
plan to a merged pull request. The rules every agent must follow are in
[AGENTS.md](../AGENTS.md); this is the procedure built on them. When the
two disagree, `AGENTS.md` wins and this file has a bug.

## The planning documents

| To know | Read |
| --- | --- |
| What to do next | The first unticked line of *Current sprint* in [SPRINTS.md](../SPRINTS.md) |
| What that line means and when it is done | Its task in [TASKS.md](../TASKS.md) |
| What outcome it serves | Its milestone in [MILESTONES.md](../MILESTONES.md) |
| Why this order, and what was decided | [ROADMAP.md](../ROADMAP.md) |
| Whether something was already considered | [BACKLOG.md](../BACKLOG.md) |
| How an earlier task was closed | [completed-tasks.md](completed-tasks.md) |
| Which document covers a subject | [docs/README.md](README.md) |

Each fact lives in one document. A status is true only in `TASKS.md`.

## 1. Choose

1. Take the first unticked line of the current sprint, unless the owner
   named another task. Do not pick by interest.
2. Read the whole task in `TASKS.md`, not only the subtask: the *Why* and
   the *Status* say what exists.
3. Check *Depends*. If a dependency is open, take that one, or say so and
   stop.
4. Check *Who*. An *Owner* subtask is not yours: prepare what the task
   says an agent prepares, and report.
5. Make sure nobody else has it: `gh pr list`, `git branch -r`, and the
   status line. Then set the status to *In progress* with the branch name
   in your first commit.

## 2. Understand before changing

1. Search the project memory (`memory_search`) for the task ID and its
   subject. Pitfalls found earlier are there and not in the code.
2. Read the documents the task links, and the row of
   [docs/README.md](README.md) for each document you will change.
3. Find the code with the tokensave tools (`tokensave_context` with the
   question in plain English, then `tokensave_search`, `tokensave_callers`
   and `tokensave_impact`). Read a file in full only when you are about to
   edit it.
4. Reproduce the present behavior before changing it: run the test, the
   smoke scenario or the browser. A status line is a claim from the day it
   was written; check it.
5. If the task changes what a library or tool does for the project
   (WebKitGTK, GTK, Flatpak, a GitHub Action), read its current
   documentation first. Do not rely on memory for an API.

## 3. Decide how

| The subtask is | Then |
| --- | --- |
| A **spike** ("find how", "find whether") | Work on a branch, keep it small, and answer the question with evidence: commands, output, versions, screenshots. The answer goes into the task in `TASKS.md` and the pull request. A spike may end with "it cannot be done"; then re-plan the task and add a line to the log of `SPRINTS.md`. |
| A **behavior change** | Write the failing test first where the behavior can be tested, then the change. Browser behavior also needs a smoke scenario. |
| A **verification** (most of the P0 work) | The deliverable is the test or the script, running in CI, and the document that states the result. A check done once by hand closes nothing. |
| A **document or policy** | State what is true today and name the test or task behind each claim. Numbers the owner must choose (response times, cadence) are proposed, marked as proposed, and approved by the owner before the box is ticked. |
| A **decision** between options | Recommend one, with the measurement behind it. If it will be hard to reverse, write a record in `docs/adr/`. |

Stay inside the subtask. Something else found on the way goes to
`BACKLOG.md`, or into the status of the task it belongs to, not into this
pull request. A bug that blocks the subtask is fixed in its own pull
request first.

A task whose acceptance turns out wrong or impossible is not quietly
changed: write what was found in its status, propose the new acceptance in
the pull request, and add a line to the decision log of the roadmap.

## 4. Implement

- Branch from an up-to-date `main`: `<type>/<task-id>-<short-name>`, for
  example `sec/sec-01-1-sandbox-probe` or `docs/doc-01-1-support-matrix`.
  Types: `feat`, `fix`, `sec`, `test`, `docs`, `ci`, `pkg`, `chore`.
- Each worktree has its own `target/`.
- Tests follow the rules of `AGENTS.md`: `#[gtk4::test]` with
  `test_support::gtk_lock()` for anything that touches GTK or WebKit, an
  explicit network session for every view, loopback and internal
  addresses only, no real keyring, one open profile at a time.
- Everything that needs a display runs through
  `scripts/headless-session.sh`.
- New scripts go in `scripts/`, are run by CI, and are named in the
  document that uses their result.

## 5. Verify

Before every push, from `AGENTS.md`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked
cargo audit
scripts/headless-session.sh -- cargo test --workspace --locked
```

And, by kind of change:

| Change | Also |
| --- | --- |
| Browser behavior | The smoke test (`scripts/daily-smoke.py`), and a look at the running browser |
| New tests | Coverage measured; floors raised with `scripts/check-coverage.py --update`, never lowered without a reason in the pull request |
| `Cargo.lock` | `scripts/update-flatpak-sources.sh`, and commit `flatpak/cargo-sources.json` |
| Packaging, desktop files, metainfo | The *Packages* scripts locally in containers ([distribution.md](distribution.md)) |
| Visible user interface | Screenshots in light and dark in the pull request; product screenshots regenerated if they changed |
| Documents | Links checked; the website build (`scripts/build-site.sh`) if a published guide changed |
| Anything run in the headless session | `systemctl --user --failed` lists no `xdg-*portal*` unit, and `mountpoint /run/user/$(id -u)/doc` still reports a mount point |

Report what ran and what it printed. A check that was skipped is named as
skipped, with the reason. A failing test is never reported as passing, and
a crash of `bitter-ui` or its test binary during a run is a finding.

## 6. Record

In the same pull request as the change:

1. **`TASKS.md`**: tick the subtask with its evidence on the line
   (`#123`, a CI run, a dated record) and rewrite the *Status* so it says
   what exists and what is missing today.
2. **`SPRINTS.md`**: tick the line.
3. **Documents**: the guide, policy or record the change touches, and
   [docs/README.md](README.md) when a document is added, renamed, changes
   state or stops being a draft.
4. **`CHANGELOG.md`**: an entry when a person using the browser would
   notice the change.
5. **When every box of a task is ticked**: move the task, with its final
   status line, to [completed-tasks.md](completed-tasks.md) and remove it
   from `TASKS.md` and its index.
6. **When a milestone's last task closes**: the sprint review of
   `SPRINTS.md`.

The pull request says:

```markdown
## What changed and why?
Task: SEC-01.1 (M2). One paragraph.

## Acceptance
- [x] The "Done when" of the subtask, word for word, with the evidence.

## Validation
Commands run and their results.

## Limitations or follow-up
What is left, and where it is recorded.
```

No AI attribution anywhere: no co-author trailer, no "generated with"
line.

## 7. After the merge

1. Clean up as `AGENTS.md` says: fetch and prune, fast-forward `main`,
   remove the worktree, delete the branch locally and on GitHub.
2. Run `tokensave sync` in the repository root.
3. Save to the project memory what the repository does not record: a
   pitfall, a tool quirk, a decision and its reason, a flaky test. Search
   first and update an existing memory instead of adding a duplicate.
   Never a secret or browsing data.
4. Take the next line.

## When you are stuck

| Situation | Do |
| --- | --- |
| The check needs a person, a device or a reviewer | Write the checklist the owner will follow, set the status to *Waiting for the owner*, take the next line |
| An external limit (the engine, a runner, a distribution) | Record the finding with versions and the evidence; add it to *Engine limits* in `BACKLOG.md` if it is the engine; close the subtask as the task allows ("or the reason is written") |
| CI fails for a reason outside the change (a package mirror, a runner) | Rerun once; if it repeats, record it in the pull request and the project memory |
| The task conflicts with a rule of `AGENTS.md` | The rule wins. Say so and stop |
| Two tasks need the same change | Do it once, in the task that comes first in the sprint; name it in the other's status |
| The work is much larger than a subtask | Split it into subtasks in `TASKS.md` first, in a pull request of its own |

## What an agent never does here

- Writes the Flathub manifest or opens the Flathub submission (DIST-05).
- Marks an independent review, a real-device check or a sign-off as done.
  Those are the owner's.
- Turns the web process sandbox off, in the product, in a test or in CI,
  to make something pass.
- Runs anything as root in a container started with
  `--security-opt systempaths=unconfined`. That option makes the host's
  `/proc/sys` writable; use `packaging/linux/probe-in-container.sh`, which
  runs only the browser there, as a user that is not root
  ([sandbox.md](sandbox.md#running-the-checks)).
- Loads an external address from a test, or touches a real profile or a
  real keyring.
- Prints, commits or saves to memory a value from `.env`.
- Lowers a coverage floor, skips a required check or changes a task's
  acceptance without saying so in the pull request.
