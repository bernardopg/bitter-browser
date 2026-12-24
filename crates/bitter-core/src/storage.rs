use crate::i18n::tr;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, thiserror::Error)]
#[error("{}", tr("Could not open database {path}: {error}").replace("{error}", &.source.to_string()).replace("{path}", &.path.to_string_lossy()))]
pub struct DatabaseError {
    path: PathBuf,
    source: SchemaError,
}

#[derive(Debug, thiserror::Error)]
enum SchemaError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("{}", tr("schema version {version} is unsupported by this version of Bitter Browser").replace("{version}", &.0.to_string()))]
    Version(i64),
    #[error("{}", tr("the profile's key or password does not open it"))]
    WrongKey,
}

impl DatabaseError {
    /// Whether the database is encrypted with another key or password.
    pub fn is_wrong_key(&self) -> bool {
        matches!(self.source, SchemaError::WrongKey)
    }
}

/// Opens or creates a database. With a `key` it is a SQLCipher database
/// encrypted with that key; without one it is a plain SQLite file.
pub(crate) fn open(
    path: &Path,
    key: Option<&crate::vault::Key>,
    migration: &str,
    probes: &[&str],
) -> Result<Connection, DatabaseError> {
    let result = (|| {
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        if let Some(key) = key {
            key.apply(&conn)?;
            // The key is checked by the first read of the file.
            match conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(())) {
                Err(error) if crate::vault::is_wrong_key(&error) => {
                    return Err(SchemaError::WrongKey);
                }
                other => other?,
            }
        }
        if conn.is_readonly("main")? {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_READONLY),
                None,
            )
            .into());
        }
        upgrade(&mut conn, migration, probes)?;
        Ok(conn)
    })();
    result.map_err(|source| DatabaseError {
        path: path.to_owned(),
        source,
    })
}

/// Makes the database behave as if the disk were full, or lifts that.
///
/// A full database may not grow past its current size, so a write that
/// needs another page fails with `SQLITE_FULL`, the error SQLite reports
/// when the disk is full. Lifting the limit also checks that the failed
/// writes left the database intact. For tests of failure handling.
#[cfg(feature = "test-support")]
pub(crate) fn simulate_full_disk(conn: &Connection, full: bool) -> rusqlite::Result<()> {
    if full {
        // Free pages would take new writes: pack the file first.
        conn.execute_batch("VACUUM")?;
        let pages: u32 = conn.query_row("PRAGMA page_count", [], |row| row.get(0))?;
        return conn.pragma_update(None, "max_page_count", pages);
    }
    conn.pragma_update(None, "max_page_count", 0xFFFF_FFFE_u32)?;
    let check: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if check == "ok" {
        Ok(())
    } else {
        Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
            Some(check),
        ))
    }
}

fn upgrade(conn: &mut Connection, migration: &str, probes: &[&str]) -> Result<(), SchemaError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => tx.execute_batch(migration)?,
        SCHEMA_VERSION => {}
        version => return Err(SchemaError::Version(version)),
    }
    for probe in probes {
        tx.prepare(probe)?;
    }
    if version == 0 {
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn unix_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub(crate) fn open_read_only(
    path: &Path,
    key: Option<&crate::vault::Key>,
) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NOFOLLOW
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    if let Some(key) = key {
        key.apply(&conn)?;
    }
    conn.busy_timeout(std::time::Duration::from_millis(100))?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn preserves_corrupt_and_future_database_files() {
        let profile = tempfile::tempdir().unwrap();
        let corrupt = profile.path().join("corrupt.sqlite");
        let content = b"not a SQLite database".repeat(100);
        fs::write(&corrupt, &content).unwrap();
        assert!(open(&corrupt, None, "", &[]).is_err());
        assert_eq!(fs::read(corrupt).unwrap(), content);

        let future = profile.path().join("future.sqlite");
        let conn = Connection::open(&future).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        drop(conn);
        let before = fs::read(&future).unwrap();
        assert!(matches!(
            open(&future, None, "", &[]),
            Err(DatabaseError {
                source: SchemaError::Version(2),
                ..
            })
        ));
        assert_eq!(fs::read(future).unwrap(), before);
    }

    #[test]
    fn read_only_connection_cannot_migrate() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("read-only.sqlite");
        drop(Connection::open(&path).unwrap());
        let before = fs::read(&path).unwrap();
        let mut conn =
            Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let result = upgrade(&mut conn, "CREATE TABLE example (id INTEGER);", &[]);
        assert!(
            matches!(result, Err(SchemaError::Sqlite(error)) if error.sqlite_error_code() == Some(rusqlite::ErrorCode::ReadOnly))
        );
        assert_eq!(fs::read(path).unwrap(), before);
    }

    #[test]
    fn read_only_main_database_is_rejected() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("readonly.sqlite");
        drop(Connection::open(&path).unwrap());
        let mut perms = fs::metadata(&path).unwrap().permissions();
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(0o444);
        fs::set_permissions(&path, perms.clone()).unwrap();
        let result = open(&path, None, "CREATE TABLE example (id INTEGER);", &[]);
        perms.set_mode(0o644);
        fs::set_permissions(&path, perms).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn disk_full_rolls_back_schema_and_version_and_allows_retry() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("full.sqlite");
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE legacy (value TEXT); INSERT INTO legacy VALUES ('keep me');",
        )
        .unwrap();
        let before = fs::read(&path).unwrap();
        conn.pragma_update(None, "max_page_count", 3).unwrap();
        let sql = "CREATE TABLE first (value TEXT); CREATE TABLE second (value TEXT);";
        let result = upgrade(&mut conn, sql, &[]);
        assert!(
            matches!(result, Err(SchemaError::Sqlite(error)) if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull))
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 0);
        let value: String = conn
            .query_row("SELECT value FROM legacy", [], |row| row.get(0))
            .unwrap();
        assert_eq!(value, "keep me");
        conn.pragma_update(None, "max_page_count", 100).unwrap();
        upgrade(&mut conn, sql, &[]).unwrap();
    }

    #[test]
    fn failed_schema_probe_rolls_back_migration_and_allows_retry() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("probe.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE legacy (value TEXT); INSERT INTO legacy VALUES ('kept');")
            .unwrap();
        drop(conn);
        let migration = "CREATE TABLE new_table (value TEXT);";
        assert!(open(&path, None, migration, &["SELECT missing FROM new_table"]).is_err());
        let conn = Connection::open(&path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 0);
        let tables: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'new_table'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
        let value: String = conn
            .query_row("SELECT value FROM legacy", [], |row| row.get(0))
            .unwrap();
        assert_eq!(value, "kept");
        drop(conn);
        drop(open(&path, None, migration, &["SELECT value FROM new_table"]).unwrap());
        let conn = Connection::open(&path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn locked_database_fails_without_migration_then_succeeds_after_unlock() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("locked.sqlite");
        let lock = Connection::open(&path).unwrap();
        lock.execute_batch("CREATE TABLE legacy (value TEXT); INSERT INTO legacy VALUES ('kept'); BEGIN IMMEDIATE;").unwrap();
        let mut contender = Connection::open(&path).unwrap();
        contender.busy_timeout(std::time::Duration::ZERO).unwrap();
        let migration = "CREATE TABLE new_table (value TEXT);";
        assert!(
            matches!(upgrade(&mut contender, migration, &[]), Err(SchemaError::Sqlite(error)) if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy))
        );
        lock.execute_batch("ROLLBACK;").unwrap();
        upgrade(&mut contender, migration, &[]).unwrap();
        let value: String = contender
            .query_row("SELECT value FROM legacy", [], |row| row.get(0))
            .unwrap();
        assert_eq!(value, "kept");
    }

    #[test]
    fn open_rejects_read_only_database_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("readonly.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA user_version = 1;").unwrap();
        drop(conn);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        let result = open(&path, None, "", &[]);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(result.is_err());
    }
}
