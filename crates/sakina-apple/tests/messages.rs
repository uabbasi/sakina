#![cfg(any(target_os = "macos", target_os = "linux"))]
#[path = "../src/messages.rs"]
mod messages;
use messages::scan;
use rusqlite::{Connection, params};
use std::{fs, os::unix::fs::symlink, path::Path};
use tempfile::tempdir;

const EPOCH: i64 = 978_307_200_000;
const NOW: i64 = 1_800_000_000_000;
const DAY: i64 = 86_400_000;

fn db(path: &Path) -> Connection {
    let c = Connection::open(path).unwrap();
    c.execute_batch("
        CREATE TABLE chat (ROWID INTEGER PRIMARY KEY, style INTEGER);
        CREATE TABLE handle (ROWID INTEGER PRIMARY KEY, id TEXT);
        CREATE TABLE chat_handle_join (chat_id INTEGER, handle_id INTEGER);
        CREATE TABLE chat_message_join (chat_id INTEGER, message_id INTEGER);
        CREATE TABLE message (
            ROWID INTEGER PRIMARY KEY, date INTEGER, handle_id INTEGER, is_from_me INTEGER,
            is_sent INTEGER DEFAULT 1, error INTEGER DEFAULT 0, item_type INTEGER DEFAULT 0,
            associated_message_type INTEGER DEFAULT 0, date_retracted INTEGER DEFAULT 0,
            text TEXT DEFAULT 'BODY MUST NEVER LEAVE', attributedBody BLOB);
        CREATE INDEX msg_date ON message(date);
        CREATE INDEX msg_chat ON chat_message_join(message_id);
        CREATE INDEX guest_chat ON chat_handle_join(chat_id);
        INSERT INTO chat VALUES(1,45),(2,45),(3,43),(4,45),(5,45);
        INSERT INTO handle VALUES(1,'Alex@Example.Org'),(2,'+1 (415) 555-0123'),(3,'private invalid handle');
        INSERT INTO chat_handle_join VALUES(1,1),(2,2),(3,1),(4,1),(4,2),(5,3);
    ").unwrap();
    c
}

fn add(c: &Connection, id: i64, chat: i64, handle: i64, sent: i64, ms: i64) {
    c.execute(
        "INSERT INTO message (ROWID,date,handle_id,is_from_me) VALUES (?1,?2,?3,?4)",
        params![id, (ms - EPOCH) * 1_000_000, handle, sent],
    )
    .unwrap();
    c.execute(
        "INSERT INTO chat_message_join (chat_id,message_id) VALUES (?1,?2)",
        [chat, id],
    )
    .unwrap();
}

#[test]
fn selected_snapshot_reads_only_recent_unambiguous_direct_exchanges() {
    let d = tempdir().unwrap();
    let path = d.path().join("A ?mode=rw#20% snapshot.db");
    let c = db(&path);
    add(&c, 1, 1, 1, 0, NOW - 123);
    add(&c, 2, 2, 0, 1, NOW - DAY);
    add(&c, 3, 1, 1, 1, NOW - 29 * DAY);
    c.execute("UPDATE message SET date=date/1000000000 WHERE ROWID=3", [])
        .unwrap();
    add(&c, 4, 1, 1, 1, NOW - 30 * DAY - 1);
    add(&c, 5, 1, 1, 0, NOW + 1);
    add(&c, 6, 3, 1, 1, NOW);
    add(&c, 7, 4, 1, 1, NOW);
    add(&c, 8, 1, 2, 0, NOW);
    add(&c, 9, 5, 3, 0, NOW);
    add(&c, 10, 2, 2, 1, NOW);
    c.execute("INSERT INTO chat_message_join VALUES (1,10)", [])
        .unwrap();
    add(&c, 11, 1, 0, 0, NOW);
    add(&c, 12, 1, 1, 2, NOW);
    for i in 13..=17 {
        add(&c, i, 1, 1, 1, NOW);
    }
    c.execute_batch(
        "UPDATE message SET error=1 WHERE ROWID=13;
        UPDATE message SET item_type=2 WHERE ROWID=14;
        UPDATE message SET date_retracted=1 WHERE ROWID=15;
        UPDATE message SET is_sent=0 WHERE ROWID=16;
        UPDATE message SET associated_message_type=2000 WHERE ROWID=17;",
    )
    .unwrap();
    drop(c);
    let original = fs::read(&path).unwrap();
    let mut rows = scan(&path, NOW).unwrap();
    rows.sort_by_key(|r| r.when_ms);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].when_ms, NOW - 29 * DAY);
    assert!(rows[0].sent);
    assert_eq!(rows[1].address, "+14155550123");
    assert_eq!(rows[1].when_ms, NOW - DAY);
    assert!(rows[1].sent);
    assert_eq!(rows[2].address, "alex@example.org");
    assert_eq!(rows[2].when_ms, NOW - 123);
    assert!(!rows[2].sent);
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
fn live_scan_requires_folder_grant_and_includes_the_committed_wal() {
    const CHILD: &str = "SAKINA_TEST_MESSAGES_WAL_READER";
    if let Ok(expected) = std::env::var(CHILD) {
        assert_eq!(fs::read("fixture").unwrap(), b"synthetic messages");
        let rows = scan(Path::new("."), NOW).unwrap();
        assert_eq!(rows.len(), expected.parse::<usize>().unwrap());
        assert!(rows.iter().any(|r| r.address == "alex@example.org"));
        return;
    }
    let d = tempdir().unwrap();
    fs::write(d.path().join("fixture"), b"synthetic messages").unwrap();
    let path = d.path().join("chat.db");
    let c = db(&path);
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")
        .unwrap();
    add(&c, 1, 1, 1, 0, NOW);
    c.execute_batch("BEGIN IMMEDIATE;").unwrap();
    add(&c, 2, 2, 2, 1, NOW);
    let original = fs::read(&path).unwrap();
    let log = d.path().join("chat.db-wal");
    let wal = fs::read(&log).unwrap();
    assert!(!wal.is_empty());
    assert!(scan(&path, NOW).is_err());
    // SQLite shares WAL-index mappings within a process. Only a fresh
    // reader process exercises the live folder's real read-only permissions.
    let check = |expected: &str| {
        let reader = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "live_scan_requires_folder_grant_and_includes_the_committed_wal",
            ])
            .env(CHILD, expected)
            .current_dir(d.path())
            .output()
            .unwrap();
        assert!(reader.status.success(), "{reader:?}");
        assert!(String::from_utf8_lossy(&reader.stdout).contains("1 passed"));
    };
    check("1");
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read(log).unwrap(), wal);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 4);
    c.execute_batch("COMMIT;").unwrap();
    check("2");
    drop(c);
    assert_eq!(scan(&path, NOW).unwrap().len(), 2);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
}

#[test]
fn refuses_over_limit_results_instead_of_returning_a_biased_sample() {
    let d = tempdir().unwrap();
    let path = d.path().join("snapshot.db");
    let c = db(&path);
    c.execute(
        "WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM seq WHERE x<20001)
         INSERT INTO message(ROWID, date, handle_id, is_from_me) SELECT x, ?1,1,0 FROM seq",
        [(NOW - EPOCH) * 1_000_000],
    )
    .unwrap();
    c.execute(
        "INSERT INTO chat_message_join SELECT 1, ROWID FROM message",
        [],
    )
    .unwrap();
    drop(c);
    let error = scan(&path, NOW).err().unwrap();
    assert!(error.contains("Too many"), "{error}");
}

#[test]
fn no_discovery_creation_or_symlink_following() {
    let d = tempdir().unwrap();
    let path = d.path().join("chat.db");
    assert!(scan(d.path(), NOW).is_err() && !path.exists());
    let original = d.path().join("elsewhere.db");
    drop(db(&original));
    symlink(&original, &path).unwrap();
    assert!(scan(d.path(), NOW).is_err());
    assert!(scan(&path, NOW).is_err());
    for sibling in ["chat.db-wal", "chat.db-shm", "chat.db-journal"] {
        for linked in [false, true] {
            let folder = tempdir().unwrap();
            let db_path = folder.path().join("chat.db");
            drop(db(&db_path));
            let sidecar = folder.path().join(sibling);
            if linked {
                symlink(&original, sidecar).unwrap();
            } else {
                fs::write(sidecar, b"incomplete").unwrap();
            }
            assert!(scan(folder.path(), NOW).is_err());
            assert!(scan(&db_path, NOW).is_err());
            assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
        }
    }
}

#[test]
fn unsupported_files_and_views_never_return_private_data_or_paths_in_errors() {
    let d = tempdir().unwrap();
    let path = d.path().join("secret.db");
    fs::write(&path, b"private file").unwrap();
    let err = scan(&path, NOW).err().unwrap();
    assert!(!err.contains("secret") && !err.contains("private file"));
    let path = d.path().join("secret-view.db");
    let c = db(&path);
    add(&c, 1, 1, 1, 0, NOW);
    c.execute_batch(
        "DROP TABLE handle;
        CREATE VIEW handle AS SELECT ROWID, text AS id FROM message;",
    )
    .unwrap();
    drop(c);
    let err = scan(&path, NOW).err().unwrap();
    assert!(!err.contains("secret") && !err.contains("BODY"));
    assert!(scan(&path, i64::MIN).is_err());
    assert!(scan(&path, i64::MAX).is_err());
    let path = d.path().join("generated.db");
    let c = db(&path);
    add(&c, 1, 1, 1, 0, NOW);
    c.execute_batch("DROP TABLE handle;
        CREATE TABLE handle(rowid INTEGER PRIMARY KEY, source TEXT, id TEXT GENERATED ALWAYS AS (source));
        INSERT INTO handle(rowid,source) VALUES (1, 'generated@example.org');").unwrap();
    drop(c);
    assert!(scan(&path, NOW).is_err());
}

#[test]
fn tolerates_legacy_metadata_only_schema() {
    let d = tempdir().unwrap();
    let path = d.path().join("old.db");
    let c = db(&path);
    c.execute_batch("DROP TABLE message;
        CREATE TABLE Message (rowid INTEGER PRIMARY KEY, Date INTEGER, handle_id INTEGER, is_from_me INTEGER);").unwrap();
    add(&c, 1, 1, 1, 0, NOW);
    drop(c);
    assert_eq!(scan(&path, NOW).unwrap().len(), 1);
}
