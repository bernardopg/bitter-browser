# Sandbox and page boundaries

What confines the processes that run web pages in Bitter Browser, what a
page can still reach, and how each statement is checked. This is the
evidence for SEC-01 in the [task list](../TASKS.md); the
[threat model](threat-model.md) says which threats it answers.

**State on 2026-12-15:** native packages on x86-64 under X11 are checked,
and so is what the browser does when the sandbox cannot start. The
development build is checked under X11 (Xvfb), Wayland (Weston) and
Broadway, by hand and in continuous integration. The Flatpak is not yet
(SEC-01.4). The results on aarch64 and on a real Ubuntu kernel come from
continuous integration and are not recorded here until its first run.

## The processes

| Process | Runs | Confined by |
| --- | --- | --- |
| `bitter-ui`, the browser | The window, the profile, the navigation policy, permission answers | Nothing: it is the person's program, with their account's access |
| `WebKitWebProcess`, one or more per site | Pages: HTML, scripts, layout, media decoding | bubblewrap, a seccomp filter and a bus proxy; see the layers below |
| `WebKitNetworkProcess`, one per profile session | HTTP, TLS, cookies, cache, web storage on disk | **Nothing.** WebKitGTK does not sandbox its network process: it has the namespaces, the file system and the session bus of the browser |
| `xdg-dbus-proxy`, one per web process | Filters what a web process may say on the session bus and the accessibility bus | bubblewrap and a seccomp filter of its own |
| Image loaders (`glycin-*`, on systems where GTK uses glycin) | Decode images for the browser's own interface | Their own bubblewrap sandbox |

The browser never asks WebKit to turn the sandbox off, and has no setting
for it. It does three things of its own, in `crates/bitter-ui/src/sandbox.rs`:

- **It drops the variables that loosen the sandbox.** WebKitGTK reads
  `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS` and
  `WEBKIT_ENABLE_DEBUG_PERMISSIONS_IN_SANDBOX` from the environment. The
  browser removes both before WebKit starts and notes it in its log, so a
  wrapper script or a leftover of a debugging session cannot make it run
  pages unconfined.
- **It keeps the web processes out of the cache directory.** WebKit lets
  a web process write to the directory that holds GStreamer's registry,
  which by default is the whole cache directory of the account
  (`~/.cache`). The browser names a registry of its own,
  `$XDG_CACHE_HOME/bitter-browser/gstreamer-1.0/`, unless `GST_REGISTRY`
  is already set.
- **It says why it cannot start.** Where bubblewrap cannot make a sandbox,
  WebKit ends the whole browser with a trap at its first page. The browser
  tries bubblewrap first, before it opens a profile: a window (or, under
  automation, a line on standard error and exit status 1) says "Web pages
  cannot be confined on this system" with bubblewrap's own words. It loads
  no page without the sandbox. Inside Flatpak, where WebKit asks the
  portal for its sandbox, and where no `bwrap` is on the search path, the
  check is left to WebKit.

## The layers around a web process

`scripts/sandbox-probe.py` checks each of these on every web process of a
running browser, by reading `/proc` from outside. A layer that is missing,
or that cannot be read, fails the probe.

| Layer | What the probe reads | What it stops |
| --- | --- | --- |
| Started through bubblewrap | `bwrap` is between the browser and the web process | Everything below depends on it |
| User namespace | `/proc/PID/ns/user` differs from the browser's | Privileges gained inside are worth nothing outside |
| Mount namespace | `/proc/PID/ns/mnt` differs | The process sees a file system made for it |
| PID namespace | `/proc/PID/ns/pid` differs | It cannot see or signal other processes |
| Network namespace | `/proc/PID/ns/net` differs | It has no network at all; every request goes through the network process |
| Seccomp filter | `Seccomp: 2` in `/proc/PID/status` | System calls WebKit does not need |
| No new privileges | `NoNewPrivs: 1` | Set-user-ID programs give it nothing |
| Home directory hidden | The account's home, and a file the probe put in the test home, do not exist in `/proc/PID/root` | Reading the person's files |
| Profile hidden | The profile's directory (history, bookmarks, settings, session, keys) does not exist there | Reading the browser's own data |
| Session bus proxied | Its bus address is not the browser's, and the real bus socket does not exist there | Talking to other applications and to the keyring |

The IPC namespace is shared with the browser, and the cgroup namespace
too; WebKit does not unshare them.

## What a web process can still reach

Read from the mount table of a confined web process of version 0.9.0 with
WebKitGTK 2.54.4 on Arch Linux. A page gets none of this by itself: it is
what code would find after taking over the web process through a flaw of
the engine.

- **GStreamer's registry directory, read and write**:
  `$XDG_CACHE_HOME/bitter-browser/gstreamer-1.0/`, a directory of the
  browser's own. Until this was changed on 2026-12-12 it was the whole
  cache directory of the account (`~/.cache`), where other programs keep
  data: WebKit binds the parent of the registry path, and takes the
  default registry directory for a file. The font cache
  (`$XDG_CACHE_HOME/fontconfig`) is bound where it exists.
- **A media keys directory** (`$XDG_DATA_HOME/bitter-ui/mediakeys`), read
  and write.
- **Sound, camera and graphics devices**: `/dev/snd`, `/dev/video*`,
  `/dev/v4l`, `/dev/media*`, `/dev/dri`, `/dev/udmabuf`, where the machine
  has them. A site's permission to use the camera is decided by the
  browser, not by the sandbox: the device is in the sandbox whether or
  not a site was allowed.
- **The display.** The probe reports whether a web process can reach the
  display's socket. Under X11 it has the X socket and the access cookie,
  and X11 lets any client read the keys and the windows of the others.
  Under Wayland it has the compositor's socket too, which WebKit binds
  into the sandbox. The core Wayland protocol gives a client nothing of
  the other clients' input or windows; what extensions of a compositor
  allow depends on that compositor. Under Broadway it has no display
  socket at all. Checked on 2026-12-15 (SEC-01.5).
- **`/etc`, `/usr` and the fonts, read only**, and a private `/tmp`.
- **The session bus through the proxy**, limited to what WebKit allows.
- **No network** of its own, no home directory, no profile, no
  `/run/user`, no other process.

The network process is outside all of this. It reads what sites send
(HTTP, TLS, cookies) with the full access of the account. That is
WebKitGTK's design and the browser cannot change it; the threat model
counts it as part of the trusted base.

## What a page can reach

Checked by two browser tests and a smoke scenario with a page opened from
a local file and a page served by a web server on loopback. "Refused"
means the engine or the [navigation policy](navigation-policy.md) stopped
it.

| The page tries to | From a local file (`file:`) | From a web page |
| --- | --- | --- |
| Read a file with `fetch` or `XMLHttpRequest`, in its own directory or elsewhere | Refused: a local page is a site of its own | Refused |
| Run a script from a file elsewhere (`<script src>`) | **Runs.** A file that is a script can be read this way, as in other browsers | Refused |
| Use a style sheet from a file | Not checked | Refused |
| Start a worker from a file | Refused | Refused |
| Show a file in a frame | Shown, and the page cannot read it | Refused: nothing loads |
| Follow a link to a file | Followed: the tab shows the file, and the page that linked it is gone | Refused |
| Download a file through a link (`download`) | Not a download: the tab shows the file | Refused, nothing is saved |
| Show a page of the browser (`bitter:`) in a frame, or read it with `fetch` | Refused: the frame stays empty, and an action in the address does nothing | Refused |
| Follow a link to a page of the browser | Refused, with the notice "Web pages cannot open browser pages." | Refused |
| Open a window without a click | Refused | Refused |
| Send a request to a server on loopback | **Sent.** The answer is read only when that server allows it (CORS) | **Sent**, to another port as to any other site; the answer is read only when that server allows it |

Two of these are worth knowing when opening a downloaded HTML file:

- It can run scripts from anywhere in the file system and show any file
  in a frame or in the tab. It cannot read what it shows.
- Like every web page, it can send requests to services that listen on
  this machine. A local service that acts on a request without checking
  where it came from is exposed to every page in every browser.

## Results

One row per configuration the probe was run on. "Every layer" means all
ten layers above on every web process.

| Configuration | Architecture | Display | WebKitGTK | bubblewrap | Result | Date and where |
| --- | --- | --- | --- | --- | --- | --- |
| Build from this repository, Arch Linux | x86-64 | X11 (Xvfb) | 2.54.4 | 0.13.1 | Every layer | 2026-12-12, development machine |
| `.deb` 0.9.0, Debian 13 | x86-64 | X11 (Xvfb) | 2.54.3 | 0.12.0 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| `.deb` 0.9.0, Ubuntu 26.04 | x86-64 | X11 (Xvfb) | 2.52.6 | 0.11.1 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| `.deb` 0.9.0, Linux Mint 23 image | x86-64 | X11 (Xvfb) | 2.52.6 | 0.11.1 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| `.rpm` 0.9.0, Fedora 44 | x86-64 | X11 (Xvfb) | 2.54.3 | 0.12.0 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| pacman package 0.9.0, Arch Linux | x86-64 | X11 (Xvfb) | 2.54.4 | 0.13.1 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| Portable archive 0.9.0, openSUSE Tumbleweed | x86-64 | X11 (Xvfb) | 2.54.4 | 0.13.1 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| `.rpm`, Fedora Rawhide | x86-64 | X11 | | | Not run yet | *Packages* workflow |
| `.deb`, `.rpm` and portable archive | aarch64 | X11 | | | Not run yet | *Packages* workflow |
| `.deb` on a real Ubuntu 26.04 kernel (AppArmor limits user namespaces) | x86-64 | X11 | | | Not run yet | *Packages* and *CI* workflows, on the runner itself |
| Flatpak | both | | | | Not checked | SEC-01.4 |
| Build from this repository, Arch Linux | x86-64 | X11 (Xvfb) | 2.54.5 | 0.13.1 | Every layer | 2026-12-15, development machine; *CI*, job *Rust checks and coverage* |
| Build from this repository, Arch Linux | x86-64 | Wayland (Weston 15.0.1, headless) | 2.54.5 | 0.13.1 | Every layer | 2026-12-15, development machine; *CI*, job *Tests on Wayland* |
| Build from this repository, Arch Linux | x86-64 | Broadway (`gtk4-broadwayd`) | 2.54.5 | 0.13.1 | Every layer | 2026-12-15, development machine; *CI*, job *Tests on Wayland* |

The three display rows of 2026-12-15 used GTK 4.24.2 and libadwaita
1.10.0. The sandbox is the same on each display: WebKit makes it, not the
display server. Only the display's socket differs, as described above.
On the CI runner (Ubuntu 26.04) the versions are those of its packages,
including Weston 14.

The containers ran on the development machine's kernel (7.3.8, Arch), so
they show each distribution's WebKitGTK, bubblewrap and package, not its
kernel policy. The rows marked "Not run yet" are filled from the first run
of the workflows.

Two negative controls, both on 2026-12-12, show that the probe fails when
it should:

- With WebKit's own switch that turns the sandbox off set in the
  environment, and before the browser dropped that variable, the probe
  reported every layer missing on every web process and ended with
  status 1. Since the browser drops it, the same run reports every layer,
  and continuous integration repeats it.
- In a container with the usual confinement, bubblewrap could not make a
  namespace, the browser of version 0.9.0 ended (status -5) before a page
  loaded, and the probe failed with "the browser exited".

## Findings

Found while writing the probe, on 2026-12-12.

| Finding | State |
| --- | --- |
| A variable of the environment turned WebKit's sandbox off, and the browser passed it on: pages ran unconfined and nothing said so | Fixed: the browser drops it at start and logs a warning |
| Where bubblewrap cannot make namespaces, the browser ended with a trap (status -5), without a window or a word | Fixed: it explains and ends with status 1, before it opens a profile |
| A web process could write to the whole cache directory of the account | Fixed: only a registry directory of the browser's own. The cause is in WebKit's launcher and is worth a report upstream (SEC-01.7) |
| The network process is not confined | Not the browser's to change; stated in the [threat model](threat-model.md) |
| A web process has the sound, camera and graphics devices whatever a site was allowed | Not the browser's to change; the browser decides what a page may use |
| The portable archive installed on a system without a font, where GTK then ends with a segmentation fault | Fixed: its installer says so and stops |
| Root in a container with `systempaths=unconfined` changes kernel settings of the host | The check was rewritten; see the warning below |

## Running the checks

```sh
# The probe's own logic, against made-up process trees.
python3 scripts/sandbox-probe.py --self-test

# A build of this checkout, or any installed bitter-ui.
cargo build -p bitter-ui --locked
scripts/headless-session.sh -- python3 scripts/sandbox-probe.py target/debug/bitter-ui \
  --label "development build" --json sandbox-probe.json
python3 scripts/sandbox-probe.py --summarize sandbox-probe.json

# The same on a Wayland compositor (needs weston) and on Broadway
# (needs gtk4-broadwayd, in libgtk-4-bin on Debian and Ubuntu).
scripts/headless-session.sh --wayland -- python3 scripts/sandbox-probe.py target/debug/bitter-ui
scripts/headless-session.sh --broadway -- python3 scripts/sandbox-probe.py target/debug/bitter-ui

# What a page can reach.
GTK_A11Y=none GDK_BACKEND=x11 GSK_RENDERER=cairo \
  scripts/headless-session.sh -- cargo test -p bitter-ui --locked sandbox_tests
```

The probe ends with status 0 when every layer is present, 1 when one is
missing or cannot be read, and 2 when it could not run. It starts the
browser with a profile, a home directory and a runtime directory of its
own and removes them. A Wayland or Broadway socket is named relative to
the runtime directory, so the probe links the session's socket into the
browser's runtime directory under the same name. WebKit follows the link,
so the web process sees both paths.

An installed package is checked in a container of its distribution:

```sh
packaging/linux/probe-in-container.sh debian:trixie deb 0.9.0 "$PWD/pkgs" report.json
```

The script installs the package as root in a container with the usual
confinement, keeps the result as an image, and then starts the browser as
a user that is not root in a second container with:

```
--security-opt seccomp=unconfined --security-opt systempaths=unconfined
--security-opt apparmor=unconfined
```

bubblewrap needs them, because it makes namespaces and mounts `/proc`,
which a container forbids by default. On a host with AppArmor, such as
Ubuntu and the CI runners, Docker's default profile refuses every mount
(`bwrap: Failed to make / slave: Permission denied`); on a host without
AppArmor the third option changes nothing. The CI job also sets
`kernel.apparmor_restrict_unprivileged_userns=0` on its disposable runner,
because Ubuntu restricts the user namespaces of programs that AppArmor
does not confine. They loosen the container, not the
browser: without them the web process does not start at all. Nothing here,
and no job in continuous integration, runs the browser with its sandbox
off.

> **Never run anything as root in a container with
> `systempaths=unconfined`.** The option makes `/proc/sys` writable, and
> most of it is the host's, not the container's. On 2026-12-12 the first
> form of this check installed the packages as root with both options:
> the distributions' package scripts set `kernel.core_pattern`,
> `kernel.sysrq` and `vm.max_map_count` of the development machine, and
> core dumps of that machine went to files in the working directory
> instead of `systemd-coredump` until the values were put back. That is
> why the check has two steps, why the second starts as the user `probe`
> (who cannot write there), and why the script compares the host's kernel
> settings before and after and fails when one changed.

In continuous integration:

- *CI*, job *Rust checks and coverage*: the self-test, the browser tests
  and the probe on the build under X11 (Xvfb), on the Ubuntu runner
  itself.
- *CI*, job *Tests on Wayland*: the probe on the build under Wayland
  (Weston) and under Broadway, with both reports as an artifact.
- *Packages*, job *sandbox*: `probe-in-container.sh` for every native
  package on its distributions and both architectures, with the report in
  the job summary and as an artifact. It is part of the required
  *Packages result*.
- *Packages*, job *smoke*: the page boundaries in
  `scripts/daily-smoke.py`, and the probe on the installed `.deb` on the
  Ubuntu runner itself.

## How it is tested

- `sandbox::tests`: a bubblewrap that refuses is reported with its own
  words, one that works is asked for the namespaces of a sandbox, and the
  registry file is in a private directory of the browser.
- `sandbox_refusal` in `scripts/daily-smoke.py`: with a `bwrap` that
  refuses first on the search path, the browser prints the explanation,
  ends with status 1 and opens no profile. Checked once by hand against
  the real thing, on 2026-12-12: started where the system forbids new
  namespaces (`systemd-run --user -p RestrictNamespaces=yes`), the
  browser ended with status 1 and bubblewrap's "No permissions to create a
  new namespace".
- *CI* runs the probe a second time with WebKit's switch set and expects
  every layer.
- `scripts/sandbox-probe.py --self-test`: each layer removed from a
  made-up process tree fails the probe by name; a value that cannot be
  read fails; a browser without a web process fails.
- `window::sandbox_tests::a_local_page_reads_no_other_file_and_opens_no_browser_page`
  and `window::sandbox_tests::a_web_page_loads_nothing_from_the_file_system`:
  every row of the table above, in the real window on a temporary
  profile.
- `page_boundaries` in `scripts/daily-smoke.py`: the same attempts against
  the built or installed browser, with the files to steal in the test
  home directory.
