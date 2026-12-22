//! A transactional document provider for app-owned directories. Vault files
//! and user-selected paths must never be passed to this constructor.
use super::{Storage, check, conflict, invalid, limit};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use std::{io, path::Path, sync::Mutex, time::Duration};

pub struct Sqlite(Mutex<Connection>);

impl Sqlite {
    pub fn open(root: &Path) -> io::Result<Self> {
        if !root.symlink_metadata()?.is_dir() {
            return Err(invalid());
        }
        // macOS maps /var to /private/var. Resolve the trusted directory only,
        // retaining SQLite NOFOLLOW protection on the database itself.
        let path = root.canonicalize()?.join("sakina.sqlite3");
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let db = Connection::open_with_flags(path, flags).map_err(io::Error::other)?;
        db.busy_timeout(Duration::from_millis(150))
            .map_err(io::Error::other)?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS documents (key TEXT PRIMARY KEY, value BLOB NOT NULL) STRICT;").map_err(io::Error::other)?;
        Ok(Self(Mutex::new(db)))
    }
}
fn get(db: &Connection, key: &str) -> io::Result<Option<Vec<u8>>> {
    let row = db
        .query_row(
            "SELECT CASE WHEN length(value)<=?2 THEN value END FROM documents WHERE key=?1",
            params![key, limit(key)],
            |row| row.get::<_, Vec<u8>>(0),
        )
        .optional();
    row.map_err(io::Error::other)
}
impl Storage for Sqlite {
    fn read(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        check(key)?;
        let db = self.0.lock().map_err(|_| conflict())?;
        get(&db, key)
    }
    fn replace(&self, key: &str, expected: Option<&[u8]>, new: &[u8]) -> io::Result<()> {
        check(key)?;
        if new.len() > limit(key) {
            return Err(invalid());
        }
        let mut db = self.0.lock().map_err(|_| conflict())?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(io::Error::other)?;
        if get(&tx, key)?.as_deref() != expected {
            return Err(conflict());
        }
        tx.execute("INSERT INTO documents(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,new]).map_err(io::Error::other)?;
        tx.commit().map_err(io::Error::other)
    }
}
