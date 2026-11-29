# Backup, export and import

Preferences → Advanced → **Backup** exports and imports bookmarks and
history. Nothing is uploaded: the files stay where you save them.

| Action | File | Holds |
| --- | --- | --- |
| Export bookmarks | `bitter-browser-bookmarks.html` | Bookmarks, in the HTML bookmark format that Firefox, Chrome and other browsers import |
| Export bookmarks and history | `bitter-browser-backup.json` | Bookmarks and history with their times and visit counts |
| Import | Either file, or a bookmark file exported by another browser | |

Cookies, sign-ins, site data, permissions, settings and open tabs are not
part of a backup.

## What an import does

The browser reads the file first and asks before changing anything. The
question says how many bookmarks and history entries the file holds and how
many entries were left out.

- **Bookmarks you already have are kept as they are.** An import never
  changes a title or the order of your list. New bookmarks keep the date
  they were added.
- **History is merged.** For a page you already visited, the newer visit
  time and the larger visit count win, and your title is kept unless it is
  empty.
- **Folders are flattened.** Bitter Browser keeps one list of bookmarks.
- An import runs as one transaction per list: it finishes or changes nothing.

Importing the same file twice adds nothing the second time.

## What is left out

A backup file is treated as untrusted, also when Bitter Browser wrote it:
it may have been edited, or come from someone else.

- Only `http:` and `https:` addresses with a host are imported. Bookmarklets
  (`javascript:`), `file:` addresses, `place:` queries, internal `bitter:`
  addresses and addresses with a user name or password are left out.
- An address repeated in the file is taken once.
- Titles lose control characters and are cut to 512 characters. Addresses
  over 4,096 bytes are left out.
- A file over 32 MiB is refused. At most 100,000 bookmarks and 100,000
  history entries are taken from one file.
- Dates before 1970 or after the year 9999 are set to the nearest limit.
- Titles are stored as text. Markup in a title is shown, never run.

## The JSON backup format

```json
{
  "format": "bitter-browser-backup",
  "version": 1,
  "exported": 1795000000,
  "bookmarks": [
    { "url": "https://example.org/", "title": "Example", "added": 1794000000 }
  ],
  "history": [
    { "url": "https://example.org/read", "title": "Reading", "visits": 7, "last_visit": 1794900000 }
  ]
}
```

Times are Unix seconds. `title`, `added`, `visits` and `last_visit` may be
missing. A file with a `version` newer than the browser understands is
refused with a message that says so. The code is in
`crates/bitter-core/src/backup.rs`.

## Moving to another computer

1. On the old computer: Preferences → Advanced → Export bookmarks and
   history.
2. Copy `bitter-browser-backup.json` to the new computer.
3. On the new computer: Preferences → Advanced → Import, choose the file
   and confirm.

To copy a whole profile instead, with settings and site data, close the
browser and copy the directories listed in
[Profiles and local data](profile.md). The databases are encrypted: the
copy opens only with the profile's key. Copy `keyring-id` with them. A profile protected by a password
moves with its password; for one whose key is in the keyring, set a
password first (Profiles → Password), move it, and remove the password on
the new computer if you want. An exported backup file is **not** encrypted.
