# Sandbox and page boundaries

What confines the processes that run web pages in Bitter Browser, what a
page can still reach, and how each statement is checked. This is the
evidence for SEC-01 in the [task list](../TASKS.md); the
[threat model](threat-model.md) says which threats it answers.

## Decision by configuration

On 2026-12-18 we reviewed the [native package reports](https://github.com/bernardopg/bitter-browser/actions/runs/49677012022)
and the Flatpak runs below. A passing probe verifies confinement for the
measured configuration. Product support also requires the
[release contract](support.md#matrix).

| Configuration | Sandbox decision | Limit |
| --- | --- | --- |
| Debian 13 and Ubuntu 26.04 deb, Fedora 44 rpm, Tumbleweed archive and Arch on x86-64 and aarch64, Mint 23 on x86-64 | Supported | Installed under X11. Wayland uses the same launcher, verified separately on Weston. |
| Development build on X11 and Wayland, Broadway for headless use, Rawhide rpm | Supported for testing | No release support. The X11 and Wayland sockets remain reachable. |
| GNOME 51 bundle with working nested sandbox on both architectures | Fixed in the test environment and verified | Remains test-only pending portal testing and a supported update path. |
| Flatpak portal cannot find the installation or cannot create a nested sandbox | Refused for supported use | WebKit can silently lose the inner boundary. The probe rejects this case. The application itself cannot guarantee refusal here. |
| Native user namespaces or bubblewrap startup denied | Refused | The startup probe stops before opening a profile when namespace creation fails. |

Do not infer support for unmeasured combinations. The CI runner allows
namespace creation for the probe. A passing report there cannot certify
the default AppArmor policy of every Ubuntu desktop.

## The processes

| Process | Runs | Confined by |
| --- | --- | --- |
| `bitter-ui`, the browser | The window, the profile, the navigation policy, permission answers | Nothing: it is the person's program, with their account's access |
| `WebKitWebProcess`, one or more per site | Pages: HTML, scripts, layout, media decoding | bubblewrap, a seccomp filter and a bus proxy; see the layers below. Inside the Flatpak, a sandbox that Flatpak makes for it |
| `WebKitNetworkProcess`, one per profile session | HTTP, TLS, cookies, cache, web storage on disk | **Nothing.** WebKitGTK does not sandbox its network process: it has the namespaces, the file system and the session bus of the browser. Inside the Flatpak that is the application sandbox |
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

## Inside the Flatpak

In the Flatpak there are two sandboxes. The **application sandbox** holds
the browser and its network process, with the permissions of the
manifest (`flatpak/br.com.bebitterbebetter.browser.Bitter.json`). Each
**web process** gets a sandbox of its own inside it. A Flatpak cannot run
bubblewrap itself, so WebKitGTK asks Flatpak's portal for that sandbox:
the browser starts `flatpak-spawn --sandbox --no-network --expose-pids
--watch-bus` with the flags `share-gpu`, `share-display`, `share-sound`,
`allow-a11y` and `allow-dbus`, and the portal starts the web process on
the host through `flatpak run --sandbox`, with the host's bubblewrap. The
web process gets none of the application's files or permissions except
what those flags name, and never the network.

**When the portal cannot make that sandbox, WebKitGTK starts the web
process without one.** At its first web process WebKitGTK runs
`flatpak-spawn --sandbox --directory=/ --sandbox-expose-path-ro-try=/this_path_doesnt_exist echo`
(`isFlatpakSpawnUsable` in `ProcessLauncherGLib.cpp`). If that fails, it
prints "flatpak-spawn --sandbox is not usable. Sandboxed processes will be
spawned without a sandbox." and starts every web process as a plain child
of the browser: inside the application sandbox only, with the browser's
mount, PID and network namespaces, its files (the profile included) and
its session bus. Nothing else tells the person or the browser.

One cause is known, found on 2026-12-16. Flatpak's portal (`flatpak-portal`,
started by the session bus) runs `flatpak run --sandbox`, which finds the
application by its installation. Before Flatpak 1.15.6 (stable: 1.16.0)
it does so with the portal's own environment; from then on with the
environment of the `flatpak run` that started the browser (Flatpak's
NEWS: "For subsandboxes started by flatpak-portal, inherit environment
variables from the `flatpak run` that started the original instance",
#5278). With Flatpak 1.14, when the session's environment points at
another user installation than the browser was started with
(`FLATPAK_USER_DIR`, `XDG_DATA_HOME` or `HOME` set differently),
`flatpak run` answers "app/br.com.bebitterbebetter.browser.Bitter/… not
installed" and every web process runs without a sandbox of its own. An
installation from Flathub in `~/.local/share/flatpak` or
`/var/lib/flatpak`, started from a session whose environment was not
changed, finds the same installation: Flatpak 1.14.6 then gives every
layer (checked in an Ubuntu 24.04 container). So the sandbox of a web
process needs host Flatpak 1.16.0 or later, or Flatpak 1.14 with the same
installation in the session's environment and the browser's. Any other
failure of the portal (no `flatpak-portal`, a host older than 1.5.2, which
WebKit names as its floor) ends the same way. The probe runs WebKit's test
itself, prints what it answered, and fails on it and on WebKit's warning
in the browser's log; the open questions are in the
[backlog](../BACKLOG.md).

`scripts/sandbox-probe.py --flatpak` checks both, from outside, on the
installed application. Checked by hand on 2026-12-16 with Flatpak 1.18.6,
bubblewrap 0.13.1 and the GNOME 51 runtime (WebKitGTK 2.54.4) on Arch
Linux, x86-64, under X11: every layer of both.

### The application sandbox

| Layer | What the probe reads |
| --- | --- |
| Runs in a Flatpak sandbox | `/.flatpak-info` exists in the browser's file system |
| User, mount and PID namespaces | Each differs from the probe's, on the host |
| Seccomp filter, no new privileges | `Seccomp: 2`, `NoNewPrivs: 1` |
| Home directory hidden | The probe's canary file does not exist there. The account's home does not exist either, or holds only the empty directories down to Flatpak's user installation, which is itself empty: Flatpak hides that installation (`FLATPAK_USER_DIR`, by default `~/.local/share/flatpak`) with an empty directory at its path, and bubblewrap creates the directories above it (`flatpak-context.c`, "Hide the flatpak dir by default"). Any file, link or other directory there fails the probe |
| Session bus proxied | Its bus socket is Flatpak's proxy, not the session bus, which does not exist there |
| Permissions | `flatpak info --show-permissions` gives exactly the manifest's `finish-args`, and each has a reason in the table below |

The network namespace is the host's: the network process needs it. The
browser can write to its own data in `~/.var/app/br.com.bebitterbebetter.browser.Bitter`
and to the downloads directory, and sees no other file of the account.

### The web process inside the Flatpak

The probe checks the same ten layers as on a native install. Five of them
are made differently, and the probe expects that:

| Layer | Inside the Flatpak | Why |
| --- | --- | --- |
| Started through bubblewrap | A bubblewrap of its own, below the application's | Flatpak's portal starts it; WebKit's own bubblewrap command is not used |
| User namespace | **The application's**, in which the web process holds no capability (`CapEff` is 0); never the host's | Flatpak places the web process in the browser's PID namespace (`--expose-pids`), so WebKit can follow it, and for that it joins the application's user namespace. The probe checks both conditions instead of a namespace of its own |
| Seccomp filter | Flatpak's filter | WebKit's own filter is not added there. The probe reads `Seccomp: 2`, as on a native install |
| Session bus proxied | `/run/flatpak/bus`, the same path as the browser's, but a proxy of its own that lets it reach portals only | The probe compares the sockets the two paths are, not the addresses |
| Home directory hidden | As in the application sandbox: the empty directories down to the hidden user installation may be there, nothing else | `flatpak run --sandbox` hides the installation the same way. On a native install the home directory must not exist at all |

What a web process reaches there, read on 2026-12-16:

- **Files:** the runtime (`/usr`) and the application (`/app`), read only.
  Nothing of the account's home and nothing of the application's data,
  cache or downloads: everything it can write is a temporary file system
  of its own. The GStreamer registry and the media keys directory of a
  native install are not there.
- **Devices:** `/dev/dri` (the `share-gpu` flag), `/dev/snd` (with the
  sound socket) and `/dev/udmabuf` and `/dev/ntsync` where the machine has
  them. No camera device: a camera goes through the camera portal.
- **The display, the sound server and the accessibility bus:** the X11 or
  Wayland socket, PulseAudio's socket and a proxy of the accessibility bus,
  from the flags above.
- **The host's IPC namespace**, because the application has
  `--share=ipc`; on a native install the web process shares it too.
- **No network** of its own, no other process outside its sandbox.

### Permissions of the manifest

Every permission of the manifest, with the reason it is there. The probe
fails when the installed application has a permission this table does not
name, and its self-test fails when the manifest has one without a reason
here. Checked on 2026-12-16; none could be removed without losing a
feature.

| Permission | Needed for | Decision |
| --- | --- | --- |
| `--share=network` | The network process fetches every page. Web processes do not get it (`--no-network`) | Kept |
| `--share=ipc` | X11's shared memory extension (MIT-SHM), which GTK, cairo and Mesa use under X11. Flatpak's linter refuses X11 without it (`finish-args-x11-without-ipc`). Web processes inherit it; on a native install they share the host's IPC namespace as well | Kept |
| `--socket=wayland` | Showing the window on a Wayland desktop | Kept |
| `--socket=fallback-x11` | Showing the window on an X11 desktop. Flatpak gives the X11 socket only where there is no Wayland, so a Wayland session never has both. Flatpak before 1.17 stores it as `x11` and `fallback-x11` (so that a Flatpak that does not know `fallback-x11` still gives X11), and `flatpak info --show-permissions` then lists both; every Flatpak that knows `fallback-x11` lets it decide. The probe accepts `x11` only next to `fallback-x11`, and only while the manifest asks for `fallback-x11` alone | Kept |
| `--device=dri` | The graphics card: GTK's renderer, WebKit's accelerated compositing, WebGL and video decoding. Web processes get it through `share-gpu` | Kept |
| `--socket=pulseaudio` | Sound of pages, and the microphone a site asks for, which the browser grants per site. It also brings `/dev/snd` | Kept |
| `--filesystem=xdg-download` | Downloads are saved straight to the downloads directory unless the person chose to be asked, and the downloads list opens them there. Read and write to that directory only; web processes do not see it | Kept |
| `--talk-name=org.freedesktop.secrets` | The key of a profile protected by the system keyring (`crates/bitter-ui/src/keyring.rs` speaks the Secret Service API). This reaches every item of an unlocked keyring: the widest permission of the manifest. The Secret portal would give the browser a secret of its own instead; recorded in the [backlog](../BACKLOG.md) | Kept |

These need no permission of the manifest:

- **The file chooser** (asking where to save, uploads, importing): GTK
  uses the file chooser portal, and the document portal gives the browser
  the chosen file only. `portal_file_chooser` in `scripts/daily-smoke.py`
  checks it on the installed bundle: a page gets a file that the sandbox
  cannot read before it is chosen.
- **Printing** through the print portal, **notifications** through the
  notification portal, and **opening a downloaded file or its folder**
  through the portal that opens files.
- **The camera**, which WebKit asks for through the camera portal.
- **The automation socket.** `bitter-cli agent` and the MCP server find
  the browser in `$XDG_RUNTIME_DIR/app/br.com.bebitterbebetter.browser.Bitter/bitter-browser`,
  the part of the runtime directory that Flatpak shares between the
  application's instances and the host.
- **The keyring's own unlock dialog**, which the keyring daemon shows.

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
| Local 0.9.2 development build, Arch Linux | x86-64 | X11 (Xvfb) | 2.54.5 | 0.13.1 | Every layer on both web processes | 2026-12-18, headless session |
| Local 0.9.2 development build, Arch Linux | x86-64 | Wayland (Weston) | 2.54.5 | 0.13.1 | Every layer on both web processes | 2026-12-18, headless session |
| Local 0.9.2 development build, Arch Linux | x86-64 | Broadway | 2.54.5 | 0.13.1 | Every layer on both web processes | 2026-12-18, headless session |
| Build from this repository, Arch Linux | x86-64 | X11 (Xvfb) | 2.54.4 | 0.13.1 | Every layer | 2026-12-12, development machine |
| `.deb` 0.9.0, Debian 13 | x86-64 | X11 (Xvfb) | 2.54.3 | 0.12.0 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| `.deb` 0.9.0, Ubuntu 26.04 | x86-64 | X11 (Xvfb) | 2.52.6 | 0.11.1 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| `.deb` 0.9.0, Linux Mint 23 image | x86-64 | X11 (Xvfb) | 2.52.6 | 0.11.1 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| `.rpm` 0.9.0, Fedora 44 | x86-64 | X11 (Xvfb) | 2.54.3 | 0.12.0 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| pacman package 0.9.0, Arch Linux | x86-64 | X11 (Xvfb) | 2.54.4 | 0.13.1 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| Portable archive 0.9.0, openSUSE Tumbleweed | x86-64 | X11 (Xvfb) | 2.54.4 | 0.13.1 | Every layer | 2026-12-12, `probe-in-container.sh` on the development machine |
| deb 0.9.0, Debian 13 | x86-64 | X11 | 2.54.3 | 0.12.0 | Every layer | 2026-12-15, Packages artifact 16945960147 |
| deb 0.9.0, Ubuntu 26.04 | x86-64 | X11 | 2.52.6 | 0.11.1 | Every layer | 2026-12-15, Packages artifact 16945566027 |
| rpm 0.9.0, Fedora Rawhide | x86-64 | X11 | 2.54.3 | 0.13.1 | Every layer | 2026-12-15, Packages artifact 16945545184 |
| deb 0.9.0, Mint 23 | x86-64 | X11 | 2.52.6 | 0.11.1 | Every layer | 2026-12-15, Packages artifact 16945295612 |
| deb 0.9.0, Debian 13 | aarch64 | X11 | 2.54.3 | 0.12.0 | Every layer | 2026-12-15, Packages artifact 16945261023 |
| deb 0.9.0, Ubuntu 26.04 | aarch64 | X11 | 2.52.6 | 0.11.1 | Every layer | 2026-12-15, Packages artifact 16945255697 |
| rpm 0.9.0, Fedora 44 | aarch64 | X11 | 2.54.3 | 0.12.0 | Every layer | 2026-12-15, Packages artifact 16944562820 |
| deb 0.9.0, Ubuntu 26.04 runner kernel | x86-64 | X11 | 2.52.6 | 0.11.1 | Every layer | 2026-12-15, Packages artifact 16943974350 |
| rpm 0.9.0, Fedora 44 | x86-64 | X11 | 2.54.3 | 0.12.0 | Every layer | 2026-12-15, Packages artifact 16943499271 |
| tarball 0.9.0, Tumbleweed | aarch64 | X11 | 2.54.4 | 0.13.1 | Every layer | 2026-12-15, Packages artifact 16943304397 |
| tarball 0.9.0, Tumbleweed | x86-64 | X11 | 2.54.4 | 0.13.1 | Every layer | 2026-12-15, Packages artifact 16943284262 |
| pacman 0.9.0, Arch | x86-64 | X11 | 2.54.5 | 0.13.1 | Every layer | 2026-12-15, Packages artifact 16943234683 |
| pacman 0.9.3, Arch Linux ARM | aarch64 | X11 | 2.54.5 | 0.13.1 | Every layer | 2026-12-22, ubuntu-24.04-arm and ubuntu-26.04-arm runners, Actions run 51154589649 |
| Flatpak bundle (GNOME 51 runtime), Arch Linux host, Flatpak 1.18.6 | x86-64 | X11 (Xvfb) | 2.54.4 | 0.13.1 | Every layer of the application sandbox and of each web process | 2026-12-16, development machine, user installation in a temporary directory |
| Flatpak bundle, Ubuntu 26.04 runner, Flatpak 1.16.6 | x86-64 | X11 (Xvfb) | 2.54.4 | 0.11.1 | Every layer of the application sandbox and of each web process. The first run failed the application on the home directory and on `--socket=x11`, both misread by the probe ([Inside the Flatpak](#inside-the-flatpak)) | 2026-12-16, *Packages* runs 49727907131 (first) and 49734206664 |
| Flatpak bundle, Ubuntu 24.04 runner, Flatpak 1.14.6 | aarch64 | X11 (Xvfb) | 2.54.4 | 0.9.0 | **No sandbox of its own for any web process**: WebKit's test of `flatpak-spawn --sandbox` failed (the portal looked in the test session's installation) | 2026-12-16, *Packages* run 49727907131; the job moved to Ubuntu 26.04 |
| Flatpak bundle built on the development machine, Ubuntu 24.04 container, Flatpak 1.14.6 | x86-64 | X11 (Xvfb) | 2.54.4 | 0.9.0 | The same failure, "not installed"; every layer once `FLATPAK_USER_DIR` named the installation for the whole session | 2026-12-16, container on the development machine, as a user that is not root |
| The same bundle, Ubuntu 26.04 container, Flatpak 1.16.6, installation in `~/.local/share/flatpak` | x86-64 | X11 (Xvfb) | 2.54.4 | 0.11.1 | Every layer of the application sandbox and of each web process | 2026-12-16, container on the development machine, as a user that is not root |
| Flatpak bundle, Ubuntu 26.04 runner, Flatpak 1.16.6 | aarch64 | X11 (Xvfb) | 2.54.4 | 0.11.1 | Every layer of the application sandbox and of each web process | 2026-12-16, *Packages* run 49734206664 |
| Build from this repository, Arch Linux | x86-64 | X11 (Xvfb) | 2.54.5 | 0.13.1 | Every layer | 2026-12-15, development machine; *CI*, job *Rust checks and coverage* |
| Build from this repository, Arch Linux | x86-64 | Wayland (Weston 15.0.1, headless) | 2.54.5 | 0.13.1 | Every layer | 2026-12-15, development machine; *CI*, job *Tests on Wayland* |
| Build from this repository, Arch Linux | x86-64 | Broadway (`gtk4-broadwayd`) | 2.54.5 | 0.13.1 | Every layer | 2026-12-15, development machine; *CI*, job *Tests on Wayland* |

The three display rows of 2026-12-15 used GTK 4.24.2 and libadwaita
1.10.0. The sandbox is the same on each display: WebKit makes it, not the
display server. Only the display's socket differs, as described above.
On the CI runner (Ubuntu 26.04) the versions are those of its packages,
including Weston 14.

The local containers ran on the development machine's kernel (7.3.8, Arch), so
they show each distribution's WebKitGTK, bubblewrap and package, not its
kernel policy.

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
| A web process could write to the whole cache directory of the account | Fixed: only a registry directory of the browser's own. The cause is in WebKit's launcher and is documented here for an upstream report |
| The network process is not confined | Not the browser's to change; stated in the [threat model](threat-model.md) |
| A web process has the sound, camera and graphics devices whatever a site was allowed | Not the browser's to change; the browser decides what a page may use |
| The portable archive installed on a system without a font, where GTK then ends with a segmentation fault | Fixed: its installer says so and stops |
| Root in a container with `systempaths=unconfined` changes kernel settings of the host | The check was rewritten; see the warning below |
| Inside the Flatpak, the browser can read every item of an unlocked keyring (`--talk-name=org.freedesktop.secrets`) | Open: the Secret portal would avoid it; in the [backlog](../BACKLOG.md) (found 2026-12-16) |
| Inside the Flatpak, when `flatpak-spawn --sandbox` fails WebKitGTK starts every web process without a sandbox of its own and only prints a warning. With Flatpak 1.14 it fails when the session's environment finds the application in another installation; it did on the aarch64 runner (Ubuntu 24.04) | Open, in the [backlog](../BACKLOG.md): what the browser should do is the owner's decision. The probe fails on it; *Packages* runs on Flatpak 1.16 (found 2026-12-16) |
| Inside the Flatpak, in a locale the runtime does not have, `flatpak-spawn` refuses its arguments, every web process fails and the browser aborts. Flatpak sets `PS1` with a character outside ASCII, WebKit passes the environment on, and without the locale the arguments are read as ASCII | Open, in the [backlog](../BACKLOG.md) (found 2026-12-16 in a test installation without the Locale extension; the probe runs in `C.UTF-8`) |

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

# The installed Flatpak (the application sandbox, each web process and
# the permissions). The probe looks for a user installation in
# ~/.local/share/flatpak of the account, because the session hides
# XDG_DATA_HOME; FLATPAK_USER_DIR names another one. With Flatpak 1.14
# export FLATPAK_USER_DIR before the session starts, so that Flatpak's
# portal, which the session's bus starts, finds the same installation.
scripts/headless-session.sh -- python3 scripts/sandbox-probe.py --flatpak \
  --label "Flatpak" --json sandbox-probe-flatpak.json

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

The removal test uses a third container from the installed image with
normal Docker confinement. Only the probe needs relaxed options.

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

- *CI*, jobs *Lint, audit and coverage* and *X11 integration and sandbox*: the self-test, the browser tests
  and the probe on the build under X11 (Xvfb), on the Ubuntu runner
  itself.
- *CI*, job *Tests on Wayland*: the probe on the build under Wayland
  (Weston) and under Broadway, with both reports as an artifact.
- *Packages*, jobs *verify-linux*, *verify-rpm* and *verify-arch*: `probe-in-container.sh` for every native
  package on its distributions and both architectures, with the report in
  the job summary and as an artifact. These jobs run every night, for a
  release and on pull requests that change how packages are made ([what
  runs when](ci-release.md#what-runs-when)).
- *Packages*, job *Flatpak bundle*: the probe with `--flatpak` on the
  installed bundle, on x86-64 and aarch64, both on Ubuntu 26.04 runners
  (Flatpak 1.16), with the report in the job summary and as an artifact.
  The x86-64 bundle is built and probed on every pull request that changes
  code, as part of the required *Packages result*.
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
  read fails; a browser without a web process fails. The same for a
  made-up Flatpak tree, the application sandbox and the permissions;
  Flatpak's hidden installation in a real directory tree (only empty
  directories pass); `x11` next to `fallback-x11`; WebKit's test of
  `flatpak-spawn` and its warning; and every `finish-args` entry of the
  manifest must have a reason in the table of permissions above.
- `window::sandbox_tests::a_local_page_reads_no_other_file_and_opens_no_browser_page`
  and `window::sandbox_tests::a_web_page_loads_nothing_from_the_file_system`:
  every row of the table above, in the real window on a temporary
  profile.
- `page_boundaries` in `scripts/daily-smoke.py`: the same attempts against
  the built or installed browser, with the files to steal in the test
  home directory.
