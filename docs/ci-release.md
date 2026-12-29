# CI, coverage and releases

CI runs on pull requests and main using GitHub-hosted Ubuntu runners.

The DEV-11.2 overlay tests raised the `bitter-ui` coverage floor to 89.6%
on 2026-12-17. See [the coverage ratchet](coverage.md#the-ratchet) for the
measurement and tolerance used by CI.

## What runs when

A check runs where it can find something new. `scripts/ci-changes.sh` reads
the files of a pull request and says which checks they need; a file it does
not know counts as code.

| Change | Checks |
| --- | --- |
| Documentation, the website, the brand book | Formatting, language catalogs, versions and vendored sources (*Static checks*), and the website |
| Code | Also Clippy, audit, the tests on X11 with coverage, the tests on Wayland, the smoke tests, the sandbox probes, CodeQL for Rust, and the x86-64 Flatpak: built, installed over a profile of the previous release and driven |
| The automation server | Also the MCP Inspector and the checks with other clients |
| How packages are made (`packaging/`, `flatpak/`, manifests, dependencies, the workflow) | Also every package on every distribution and architecture |
| The workflows | Also CodeQL for GitHub Actions |
| Every night, on `main` | Everything; the packages only when `main` has changed since they last passed |
| A release tag | Every package, before anything is published |

- **A merge repeats nothing.** A pull request must be up to date with `main`
  to merge, so its checks ran on the files that `main` then holds. After an
  auto-merge only the website is deployed, when its files changed, and *CI*
  runs when the merge changed the dependencies, to fill the caches.
- **A package that breaks on one distribution** through a change of the code
  alone is found the same night, not in the pull request. GitHub sends the
  failure of a scheduled run to the owner. To check every package before a
  merge: `gh workflow run packages.yml --ref BRANCH`.
- **The Flatpak of a pull request is a quick build** (`BITTER_QUICK_BUILD` of
  `packaging/linux/build-flatpak.sh`): it is optimized less and uses the
  OpenSSL of the runtime instead of building the bundled one, unless the pull request changes how
  packages are made. `gh workflow run packages.yml --ref BRANCH -f quick=true`
  runs that shorter check by hand.
- **The tests run side by side.** `scripts/run-tests.sh` starts them in five
  processes, each with a headless session, and fails if a test ran in none.
- **The Ubuntu packages come from a cache** (`.github/actions/native-packages`),
  because the mirror took up to nine minutes for them, and dpkg installs them. The jobs that make
  packages for people do not use it, nor any cache of compiled code.
- Only runs on `main` write the caches of compiled code. Pull requests read
  them.

The required *Rust checks and coverage* job accepts only success from
*Static checks*, *Lint, audit and coverage* and *X11 integration and
sandbox*. *Tests on Wayland* remains a separate required check. GitHub counts
a skipped required check as passed; a failure of *Static checks* skips the
others and fails *Rust checks and coverage*. The logs of the tests are kept
for seven days when they fail. The Wayland job on `main` fills the Cargo
cache shared with X11 and MCP Inspector. Coverage has a separate cache for
instrumented builds.

## The checks

The coverage job installs the GTK, libadwaita and WebKitGTK development packages, checks formatting and Clippy, and runs `scripts/run-tests.sh --coverage lcov.info`, which measures every workspace target with `cargo llvm-cov`. The job adds the isolated WebKit debugger test with `scripts/devtools-engine-check.sh --coverage lcov.info` before checking the floors. The inspector listens only on loopback inside a private network namespace. The LCOV artifact expires after 14 days. Coverage measures instrumented automated tests; it does not prove graphical interaction, integration with live websites, or 100% coverage. The browser tests of `window::tls_tests` and the smoke scenario `trusted_authority` run under `scripts/test-authority.sh`, which gives them a disposable certificate authority as the only trust anchor in a private mount namespace; on the runner, whose AppArmor profile keeps bubblewrap from running inside itself, it makes the namespace with passwordless `sudo` and `unshare` and runs the tests as the runner's user again ([A trusted test authority](navigation-policy.md#a-trusted-test-authority)). After the smoke test, the X11 job runs `scripts/sandbox-probe.py` on the build: it fails when a web process lacks one of the layers of WebKit's sandbox ([Sandbox and page boundaries](sandbox.md)), and uploads its report. In parallel, `scripts/check-coverage.py` compares the result with the floors per crate in `scripts/coverage-floors.json` and fails the job when one is missed. See the [coverage policy](coverage.md) for the floors, the exclusions and how to raise them.

CodeQL analyzes Rust and GitHub Actions without a build. Dependabot checks Cargo and GitHub Actions weekly; it does not track Flatpak runtimes or system packages, which maintainers must review separately. Actions are pinned to commit SHAs and Dependabot can update them. Labeling uses a metadata-only `pull_request_target` workflow: never add checkout or execution of PR code to that workflow.

Workflows use the automatically supplied, scoped `GITHUB_TOKEN`; no personal access token or third-party coverage service is required. Only the *Release* workflow and the *Repositories*, *AUR* and *Website* workflows it shares secrets with read repository secrets: the AUR account and SSH key, the pacman and repository signing keys and the website SSH key, listed in [Distribution](distribution.md#secrets). Pull requests never receive them. Fork PR tokens are restricted. Local hooks are optional and must not be treated as security enforcement.

Pull requests into `main` opened by the repository owner from a branch of this repository get auto-merge enabled with a merge commit. Pull requests stacked on another branch do not, because that branch has no required checks and would merge them at once. GitHub merges them only after all required checks pass and the branch is up to date with `main`; draft pull requests, forks and Dependabot are excluded. Disable it for one pull request with `gh pr merge --disable-auto`. Merges made with `GITHUB_TOKEN` start no workflows: GitHub sends no `closed` or `push` event for them, and repository auto-delete skips them. The *Branch cleanup and main verification* workflow (`maintenance.yml`) covers both gaps, because `workflow_run` and `workflow_dispatch` events start workflows even then. When a check workflow of a pull request (*CI*, *CodeQL*, *Packages*) completes, its job *Clean up and publish after an auto-merge* waits up to five minutes for the merge, starts what the merge needs ([What runs when](#what-runs-when)), and deletes the head branch once its tip is on `main` and no open pull request uses it. Every six hours, and with `gh workflow run maintenance.yml`, the same workflow deletes the head branch of every merged pull request and deploys the website if its files changed after the last deploy, in case a merge was missed. Merged branches are always deleted, on GitHub and locally; see [AGENTS.md](../AGENTS.md#cleaning-up-merged-branches-project-default).

The auto-merge job uses `pull_request` and matches the reviewed head SHA.
The repository's Actions policy names the events each workflow may use
(*Settings → Actions*, or `gh api repos/OWNER/REPO/actions/policies`). A
workflow whose event the policy does not allow ends with `startup_failure`
and no log, so change the policy together with the event in the file. That
stopped auto-merge from 2026-12-17 to 2026-12-22.
The privileged `workflow_run` exception in maintenance is limited to
successful runs on same-repository pull requests into the default branch.
The job rechecks the head SHA and uses only API metadata. Never consume
pull request artifacts, caches or source code in this job. Cleanup keeps
branches used as either the head or the base of an open pull request.

The X11 job checks console errors and exact response bodies on a loopback
page with the compiled MCP server. The optional MCP Inspector job also
checks Claude Code connectivity and calls tools through Codex app-server
using pinned clients in temporary configurations. It needs npm access.
Neither client submits a model turn.

## Packaging

Release verification uses image index digests for the distribution matrix.
When refreshing a tag, run `docker buildx imagetools inspect IMAGE:TAG`,
check the supported architectures and replace the top-level digest at its
YAML anchor in `release.yml`. The PR packaging matrix continues to test
the current distribution tags.

The Flatpak manifest builds without network access, and CI builds it with
the network off (`packaging/linux/build-flatpak.sh`). `flatpak/cargo-sources.json`
vendors every crate in `Cargo.lock`; after changing dependencies, run
`scripts/update-flatpak-sources.sh` and commit the result. The CI job
*Static checks* reports when the file is out of date. Build and install
locally with:

```sh
flatpak-builder --user --install --force-clean build-dir flatpak/br.com.bebitterbebetter.browser.Bitter.json
```

`packaging/arch/PKGBUILD` builds a tagged release from its source archive,
`packaging/arch-bin/PKGBUILD` repackages the portable build, and the root
`PKGBUILD` builds `bitter-browser-git` from `main`. The source recipes fetch
crates in `prepare()`, build offline and run the display-free tests in
`check()`. The `.deb`, `.rpm`, portable archive, AUR recipes and pacman
repository come from `packaging/`; the *Packages* workflow builds and
installs all of them every night, for a release and on the pull requests
that change how they are made ([What runs when](#what-runs-when)). Its *Packages result* job is a
required check for `main`. See
[Distribution and desktop integration](distribution.md).

Package mirrors fail now and then, so the workflows retry them. Jobs on
GitHub's Ubuntu runners install packages with `scripts/ci-apt-install.sh`:
it removes the image's `packages.microsoft.com` source, which no job uses
and which answered `403 Forbidden` to `apt-get update`, then tries
`apt-get update` and `apt-get install` up to three times. The container
scripts of `packaging/linux/` install openSUSE packages with
`zypper_install` from `packaging/linux/retry.sh`, which retries
`zypper refresh` and `zypper install` the same way after openSUSE's
mirrors time out (`Timeout reached Curl error (28)`). Neither changes a
signature check. A job that still fails on a mirror is rerun with
`gh run rerun <run-id> --failed`.

## Releases

Include the [device permission checklist](device-checklist.md) in each
release record under manual checks. Start with every result blank, even
when copying the preceding release. Record blocked devices explicitly.

1. Update the version in `Cargo.toml` (then `cargo update --workspace`),
   `meson.build`, `packaging/arch/PKGBUILD`, `packaging/arch-bin/PKGBUILD`,
   `packaging/rpm/bitter-browser.spec` (`Version` and a `%changelog` entry),
   the newest `<release>` in the
   AppStream metadata, the README bundle name and `CHANGELOG.md`.
   `python3 scripts/check-version.py` confirms they agree.
2. When the repository key, `sign-flatpak-bundle.sh` or `repository-key.sh`
   changed since the last release, rehearse the signing on `main`:
   `gh workflow run signing-rehearsal.yml -f tag=vX.Y.Z`, with the newest
   published release. It signs copies of that release's Flatpak bundles with
   the real key and installs each one from nothing. It publishes nothing.
   Pull requests use a test key, so a tag is otherwise the first to try it.
3. Merge the pull request, then tag the merge commit on `main` and push the
   tag: `git tag -s vX.Y.Z && git push origin vX.Y.Z`.
4. The *Release* workflow runs a chain of jobs; each one needs the previous
   one to pass. *check* confirms the versions, that the tag is on `main` and
   that the vendored sources are current. *packages* (the *Packages*
   workflow) builds the source archive, the `.deb`, portable archive, `.rpm`,
   Arch packages, signed pacman repository and Flatpak bundle, installs each
   package on its distributions and drives the installed browser.
   *publish* signs the Flatpak
   bundles and installs each one from nothing
   (`packaging/linux/sign-flatpak-bundle.sh`), generates an SPDX SBOM and a checksum file, attests build
   provenance for every asset and publishes the release with the notes from
   `CHANGELOG.md` and `packaging/release-install-notes.md`, then verifies the
   published checksums and attestations. *repositories* (the
   *Repositories* workflow) signs the APT, RPM and Flatpak repositories with the
   release's packages, uploads them to the website and installs from them
   on Debian, Ubuntu, Fedora and openSUSE and with Flatpak. *verify* installs the published release
   with `install.sh` and the pacman repository on Debian, Ubuntu, Fedora,
   Arch and openSUSE, and checks that the native packages update from their
   repository on Debian, Ubuntu, Fedora and openSUSE. Separate jobs start from the
   preceding release and from 0.9.0, the first signed repository release.
   *flatpak* installs the published bundle on x86-64 and aarch64 and
   drives it, headless over MCP and with windows. *aur* then pushes `bitter-browser`,
   `bitter-browser-bin` and `bitter-browser-git` to the AUR and checks the
   versions the AUR reports. The checks that reach the website try again for
   about eight minutes. If one still times out, run the failed jobs again.
5. The workflow already verifies the assets; spot-check one download with
   `sha256sum -c` and `gh attestation verify`, and the AUR pages.
6. Write the release check record in `release-checks/vX.Y.Z.md` (ignored by
   git) with the checks, checksums, Flatpak runtime and SDK commits,
   problems found and the manual test
   checklist; see [AGENTS.md](../AGENTS.md#release-check-records).

Tags matching `v*` are protected by a repository ruleset: they cannot be
updated or deleted, and only repository administrators can create them.
