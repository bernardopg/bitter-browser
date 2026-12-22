# Profiles and local data

A **profile** is one person's browser: settings, history, bookmarks, open
tabs, sidebar folders, quick-access pins, site permissions, sign-ins and
site data. Every installation has the profile **Default**; more are made in
**Profiles** (main menu, the command palette, or the button at the foot of
the sidebar). One profile is open at a time, and switching replaces the
window.

Everything the browser itself stores for a profile is in encrypted
databases below `~/.config`. Website data that the engine stores is kept
apart per profile but cannot be encrypted by the browser; see
[What is not encrypted](#what-is-not-encrypted).

## Where things are

The browser uses the XDG directories given to the process, including
Flatpak's application-specific ones. `<id>` is `default` or a generated id
such as `p-3fa81c02d9e4`.

| Location | Contents | Encrypted |
| --- | --- | --- |
| `$XDG_CONFIG_HOME/bitter-browser/profiles.json` | The list of profiles: id, name, color, how each key is protected, and the profile used last | No |
| `$XDG_CONFIG_HOME/bitter-browser/keyring-id` | A random identifier that tells this configuration directory's keys apart in the system keyring. It is not a secret, but the keyring keys are found through it: keep it with the databases | No |
| `$XDG_CONFIG_HOME/bitter-browser/profiles/<id>/vault.db` | Settings, session (tabs, folders, pins), zoom levels, site permissions and blocking exceptions, download list | Yes |
| `$XDG_CONFIG_HOME/bitter-browser/profiles/<id>/history.db` | History and its search index | Yes |
| `$XDG_CONFIG_HOME/bitter-browser/profiles/<id>/bookmarks.db` | Bookmarks | Yes |
| `$XDG_CONFIG_HOME/bitter-browser/profiles/<id>/key` | The key, only for a profile protected by a key file | No (it is the key) |
| `$XDG_DATA_HOME/bitter-ui/` and `$XDG_CACHE_HOME/bitter-ui/` | Website data and cache of the **Default** profile (the directories of earlier versions) | No |
| `$XDG_DATA_HOME/bitter-browser/profiles/<id>/web/` and `$XDG_CACHE_HOME/bitter-browser/profiles/<id>/web/` | Website data and cache of every other profile | No |
| `$XDG_CACHE_HOME/bitter-browser/removed/` | The emptied disk cache directories of profiles removed while the browser ran. The engine watches them until the browser ends, so the next start removes them, with anything the engine wrote again for those profiles | No |
| `$XDG_CACHE_HOME/bitter-browser/gstreamer-1.0/` | The media library's list of its plug-ins, shared by all profiles. It holds no browsing data and is made again when removed | No |
| `$XDG_DATA_HOME/bitter-browser/filter-lists/` | Downloaded EasyList and EasyPrivacy, shared by all profiles | No (public data) |
| GSettings `br.com.bebitterbebetter.browser.Bitter` | Window size and maximized state | No |
| XDG download directory | Downloaded files | No |

### In the Flatpak

There the XDG directories are below
`~/.var/app/br.com.bebitterbebetter.browser.Bitter/`, and nothing the
browser stores is outside it except downloads:

| Location below that directory | Contents |
| --- | --- |
| `config/bitter-browser/` | `$XDG_CONFIG_HOME/bitter-browser/` of the table above: the list of profiles and the encrypted databases |
| `config/glib-2.0/settings/keyfile` | The GSettings values (window size), which are in dconf elsewhere |
| `data/bitter-ui/`, `data/bitter-browser/` | `$XDG_DATA_HOME/…`: cookies, website storage, tracking prevention, other profiles and filter lists |
| `cache/bitter-ui/`, `cache/bitter-browser/` | `$XDG_CACHE_HOME/…`: disk cache, cache storage, HSTS, site icons and compiled content filters |
| `cache/gtk-4.0/`, `cache/mesa_shader_cache/`, `cache/fontconfig/`, `.ld.so/` | Caches of GTK, the graphics driver, fonts and Flatpak's library loader. No browsing data |

`scripts/daily-smoke.py --flatpak` checks this on every build of the
bundle (scenario `data_on_disk`). A page that writes a cookie, local
storage, IndexedDB and cache storage leaves its name in several of these
files. The same page in a private tab leaves it in none, and neither does
the first page after [clearing](#what-clearing-leaves).

### What clearing leaves

*Clear Browsing Data* with every box ticked removes the history, the closed
tabs of the window, the finished downloads of the list, and what the engine
keeps for sites: cookies, local and session storage, IndexedDB, cache
storage, service workers, tracking prevention records, the salts of device
identifiers, the list of sites that asked for HTTPS only (HSTS), the site
icons and the disk cache. A site that is open in a tab can store data again,
also when the next start restores the tab.

For a time range, four of these are not limited to the range, because the
engine cannot tell the age of an entry: the icons and the disk cache are
removed completely, as is the download list, and the cookies are those of
the sites visited in the range. Icons come back with the next visit.

Two traces go a moment later. The engine's databases keep deleted rows in
their journal until the browser closes. For a site that is open while its
data is cleared, the engine keeps a file with the site's address
(`storage/…/origin`), which the browser removes at its next start.

Then these files are left below `$XDG_DATA_HOME/bitter-ui/` and
`$XDG_CACHE_HOME/bitter-ui/` (or the `web/` directories of another
profile), and none of them names a site:

| Left | What it is |
| --- | --- |
| `cookies.sqlite`, `HSTS/hsts-storage.sqlite`, `itp/observations.db`, `icondatabase/WebpageIcons.db` | Databases without entries |
| `resourcemonitorthrottler/ResourceMonitorPersistence.db` | A table of the engine for frames that use too much data. No entry was seen in it |
| `salt` in `storage/`, `CacheStorage/`, `mediakeys/v1/` and `WebKitCache/…/` | Random numbers that the engine mixes into its file names |
| `content-filters/` | The compiled filter lists |
| `profile.lock` | The lock of the profile |

The browser's own encrypted databases keep what clearing does not offer to
remove: bookmarks, open tabs, folders and pins, zoom levels, site
permissions and blocking exceptions. Permissions and exceptions are removed
in Preferences.

The browser test `clearing_leaves_no_site_on_disk` checks this list for
"All time" and for the last hour, and `data_on_disk` checks the Flatpak. A
page's disk cache entry that is written after clearing, which the engine
does up to about 5 seconds after a page loaded, stays until the next time.

### Permissions and locks

Every directory is restricted to its owner (`0700`) and locked while the
browser runs. A second launch on the same D-Bus session activates the
existing window; a separate session on the same directories gets a
profile-in-use error. Lock files are reusable and should stay in place. For
development with an isolated installation, set separate absolute paths for
all three XDG directories and launch in a separate D-Bus session.

## Encryption

The three databases of a profile are [SQLCipher](https://www.zetetic.net/sqlcipher/)
databases: SQLite with every page encrypted with AES-256 and authenticated
with HMAC-SHA512. Without the key a file shows no schema, no addresses and
no titles; it does not even start with SQLite's file header. The code is in
`crates/bitter-core/src/vault.rs`.

Each profile has its own key. The key is protected in one of three ways,
shown next to each profile in **Profiles**:

| Protection | The key | Asked at start | Protects against |
| --- | --- | --- | --- |
| **System keyring** (default) | 256 random bits, stored in the Secret Service (GNOME Keyring, KWallet, KeePassXC) as the item "Bitter Browser profile “name”" | Nothing, once the keyring is unlocked by your login | Someone with the disk, a backup or another user account. Not another program running as you while the keyring is unlocked. |
| **Password** | Derived from your password by SQLCipher (PBKDF2-HMAC-SHA512, 256,000 rounds, a random salt per database). Nothing is stored. | The password, each time the profile is opened | All of the above, and other people or programs using your account without the password |
| **Key file** | 256 random bits in `profiles/<id>/key`, readable only by you | Nothing | Nothing beyond file permissions. An explicit choice for systems without a keyring. |

- A new profile gets a keyring key when a keyring is available. When none
  is, the browser asks for a password before the profile is created, and
  offers the key file as the stated, unprotected alternative.
- **Profiles → Password** sets, changes or removes the password of the
  profile in use. The browser closes the window, re-encrypts the three
  databases with the new key, and opens the profile again. If one database
  cannot be re-encrypted, the ones already changed are changed back and the
  profile keeps its old protection. Removing a password needs a keyring.
- One keyring serves every copy of the browser you run: the system
  package, the Flatpak (which has its own configuration directory) and a
  directory chosen with `XDG_CONFIG_HOME`, each with a profile called
  Default. A keyring item therefore carries three attributes:
  `application` (`br.com.bebitterbebetter.browser.Bitter`), `store` (the
  contents of `keyring-id`) and `profile` (the profile id). One copy never
  reads or replaces the key of another. List the items, without their
  secrets, with
  `secret-tool search --all application br.com.bebitterbebetter.browser.Bitter 2>&1 | grep -v '^secret'`.
- A password must have at least 8 characters. **It cannot be recovered.**
  A forgotten password, or a keyring key that was deleted, leaves the
  profile's history, bookmarks, settings and tabs unreadable for good. The
  browser then says so and never creates a new key over existing data.
  Keep an export ([Backup, export and import](backup.md)) if that matters.
- Keys and passwords are never written to logs, and the browser overwrites
  its own copies of them in memory when they are released.

### What is not encrypted

- **Website data**: cookies, sign-ins, local storage, IndexedDB and the
  cache. WebKit owns these files. They are separate for each profile, so
  profiles do not share sign-ins, but anyone who can read your files can
  read them. Use full-disk encryption if the disk itself must be protected.
- **The list of profiles**: names and the kind of protection, needed before
  any profile is unlocked.
- **Downloaded files**, and files you export.
- Data in memory while the browser runs, and swap.

## Moving from an earlier version

Versions before profiles kept `history.sqlite`, `bookmarks.sqlite`,
`session.json`, `zoom.json`, `downloads.json` and `site-settings.json` in
`$XDG_DATA_HOME/bitter-browser/`, and `config.toml` in
`$XDG_CONFIG_HOME/bitter-browser/`, all unencrypted. The first start with
profiles moves them into the **Default** profile:

1. Each file is copied into the encrypted databases.
2. The copy is checked: every history entry and bookmark must be there, and
   each document must read back identical.
3. Only then is the plain file deleted, with its SQLite journals.

An interrupted move is finished by the next start, without duplicates. A
file that cannot be moved (damaged, or not a regular file) is left where it
was and reported in the window; the rest still moves. Website data stays in
`bitter-ui/`, where the Default profile keeps using it. Deleting a file
does not wipe its old contents from the disk.

## Inspecting a profile

Scripts cannot read an encrypted profile from its files. The browser prints
parts of one as JSON:

```sh
bitter-ui --inspect-profile session            # the profile used last
bitter-ui --profile Work --inspect-profile history
bitter-ui --inspect-profile profiles           # the list, no key needed
```

`WHAT` is one of `session`, `history`, `bookmarks`, `zoom`, `downloads`,
`site-settings`, `config` or `profiles`. The command uses the profile's own
key from the keyring or the key file, reads only, and works while the
browser runs. A profile protected by a password is refused: its key exists
only while you type it.

`--profile NAME` also starts the browser with that profile instead of the
last one used, when no window is open yet.

## Test harnesses and `BITTER_BROWSER_KEY_STORAGE`

`BITTER_BROWSER_KEY_STORAGE=file` keeps the key of each new profile in a key
file; `password` asks for a password instead of using a keyring.
`scripts/headless-session.sh` sets `file` by default. A desktop's keyring
daemon is D-Bus activatable inside the test session too, and without the
variable the browser under test would start it on the developer's real
keyring files and wait for their password.

## SQLite migrations and recovery

Each database tracks its schema with SQLite's `user_version`. The first
successful open adopts version 0 databases in a transaction, preserving rows,
IDs and timestamps. The migration rebuilds the history search index once.
SQLite triggers keep the search index up to date after migration.

If a migration fails, SQLite rolls back the transaction for that database.
If startup is blocked by a newer schema, use a browser version that supports
it. For an I/O or space error, correct permissions or free space before trying
again. If the error indicates damage, close any running browser first, then
copy the profile to a safe location, including any SQLite journal, WAL or SHM
files. Inspect the copy before recovering rows or restoring a known-good
backup. The browser preserves the files and reports the affected path.

## Preferences

Preferences belong to the profile in use and are stored in its vault as the
document `config.toml`. The main menu, **Ctrl+,**, the command palette and
`bitter://settings` open the same native dialog. Search providers are DuckDuckGo, Brave Search and
Google. The color scheme defaults to System, with Light and Dark overrides for
the browser controls and dialogs. The dialog identifies ad and tracker
blocking and HTTPS-only mode as unavailable.

TOML version 1 accepts missing settings and supplies their defaults. When
saving an older version, the browser retains unknown keys and unrelated
comments. Legacy privacy and session keys stay in the file for compatibility.
A save is one transaction in the profile's vault.

With malformed or unsupported configuration, the browser starts with
defaults and disables editing in Preferences. The dialog shows where the
configuration is and the reason. This can happen after moving a damaged
`config.toml` from an earlier version. If a save fails, the last effective
settings stay active.

## Verification

```sh
cargo test --workspace --locked
GTK_A11Y=none GDK_BACKEND=x11 GSK_RENDERER=cairo \
  scripts/headless-session.sh -- \
  cargo test -p bitter-ui --locked settings_widgets_save_restore_and_report_errors
```

The tests use fresh directories and file-backed SQLite databases. They cover
legacy and fresh profiles, profile contention, SQLite read-only and disk-full
failures, interrupted configuration saves, search encoding, and native
preference changes and errors. The X11 test exercises the actual GTK widgets;
it also runs in CI.

Local validation also opened the native application under X11 with
WebKitGTK 2.54.2. It exercised same-session activation, profile contention
across D-Bus sessions, configuration and database recovery, and saving a
locally served page to history and bookmarks. A freshly built Flatpak ran
with GNOME 51 in a disposable installation. Changing the theme through its
native dialog wrote the configuration in the sandbox's XDG directories.

## Restoring a session

The Startup group in Preferences controls whether the next launch restores
tabs. Session files live in `$XDG_DATA_HOME/bitter-browser/session.json` and
contain tab addresses, titles, order and selection for all five workspaces.
Web pages opened in the background and restored tabs create their WebKit view
on first selection. Each workspace can hold 100 tabs. Reopening a recently
closed tab restores its address and position for the current run.

Snapshots retain HTTP(S) addresses, local files (`file:` addresses) and
supported internal pages. URLs with embedded credentials and other
addresses are replaced by a local new tab. Session restoration opens saved
addresses and web content again.
Page forms, downloads, per-tab back/forward history and in-page state are
outside the snapshot. Disabling restore takes effect at next launch and
leaves the previous snapshot on disk.

A tab on a local file is saved with its path and title and restored, as
in Firefox. The session is in the encrypted vault, so the paths of open
files are stored there like the addresses of web pages. Private tabs are
never saved. History and quick-access pins still leave local files out.
Like any restored tab, a file's tab loads when it is first shown. If the
file is gone, or the browser cannot read it, the tab keeps its address and
shows the usual page for a failed load ("Could not load this page");
reload it once the file is back. The Flatpak can read only the download
folder (`--filesystem=xdg-download`) and files passed to it through the
document portal. A portal grant may not last until the next start, so a
file outside the download folder can fail to load there after a restart.
Tests: `session::tests::local_file_tabs_keep_their_address_and_title` and
`sessions_with_the_old_local_file_mark_still_load` in `bitter-core`, the
browser test `a_tab_on_a_local_file_is_restored`, and the daily smoke
test, which opens a local file in the real browser, restarts it and
checks that the file loads again.

A worker coalesces updates within 250 ms windows, writes snapshots
atomically, and flushes queued changes on normal exit. After an abrupt exit,
the browser loads the last complete snapshot. If that snapshot is unreadable,
the browser opens a fresh session and preserves the existing file. To resume
saving after a corrupt snapshot, close the browser and move the file to a
backup before restarting.
