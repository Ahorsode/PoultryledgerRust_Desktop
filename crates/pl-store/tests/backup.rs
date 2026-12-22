//! Backups, restoring them, and recovering from a damaged database, with real
//! files.

use std::path::{Path, PathBuf};

use pl_domain::house::HouseArgs;
use pl_domain::Mutation;
use pl_store::backup::{self, BackupKind};
use pl_store::{context, profile, Store, StoreError};
use rusqlite::Connection;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pl-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn db(&self) -> PathBuf {
        self.0.join("farm.sqlite")
    }
    fn backups(&self) -> PathBuf {
        self.0.join("backups")
    }
    fn open(&self, now: &str) -> Store {
        let (mut store, recovered) = Store::open_safely(&self.db(), &self.backups(), now).unwrap();
        assert_eq!(recovered, None);
        profile::ensure(store.conn_mut()).unwrap();
        store
    }
    fn names(&self) -> Vec<String> {
        backup::list(&self.backups())
            .into_iter()
            .map(|b| b.name)
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn at(day: u32) -> String {
    format!("2026-12-{day:02}T09:30:15.000Z")
}

fn add_house(store: &mut Store, id: &str) {
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    let args = HouseArgs {
        id: id.into(),
        name: format!("House {id}"),
        capacity: 100,
        at: at(1),
    };
    store
        .run_mutation(&ctx, Mutation::HouseCreate(args))
        .unwrap();
}

fn houses(store: &Store) -> i64 {
    store
        .conn()
        .query_row("SELECT count(*) FROM houses", [], |r| r.get(0))
        .unwrap()
}

/// Overwrites the middle of the file, as a failing disk would.
fn damage(path: &Path) {
    let mut bytes = std::fs::read(path).unwrap();
    let len = bytes.len();
    bytes[4096..len].fill(0xAB);
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn one_copy_a_day_and_the_last_seven_are_kept() {
    let f = Folder::new("daily");
    for day in 1..=9 {
        drop(f.open(&at(day)));
        drop(f.open(&at(day)));
    }
    let names = f.names();
    assert_eq!(names.len(), 7);
    assert_eq!(names[0], "daily-2026-12-09.sqlite");
    assert_eq!(names[6], "daily-2026-12-03.sqlite");
}

#[test]
fn restoring_brings_everything_back_and_keeps_what_was_there() {
    let f = Folder::new("restore");
    let mut store = f.open(&at(1));
    add_house(&mut store, "1");
    let saved = f.0.join("usb.sqlite");
    backup::copy_to(store.conn(), &saved).unwrap();
    add_house(&mut store, "2");

    let seen = backup::inspect(&saved, &f.backups()).unwrap();
    assert_eq!((seen.farm_name.as_str(), seen.flocks), ("My farm", 0));
    assert!(seen.last_change.is_some());
    assert_eq!(houses(&store), 2);

    store.restore(&saved, &f.backups(), &at(2)).unwrap();
    assert_eq!(houses(&store), 1);
    let pending: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))
        .unwrap();
    assert_eq!(pending, 1);
    // Still a working database: it takes new entries and survives a restart.
    add_house(&mut store, "3");
    drop(store);
    let mut store = f.open(&at(2));
    assert_eq!(houses(&store), 2);

    // The copy made just before undoes the restore.
    let before = backup::list(&f.backups())
        .into_iter()
        .find(|b| b.kind == BackupKind::BeforeRestore)
        .unwrap();
    assert_eq!(before.taken, "2026-12-02T093015");
    let path = backup::listed(&f.backups(), &before.name).unwrap();
    store.restore(&path, &f.backups(), &at(3)).unwrap();
    assert_eq!(houses(&store), 2);
    // No scratch files are left behind.
    assert!(std::fs::read_dir(f.backups()).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains("tmp")));
}

#[test]
fn a_wrong_file_changes_nothing() {
    let f = Folder::new("wrong");
    let mut store = f.open(&at(1));
    add_house(&mut store, "1");

    let text = f.0.join("notes.txt");
    std::fs::write(
        &text,
        "not a database, only a long enough note about chickens",
    )
    .unwrap();
    let other = f.0.join("other.sqlite");
    Connection::open(&other)
        .unwrap()
        .execute_batch("CREATE TABLE recipes (id)")
        .unwrap();
    let newer = f.0.join("newer.sqlite");
    backup::copy_to(store.conn(), &newer).unwrap();
    Connection::open(&newer)
        .unwrap()
        .pragma_update(None, "user_version", 999)
        .unwrap();
    let broken = f.0.join("broken.sqlite");
    backup::copy_to(store.conn(), &broken).unwrap();
    damage(&broken);

    for file in [&text, &other, &broken] {
        assert!(matches!(
            backup::inspect(file, &f.backups()),
            Err(StoreError::NotABackup)
        ));
        assert!(store.restore(file, &f.backups(), &at(1)).is_err());
    }
    assert!(matches!(
        backup::inspect(&newer, &f.backups()),
        Err(StoreError::TooNew)
    ));
    assert!(store.restore(&newer, &f.backups(), &at(1)).is_err());
    assert_eq!(houses(&store), 1);
    // The chosen file is only read.
    assert_eq!(std::fs::read_to_string(&text).unwrap().len(), 54);
    assert_eq!(backup::listed(&f.backups(), "..\\other.sqlite"), None);
    assert_eq!(backup::listed(&f.backups(), "../other.sqlite"), None);
}

#[test]
fn a_damaged_database_is_set_aside_and_the_newest_good_copy_used() {
    let f = Folder::new("damaged");
    let mut store = f.open(&at(1));
    add_house(&mut store, "1");
    drop(store);
    drop(f.open(&at(2)));
    let mut store = f.open(&at(3));
    add_house(&mut store, "2");
    drop(store);
    damage(&f.db());
    // The newest copy is damaged too; the one before it is used.
    damage(&f.backups().join("daily-2026-12-03.sqlite"));

    let (store, recovered) = Store::open_safely(&f.db(), &f.backups(), &at(4)).unwrap();
    let recovered = recovered.unwrap();
    assert_eq!(recovered.backup, "2026-12-02");
    assert!(recovered.damaged.unwrap().exists());
    assert_eq!(houses(&store), 1);
}

#[test]
fn a_missing_or_emptied_database_comes_back_from_a_copy() {
    let f = Folder::new("missing");
    let mut store = f.open(&at(1));
    add_house(&mut store, "1");
    drop(store);
    drop(f.open(&at(2)));

    std::fs::remove_file(f.db()).unwrap();
    let (store, recovered) = Store::open_safely(&f.db(), &f.backups(), &at(3)).unwrap();
    let recovered = recovered.unwrap();
    assert_eq!(
        (recovered.backup.as_str(), recovered.damaged),
        ("2026-12-02", None)
    );
    assert_eq!(houses(&store), 1);
    drop(store);

    std::fs::write(f.db(), b"").unwrap();
    let (store, recovered) = Store::open_safely(&f.db(), &f.backups(), &at(4)).unwrap();
    assert!(recovered.unwrap().damaged.unwrap().exists());
    assert_eq!(houses(&store), 1);
}

#[test]
fn without_a_good_copy_the_damaged_file_stays_where_it_is() {
    let f = Folder::new("hopeless");
    drop(f.open(&at(1)));
    std::fs::remove_dir_all(f.backups()).unwrap();
    damage(&f.db());
    let before = std::fs::read(f.db()).unwrap();
    assert!(Store::open_safely(&f.db(), &f.backups(), &at(2)).is_err());
    assert_eq!(std::fs::read(f.db()).unwrap(), before);
}

#[test]
fn an_older_database_is_copied_before_it_is_updated() {
    let f = Folder::new("update");
    drop(f.open(&at(1)));
    // As the last version left it.
    let conn = Connection::open(f.db()).unwrap();
    conn.execute_batch("DROP TABLE sync_inbox; DROP TABLE base_rows; PRAGMA user_version = 10;")
        .unwrap();
    drop(conn);
    let store = f.open(&at(1));
    assert_eq!(store.schema_version().unwrap(), 11);
    let copy = f.backups().join("before-update-2026-12-01T093015.sqlite");
    let version: i64 = Connection::open(copy)
        .unwrap()
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 10);

    let conn = Connection::open(f.db()).unwrap();
    conn.pragma_update(None, "user_version", 999).unwrap();
    drop(conn);
    drop(store);
    assert!(matches!(
        Store::open_safely(&f.db(), &f.backups(), &at(2)),
        Err(StoreError::TooNew)
    ));
}
