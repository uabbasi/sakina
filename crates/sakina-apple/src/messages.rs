//! One local Messages metadata scan per file-picker grant. No discovery,
//! copies, attachments, message bodies, or persistent connection.
//!
//! A selected file is a standalone snapshot. Only a selected directory
//! authorizes opening chat.db with its existing SQLite WAL and shared index.
use rusqlite::{
    Connection, OpenFlags,
    config::DbConfig,
    hooks::{AuthAction, AuthContext, Authorization},
    limits::Limit,
    params,
    types::ValueRef,
};
use std::{
    collections::HashSet,
    fs::{self, Metadata},
    io::ErrorKind,
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Duration, Instant},
};

const INVALID: &str = "Choose a readable Messages database or its containing folder.";
const BUSY: &str = "The database has live or incomplete updates. Choose the Messages folder or a standalone snapshot.";
const FAILED: &str =
    "Couldn’t read this Messages database safely. Try a recent, complete snapshot.";
const EPOCH_MS: i64 = 978_307_200_000; // 2001-01-01 UTC
const MONTH_MS: i64 = 30 * 86_400_000;
const MAX_ROWS: usize = 20_000;
const EXCLUDE_FLAGS: &[&str] = &[
    "error",
    "item_type",
    "associated_message_type",
    "date_retracted",
    "is_system_message",
    "is_deleted",
    "is_spam",
];

/// Session-only inputs for counting distinct days in the user's local zone.
pub struct Exchange {
    pub address: String,
    pub when_ms: i64,
    pub sent: bool,
}

type Identity = (u64, u64);
#[derive(PartialEq)]
struct Source {
    main: Identity,
    // Compare a standalone file's revision, or check that both live index
    // files still belong to the same snapshot SQLite locked for this read.
    revision: Option<(u64, i64, i64)>,
    live: Option<(Identity, Identity)>,
}

fn regular(meta: &Metadata) -> bool {
    meta.is_file() && meta.nlink() == 1 && meta.len() <= 16 * 1024 * 1024 * 1024
}

fn source(path: &Path, folder: bool) -> Result<Source, String> {
    let meta = fs::symlink_metadata(path).map_err(|_| INVALID)?;
    if !regular(&meta) || meta.len() < 100 {
        return Err(INVALID.into());
    }
    let sibling = |suffix: &str| {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        match fs::symlink_metadata(p) {
            Ok(m) if regular(&m) && m.uid() == meta.uid() && m.len() != 0 => {
                Ok(Some((m.dev(), m.ino())))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                Err("Can’t check related files. Choose the folder containing chat.db instead.")
            }
            _ => Err(BUSY),
        }
    };
    // Do not attempt recovery or silently read an out-of-date main file.
    if sibling("-journal")?.is_some() {
        return Err(BUSY.into());
    }
    let live = match (sibling("-wal")?, sibling("-shm")?) {
        (None, None) => None,
        (Some(wal), Some(shm)) if folder => Some((wal, shm)),
        _ => return Err(BUSY.into()),
    };
    Ok(Source {
        main: (meta.dev(), meta.ino()),
        revision: live
            .is_none()
            .then(|| (meta.len(), meta.mtime(), meta.mtime_nsec())),
        live,
    })
}

/// Call only with a path explicitly picked for this scan. Hold the OS grant
/// through completion. The caller filters the rolling window to local dates.
pub fn scan(path: &Path, now_ms: i64) -> Result<Vec<Exchange>, String> {
    scan_since(path, now_ms.checked_sub(MONTH_MS).ok_or(FAILED)?, now_ms)
}

/// Read a bounded range which the caller anchored to local midnight.
pub fn scan_since(path: &Path, first_ms: i64, now_ms: i64) -> Result<Vec<Exchange>, String> {
    let meta = fs::symlink_metadata(path).map_err(|_| INVALID)?;
    let folder = meta.is_dir();
    if !folder && !meta.is_file() {
        return Err(INVALID.into());
    }
    let selected = path.canonicalize().map_err(|_| INVALID)?;
    let resolved = fs::symlink_metadata(&selected).map_err(|_| INVALID)?;
    if (resolved.dev(), resolved.ino()) != (meta.dev(), meta.ino()) {
        return Err(BUSY.into());
    }
    let path = if folder {
        selected.join("chat.db")
    } else {
        selected
    };
    let before = source(&path, folder)?;
    let end = now_ms
        .checked_sub(EPOCH_MS)
        .filter(|v| *v >= MONTH_MS)
        .ok_or(FAILED)?;
    let start = first_ms
        .checked_sub(EPOCH_MS)
        .filter(|v| *v >= 0 && *v <= end && end - *v <= 31 * 86_400_000)
        .ok_or(FAILED)?;
    let max_ns = end.checked_mul(1_000_000).ok_or(FAILED)?;
    let min_ns = start * 1_000_000;
    // Escape URI delimiters in a user-chosen filename. immutable skips WAL
    // coordination and is only appropriate for a stable one-file snapshot.
    let name = path
        .to_str()
        .ok_or(INVALID)?
        .replace('%', "%25")
        .replace('?', "%3F")
        .replace('#', "%23");
    let option = if before.live.is_some() {
        "readonly_shm=1"
    } else {
        "immutable=1"
    };
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NOFOLLOW
        | OpenFlags::SQLITE_OPEN_PRIVATE_CACHE;
    let mut db = Connection::open_with_flags(format!("file:{name}?mode=ro&{option}"), flags)
        .map_err(|_| INVALID)?;
    configure(&db).map_err(|_| FAILED)?;
    let transaction = db.transaction().map_err(|_| FAILED)?;
    let mut rows = Vec::new();
    {
        let query = query(&transaction).map_err(|_| FAILED)?;
        transaction.authorizer(Some(metadata_only));
        let mut statement = transaction.prepare(&query).map_err(|_| FAILED)?;
        let mut result = statement
            .query(params![
                min_ns,
                max_ns,
                (start + 999) / 1000,
                end / 1000,
                MAX_ROWS + 1
            ])
            .map_err(|_| FAILED)?;
        let mut checked = 0;
        while let Some(row) = result.next().map_err(|_| FAILED)? {
            checked += 1;
            if checked > MAX_ROWS {
                return Err("Too many recent exchanges for one preview.".into());
            }
            let (
                Ok(ValueRef::Text(raw)),
                Ok(ValueRef::Integer(value)),
                Ok(ValueRef::Integer(direction)),
            ) = (row.get_ref(0), row.get_ref(1), row.get_ref(2))
            else {
                continue;
            };
            let Some(address) = address(raw) else {
                continue;
            };
            let elapsed = if value >= min_ns {
                value / 1_000_000
            } else {
                value * 1000
            };
            if (start..=end).contains(&elapsed) && matches!(direction, 0 | 1) {
                rows.push(Exchange {
                    address,
                    when_ms: EPOCH_MS + elapsed,
                    sent: direction == 1,
                });
            }
        }
    }
    if source(&path, folder)? != before {
        return Err(BUSY.into());
    }
    transaction.commit().map_err(|_| FAILED)?;
    Ok(rows)
}

fn configure(db: &Connection) -> rusqlite::Result<()> {
    db.busy_timeout(Duration::from_millis(150))?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 2 * 1024 * 1024)?;
    db.set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, 128 * 1024)?;
    let started = Instant::now();
    let mut calls = 0;
    db.progress_handler(
        1000,
        Some(move || {
            calls += 1;
            calls > 30_000 || started.elapsed() > Duration::from_secs(5)
        }),
    );
    db.execute_batch("PRAGMA query_only=ON; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-2048;")
}

// Require ordinary tables and stored fields, never views or expressions
// that could substitute a message body for one of the permitted fields.
fn query(db: &Connection) -> rusqlite::Result<String> {
    let mut fields = HashSet::new();
    for table in [
        "message",
        "chat",
        "handle",
        "chat_handle_join",
        "chat_message_join",
    ] {
        db.query_row(
            "SELECT 1 FROM pragma_table_list
             WHERE schema='main' AND name=?1 COLLATE NOCASE AND type='table'",
            [table],
            |_| Ok(()),
        )?;
        let mut columns = db.prepare("SELECT name, hidden FROM pragma_table_xinfo(?1)")?;
        let mut values = columns.query([table])?;
        while let Some(row) = values.next()? {
            if row.get::<_, i64>(1)? != 0 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            if table == "message" {
                fields.insert(row.get::<_, String>(0)?.to_ascii_lowercase());
            }
        }
    }
    // Direct chats use style 45. Require exactly one known participant
    // even if a chat is mislabelled. A sent message may lack a handle.
    let mut sql = String::from(
        "
        SELECT h.id, m.date, m.is_from_me
          FROM message m
          JOIN chat_message_join j ON j.message_id=m.ROWID
          JOIN chat c ON c.ROWID=j.chat_id
          JOIN chat_handle_join p ON p.chat_id=c.ROWID
          JOIN handle h ON h.ROWID=p.handle_id
         WHERE (m.date BETWEEN ?1 AND ?2 OR m.date BETWEEN ?3 AND ?4)
           AND c.style=45 AND m.is_from_me IN (0,1)
           AND (m.handle_id=h.ROWID OR (m.is_from_me=1 AND ifnull(m.handle_id,0)=0))
           AND (SELECT count(*) FROM chat_handle_join WHERE chat_id=c.ROWID)=1
           AND (SELECT count(*) FROM chat_message_join WHERE message_id=m.ROWID)=1",
    );
    // These flags vary by release. Exclude service entries, reactions,
    // failed sends and retractions whenever the database records them.
    for &field in EXCLUDE_FLAGS {
        if fields.contains(field) {
            sql.push_str(&format!(" AND ifnull(m.{field},0)=0"));
        }
    }
    if fields.contains("is_sent") {
        sql.push_str(" AND (m.is_from_me=0 OR m.is_sent=1)");
    }
    sql.push_str(" LIMIT ?5");
    Ok(sql)
}

fn metadata_only(ctx: AuthContext<'_>) -> Authorization {
    use AuthAction::*;
    let permitted = ctx.accessor.is_none()
        && match ctx.action {
            Select | Transaction { .. } => true,
            Function { function_name } => matches!(function_name, "count" | "ifnull"),
            Read {
                table_name,
                column_name,
            } if ctx.database_name == Some("main") => {
                match (
                    table_name.to_ascii_lowercase().as_str(),
                    column_name.to_ascii_lowercase().as_str(),
                ) {
                    ("message", "rowid" | "handle_id" | "date" | "is_from_me" | "is_sent")
                    | ("chat", "rowid" | "style")
                    | ("handle", "rowid" | "id")
                    | ("chat_handle_join", "chat_id" | "handle_id" | "")
                    | ("chat_message_join", "chat_id" | "message_id" | "") => true,
                    ("message", flag) => EXCLUDE_FLAGS.contains(&flag),
                    _ => false,
                }
            }
            _ => false,
        };
    if permitted {
        Authorization::Allow
    } else {
        Authorization::Deny
    }
}

fn address(raw: &[u8]) -> Option<String> {
    if raw.len() > 254 {
        return None;
    }
    let text = std::str::from_utf8(raw).ok()?.trim();
    if let Some((local, domain)) = text.split_once('@') {
        return (!local.is_empty()
            && !domain.is_empty()
            && !domain.contains('@')
            && text
                .bytes()
                .all(|c| c.is_ascii_graphic() && !b"<>,;[]/?#".contains(&c)))
        .then(|| text.to_ascii_lowercase());
    }
    let mut digits = String::new();
    for (i, c) in text.chars().enumerate() {
        match c {
            '+' if i == 0 => digits.push(c),
            '0'..='9' => digits.push(c),
            ' ' | '-' | '(' | ')' | '.' => (),
            _ => return None,
        }
    }
    (7..=15)
        .contains(&digits.trim_start_matches('+').len())
        .then_some(digits)
}

#[test]
fn sqlite_rejects_body_reads_and_writes_even_if_added_to_the_query() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE message(date INTEGER, text TEXT, attributedBody BLOB)")
        .unwrap();
    db.authorizer(Some(metadata_only));
    assert!(db.prepare("SELECT date FROM message").is_ok());
    for sql in [
        "SELECT text FROM message",
        "SELECT attributedBody FROM message",
        "SELECT date FROM message WHERE text IS NULL",
        "UPDATE message SET date=0",
    ] {
        assert!(db.prepare(sql).is_err(), "{sql}");
    }
}
