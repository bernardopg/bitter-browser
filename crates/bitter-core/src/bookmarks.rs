use rusqlite::{Connection, OptionalExtension, Result};

pub struct Bookmarks {
    conn: Connection,
}

/// What [`Bookmarks::update`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkUpdate {
    Updated,
    /// The bookmark no longer exists.
    Missing,
    /// Another bookmark already has the new address.
    AddressTaken,
}

/// A bookmark with the time it was added (Unix seconds), for backups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkRecord {
    pub url: String,
    pub title: String,
    pub added: i64,
}

/// How many records an import added and how many it left alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportSummary {
    pub added: usize,
    pub kept: usize,
}

const MIGRATION_1: &str = "
    CREATE TABLE IF NOT EXISTS bookmarks (
        id INTEGER PRIMARY KEY,
        url TEXT NOT NULL UNIQUE,
        title TEXT,
        added_time INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS bookmarks_recent ON bookmarks(added_time DESC, id DESC);
";

impl Bookmarks {
    /// Opens the plain database of earlier versions in `data_dir`.
    pub fn open(data_dir: &std::path::Path) -> Result<Self, crate::DatabaseError> {
        Self::open_at(&data_dir.join("bookmarks.sqlite"), None)
    }

    /// Opens the database at `path`, encrypted with `key` when one is given.
    pub fn open_at(
        path: &std::path::Path,
        key: Option<&crate::vault::Key>,
    ) -> Result<Self, crate::DatabaseError> {
        let conn = crate::storage::open(
            path,
            key,
            MIGRATION_1,
            &["SELECT id, url, title, added_time FROM bookmarks LIMIT 0"],
        )?;
        Ok(Self { conn })
    }

    /// Makes the database behave as if the disk were full, or lifts that
    /// and checks the database. For tests of failure handling.
    #[cfg(feature = "test-support")]
    pub fn simulate_full_disk(&self, full: bool) -> Result<()> {
        crate::storage::simulate_full_disk(&self.conn, full)
    }

    pub fn open_for_search(data_dir: &std::path::Path) -> Result<Self> {
        Self::open_for_search_at(&data_dir.join("bookmarks.sqlite"), None)
    }

    /// A read-only connection for searches on another thread.
    pub fn open_for_search_at(
        path: &std::path::Path,
        key: Option<&crate::vault::Key>,
    ) -> Result<Self> {
        let conn = crate::storage::open_read_only(path, key)?;
        Ok(Self { conn })
    }

    /// Re-encrypts the database with another key.
    pub fn rekey(&self, key: &crate::vault::Key) -> Result<()> {
        key.rekey(&self.conn)
    }

    /// How many rows the database holds, to check a migration.
    pub fn count(&self) -> Result<i64> {
        self.conn
            .query_row("SELECT count(*) FROM bookmarks", [], |row| row.get(0))
    }

    pub fn add_bookmark(&self, url: &str, title: Option<&str>) -> Result<()> {
        let now = crate::storage::unix_seconds();

        self.conn.execute(
            "INSERT INTO bookmarks (url, title, added_time)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(url) DO UPDATE SET
                title = excluded.title",
            rusqlite::params![url, title, now],
        )?;

        Ok(())
    }

    pub fn remove_bookmark(&self, url: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM bookmarks WHERE url = ?1", [url])?;

        Ok(())
    }

    pub fn is_bookmarked(&self, url: &str) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM bookmarks WHERE url = ?1",
            [url],
            |row| row.get(0),
        )?;

        Ok(count > 0)
    }

    /// Returns the saved display title, or None if the page is not bookmarked.
    pub fn title(&self, url: &str) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT COALESCE(NULLIF(title, ''), url) FROM bookmarks WHERE url = ?1",
                [url],
                |row| row.get(0),
            )
            .optional()
    }

    /// Changes the title of an existing bookmark without moving it in the list.
    pub fn rename(&self, url: &str, title: &str) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE bookmarks SET title = ?2 WHERE url = ?1",
            rusqlite::params![url, title],
        )?;
        Ok(changed != 0)
    }

    /// Changes the title and address of a bookmark, keeping its place in
    /// the list. Another bookmark's address is never taken over.
    pub fn update(&self, url: &str, new_url: &str, title: &str) -> Result<BookmarkUpdate> {
        if new_url != url && self.is_bookmarked(new_url)? {
            return Ok(BookmarkUpdate::AddressTaken);
        }
        let changed = self.conn.execute(
            "UPDATE bookmarks SET url = ?2, title = ?3 WHERE url = ?1",
            rusqlite::params![url, new_url, title],
        )?;
        Ok(if changed == 0 {
            BookmarkUpdate::Missing
        } else {
            BookmarkUpdate::Updated
        })
    }

    /// Every bookmark with its time, newest first, for a backup.
    pub fn export(&self) -> Result<Vec<BookmarkRecord>> {
        let mut statement = self.conn.prepare(
            "SELECT url, COALESCE(title, ''), added_time FROM bookmarks
             ORDER BY added_time DESC, id DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(BookmarkRecord {
                url: row.get(0)?,
                title: row.get(1)?,
                added: row.get(2)?,
            })
        })?;
        rows.collect()
    }

    /// Adds bookmarks from a backup in one transaction. A bookmark that
    /// already exists is kept as it is: an import never changes a title or
    /// the order the user already has.
    pub fn import(&self, records: &[BookmarkRecord]) -> Result<ImportSummary> {
        // The connection is not shared: nothing else can open a transaction.
        let transaction = self.conn.unchecked_transaction()?;
        let mut summary = ImportSummary::default();
        {
            let mut insert = transaction.prepare(
                "INSERT INTO bookmarks (url, title, added_time) VALUES (?1, ?2, ?3)
                 ON CONFLICT(url) DO NOTHING",
            )?;
            for record in records {
                let title = (!record.title.is_empty()).then_some(record.title.as_str());
                if insert.execute(rusqlite::params![record.url, title, record.added])? == 0 {
                    summary.kept += 1;
                } else {
                    summary.added += 1;
                }
            }
        }
        transaction.commit()?;
        Ok(summary)
    }

    pub fn get_all(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT url, title FROM bookmarks ORDER BY added_time DESC, id DESC")?;

        let bookmarks_iter = stmt.query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ))
        })?;

        let mut results = Vec::new();
        for item in bookmarks_iter {
            results.push(item?);
        }

        Ok(results)
    }

    pub fn search(&self, query: &str) -> Result<Vec<(String, String)>> {
        let query = query
            .trim()
            .replace('!', "!!")
            .replace('%', "!%")
            .replace('_', "!_");
        let pattern = format!("%{query}%");
        let mut stmt = self.conn.prepare_cached(
            "SELECT url, title
             FROM bookmarks
             WHERE url LIKE ?1 ESCAPE '!' OR title LIKE ?1 ESCAPE '!'
             ORDER BY added_time DESC, id DESC
             LIMIT 20",
        )?;

        let bookmarks_iter = stmt.query_map([pattern], |row| {
            Ok((
                row.get(0)?,
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ))
        })?;

        let mut results = Vec::new();
        for item in bookmarks_iter {
            results.push(item?);
        }

        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_existing_bookmarks_and_retains_original_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bookmarks.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE bookmarks (id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT,
                                     added_time INTEGER NOT NULL);
             INSERT INTO bookmarks VALUES (9, 'https://bookmarked.test', NULL, 100);",
        )
        .unwrap();
        drop(conn);

        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        assert_eq!(
            bookmarks.get_all().unwrap(),
            [("https://bookmarked.test".into(), String::new())]
        );
        bookmarks
            .add_bookmark("https://bookmarked.test", Some("Saved page"))
            .unwrap();
        drop(bookmarks);

        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        assert_eq!(bookmarks.search("Saved").unwrap()[0].1, "Saved page");
        assert_eq!(
            bookmarks
                .conn
                .query_row("SELECT id, added_time FROM bookmarks", [], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
                })
                .unwrap(),
            (9, 100)
        );
        bookmarks
            .remove_bookmark("https://bookmarked.test")
            .unwrap();
        assert!(bookmarks.get_all().unwrap().is_empty());
    }

    #[test]
    fn add_bookmark_updates_titles_and_reports_bookmarked() {
        let dir = tempfile::tempdir().unwrap();
        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        assert!(!bookmarks.is_bookmarked("https://a.test/").unwrap());
        bookmarks
            .add_bookmark("https://a.test/", Some("First"))
            .unwrap();
        assert!(bookmarks.is_bookmarked("https://a.test/").unwrap());
        bookmarks
            .add_bookmark("https://a.test/", Some("Second"))
            .unwrap();
        assert_eq!(
            bookmarks.get_all().unwrap(),
            [("https://a.test/".to_owned(), "Second".to_owned())]
        );
        bookmarks.remove_bookmark("https://a.test/").unwrap();
        assert!(!bookmarks.is_bookmarked("https://a.test/").unwrap());
    }

    #[test]
    fn rename_persists_without_creating_missing_bookmarks_or_changing_order() {
        let profile = tempfile::tempdir().unwrap();
        let bookmarks = Bookmarks::open(profile.path()).unwrap();
        let first = "https://example.test/first";
        let second = "https://example.test/second";
        let missing = "https://example.test/missing";
        bookmarks.add_bookmark(first, None).unwrap();
        bookmarks.add_bookmark(second, Some("Second")).unwrap();
        assert_eq!(bookmarks.title(first).unwrap().as_deref(), Some(first));
        assert_eq!(bookmarks.title(missing).unwrap(), None);
        assert!(bookmarks.rename(first, "New favorite").unwrap());
        assert!(!bookmarks.rename(missing, "Do not create").unwrap());
        drop(bookmarks);

        let bookmarks = Bookmarks::open(profile.path()).unwrap();
        assert_eq!(
            bookmarks.get_all().unwrap(),
            vec![
                (second.to_owned(), "Second".to_owned()),
                (first.to_owned(), "New favorite".to_owned()),
            ]
        );
        assert_eq!(bookmarks.search("favorite").unwrap().len(), 1);
    }

    #[test]
    fn get_all_orders_by_recency() {
        let dir = tempfile::tempdir().unwrap();
        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        bookmarks.add_bookmark("https://a.test/", None).unwrap();
        bookmarks.add_bookmark("https://b.test/", None).unwrap();
        let urls: Vec<String> = bookmarks
            .get_all()
            .unwrap()
            .into_iter()
            .map(|(url, _)| url)
            .collect();
        assert_eq!(
            urls,
            ["https://b.test/".to_owned(), "https://a.test/".to_owned()]
        );
    }

    #[test]
    fn search_escapes_wildcards_and_matches_urls_and_titles() {
        let dir = tempfile::tempdir().unwrap();
        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        bookmarks
            .add_bookmark("https://a.test/report%20file?x=_1", Some("Docs & News"))
            .unwrap();
        bookmarks.add_bookmark("https://b.test/", None).unwrap();
        assert_eq!(
            bookmarks.search("report").unwrap()[0].0,
            "https://a.test/report%20file?x=_1"
        );
        assert_eq!(bookmarks.search("docs").unwrap()[0].1, "Docs & News");
        assert_eq!(bookmarks.search("%20").unwrap().len(), 1);
        assert_eq!(bookmarks.search("_1").unwrap().len(), 1);
        assert_eq!(bookmarks.search("b.test").unwrap().len(), 1);
        assert!(bookmarks.search("nothing").unwrap().is_empty());
        assert_eq!(bookmarks.search("DOCS").unwrap().len(), 1);
    }

    #[test]
    fn open_for_search_reads_existing_bookmarks() {
        let dir = tempfile::tempdir().unwrap();
        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        bookmarks
            .add_bookmark("https://a.test/", Some("A page"))
            .unwrap();
        drop(bookmarks);
        let read_only = Bookmarks::open_for_search(dir.path()).unwrap();
        assert_eq!(read_only.search("a.test").unwrap()[0].0, "https://a.test/");
        assert!(read_only.is_bookmarked("https://a.test/").unwrap());
        let missing = tempfile::tempdir().unwrap();
        assert!(Bookmarks::open_for_search(missing.path()).is_err());
    }

    #[test]
    fn broken_database_reports_errors() {
        let dir = tempfile::tempdir().unwrap();
        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        bookmarks
            .conn
            .execute_batch("DROP TABLE bookmarks;")
            .unwrap();
        assert!(bookmarks.is_bookmarked("https://a.test/").is_err());
        assert!(bookmarks.get_all().is_err());
        assert!(bookmarks.search("a").is_err());
        assert!(bookmarks.add_bookmark("https://a.test/", None).is_err());
        assert!(bookmarks.remove_bookmark("https://a.test/").is_err());
    }

    #[test]
    fn update_changes_title_and_address_without_taking_another_bookmark() {
        let dir = tempfile::tempdir().unwrap();
        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        bookmarks
            .add_bookmark("https://a.test/", Some("A"))
            .unwrap();
        bookmarks
            .add_bookmark("https://b.test/", Some("B"))
            .unwrap();
        let order = |bookmarks: &Bookmarks| {
            bookmarks
                .get_all()
                .unwrap()
                .into_iter()
                .map(|(url, title)| format!("{title}={url}"))
                .collect::<Vec<_>>()
        };
        let before = order(&bookmarks);

        assert_eq!(
            bookmarks
                .update("https://a.test/", "https://a.test/", "Alpha")
                .unwrap(),
            BookmarkUpdate::Updated
        );
        assert_eq!(
            bookmarks
                .update("https://a.test/", "https://b.test/", "Alpha")
                .unwrap(),
            BookmarkUpdate::AddressTaken
        );
        assert_eq!(
            bookmarks
                .update("https://gone.test/", "https://new.test/", "x")
                .unwrap(),
            BookmarkUpdate::Missing
        );
        assert_eq!(
            bookmarks
                .update("https://a.test/", "https://a.test/moved", "Alpha")
                .unwrap(),
            BookmarkUpdate::Updated
        );
        assert!(!bookmarks.is_bookmarked("https://a.test/").unwrap());
        assert_eq!(
            bookmarks.title("https://a.test/moved").unwrap().as_deref(),
            Some("Alpha")
        );
        // The edited bookmark keeps its place in the list.
        let after = order(&bookmarks);
        assert_eq!(after.len(), 2);
        assert_eq!(
            after.iter().position(|row| row.starts_with("Alpha")),
            before.iter().position(|row| row.starts_with("A="))
        );
    }

    #[test]
    fn import_adds_new_bookmarks_and_keeps_existing_ones() {
        let dir = tempfile::tempdir().unwrap();
        let bookmarks = Bookmarks::open(dir.path()).unwrap();
        bookmarks
            .add_bookmark("https://kept.test/", Some("Mine"))
            .unwrap();
        let record = |url: &str, title: &str, added| BookmarkRecord {
            url: url.into(),
            title: title.into(),
            added,
        };
        let summary = bookmarks
            .import(&[
                record("https://kept.test/", "Theirs", 5),
                record("https://new.test/", "New", 7),
                record("https://untitled.test/", "", 9),
            ])
            .unwrap();
        assert_eq!(summary, ImportSummary { added: 2, kept: 1 });
        assert_eq!(
            bookmarks.title("https://kept.test/").unwrap().as_deref(),
            Some("Mine")
        );
        // An untitled bookmark shows its address.
        assert_eq!(
            bookmarks
                .title("https://untitled.test/")
                .unwrap()
                .as_deref(),
            Some("https://untitled.test/")
        );
        let exported = bookmarks.export().unwrap();
        assert_eq!(exported.len(), 3);
        assert!(exported.contains(&record("https://new.test/", "New", 7)));
        assert!(exported.contains(&record("https://untitled.test/", "", 9)));
        // Importing the export again changes nothing.
        let again = bookmarks.import(&exported).unwrap();
        assert_eq!(again, ImportSummary { added: 0, kept: 3 });
        assert_eq!(bookmarks.export().unwrap(), exported);
        assert_eq!(bookmarks.import(&[]).unwrap(), ImportSummary::default());
    }
}
