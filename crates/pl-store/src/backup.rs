//! Copies of the local database, so a broken computer or a bad day does not
//! take the farm's records with it.
//!
//! - One automatic copy a day, the last [`DAILY_KEPT`] kept.
//! - One before every schema update and before every restore.
//! - A database that turns out damaged at start is set aside, never deleted,
//!   and the newest good copy takes its place.
//!
//! A backup is an ordinary SQLite file with everything the farm entered,
//! including changes still waiting to sync. It is not encrypted.

use std::path::{Path, PathBuf};

use pl_domain::time;
use rusqlite::backup::Backup;
use rusqlite::{Connection, ErrorCode, OptionalExtension};
use serde::Serialize;

use crate::migrations::SCHEMA_VERSION;
use crate::{Result, Store, StoreError};

const DAILY_KEPT: usize = 7;
/// Copies made before an update or a restore.
const SAFETY_KEPT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum BackupKind {
    Daily,
    BeforeUpdate,
    BeforeRestore,
}

impl BackupKind {
    const ALL: [BackupKind; 3] = [Self::Daily, Self::BeforeUpdate, Self::BeforeRestore];

    fn prefix(self) -> &'static str {
        match self {
            Self::Daily => "daily-",
            Self::BeforeUpdate => "before-update-",
            Self::BeforeRestore => "before-restore-",
        }
    }

    fn kept(self) -> usize {
        match self {
            Self::Daily => DAILY_KEPT,
            _ => SAFETY_KEPT,
        }
    }
}

/// An automatic copy in the app's backup folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub name: String,
    pub kind: BackupKind,
    /// "2026-12-22", or "2026-12-22T093015" for the copies made on the spot.
    pub taken: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes: u64,
}

/// What is inside a backup, to check before restoring it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct BackupContents {
    pub farm_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub flocks: i64,
    /// When something was last entered or fetched.
    pub last_change: Option<String>,
    /// Whose records they are, to keep accounts apart.
    #[serde(skip)]
    pub user_id: Option<String>,
}

/// The database was damaged or gone at start and a backup took its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovered {
    pub backup: String,
    /// The damaged file, kept in case more can be saved from it. None when the
    /// database was missing.
    pub damaged: Option<PathBuf>,
}

fn io(e: std::io::Error) -> StoreError {
    StoreError::File(e)
}

/// "2026-12-22T09:30:15.000Z" as part of a file name.
fn stamp(now: &str) -> String {
    now.get(..19).unwrap_or(now).replace(':', "")
}

/// The copies in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<BackupFile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<BackupFile> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".sqlite")?;
            let (kind, taken) = BackupKind::ALL
                .iter()
                .find_map(|k| Some((*k, stem.strip_prefix(k.prefix())?)))?;
            Some(BackupFile {
                kind,
                taken: taken.to_owned(),
                bytes: entry.metadata().ok()?.len(),
                name: name.clone(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.taken.cmp(&a.taken));
    out
}

/// The path of a listed copy. Anything else, such as "..\\x", is refused.
pub fn listed(dir: &Path, name: &str) -> Option<PathBuf> {
    list(dir)
        .into_iter()
        .find(|b| b.name == name)
        .map(|b| dir.join(b.name))
}

/// Writes a whole, consistent copy to `target`, replacing it only when done.
pub fn copy_to(conn: &Connection, target: &Path) -> Result<()> {
    let mut part = target.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    if part.exists() {
        std::fs::remove_file(&part).map_err(io)?;
    }
    let text = part.to_string_lossy();
    let copied = conn.execute("VACUUM INTO ?1", [text.as_ref()]);
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&part);
        return Err(e.into());
    }
    std::fs::rename(&part, target).map_err(io)
}

fn save(conn: &Connection, dir: &Path, kind: BackupKind, taken: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).map_err(io)?;
    let path = dir.join(format!("{}{taken}.sqlite", kind.prefix()));
    copy_to(conn, &path)?;
    for old in list(dir)
        .iter()
        .filter(|b| b.kind == kind)
        .skip(kind.kept())
    {
        let _ = std::fs::remove_file(dir.join(&old.name));
    }
    Ok(path)
}

/// Today's copy, unless it is there already. A damaged database is reported
/// instead of being copied over a good backup.
pub fn daily(conn: &Connection, dir: &Path, now: &str) -> Result<()> {
    let today = time::day_key(now);
    let path = dir.join(format!("{}{today}.sqlite", BackupKind::Daily.prefix()));
    if path.exists() {
        return Ok(());
    }
    check_health(conn)?;
    save(conn, dir, BackupKind::Daily, today).map(|_| ())
}

fn check_health(conn: &Connection) -> Result<()> {
    let verdict: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if verdict == "ok" {
        Ok(())
    } else {
        Err(StoreError::Damaged(verdict))
    }
}

fn user_version(conn: &Connection) -> Result<i64> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

/// Opens a copy of `source` made at `work`, brought up to today's schema, and
/// checks that it really is one of ours. `source` itself is never written to.
fn open_copy(source: &Path, work: &Path) -> Result<Store> {
    remove_database(work);
    std::fs::copy(source, work).map_err(io)?;
    let conn = Connection::open(work)?;
    check_health(&conn)?;
    let version = user_version(&conn)?;
    if version > SCHEMA_VERSION {
        return Err(StoreError::TooNew);
    }
    let ours: bool = conn.query_row(
        "SELECT count(*) = 3 FROM sqlite_master
         WHERE type = 'table' AND name IN ('farms', 'app_meta', 'outbox')",
        [],
        |r| r.get(0),
    )?;
    if !ours {
        return Err(StoreError::NotABackup);
    }
    drop(conn);
    Store::open(work)
}

/// Deletes a scratch database with its side files.
fn remove_database(path: &Path) {
    for file in side_files(path) {
        let _ = std::fs::remove_file(file);
    }
}

/// The file and SQLite's `-wal` and `-shm` beside it.
fn side_files(path: &Path) -> [PathBuf; 3] {
    ["", "-wal", "-shm"].map(|suffix| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    })
}

fn contents(conn: &Connection) -> Result<BackupContents> {
    let farm_name = conn
        .query_row(
            "SELECT name FROM farms ORDER BY id = (SELECT value FROM app_meta WHERE key = 'active_farm_id') DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(StoreError::NotABackup)?;
    Ok(BackupContents {
        farm_name,
        flocks: conn.query_row(
            "SELECT count(*) FROM batches WHERE is_deleted = 0",
            [],
            |r| r.get(0),
        )?,
        last_change: conn.query_row(
            "SELECT max(at) FROM (SELECT created_at AS at FROM outbox UNION ALL SELECT last_synced_at FROM sync_state)",
            [],
            |r| r.get(0),
        )?,
        user_id: conn
            .query_row(
                "SELECT value FROM app_meta WHERE key = 'local_user_id'",
                [],
                |r| r.get(0),
            )
            .optional()?,
    })
}

/// Looks inside a backup without changing anything. `dir` is used for scratch.
pub fn inspect(source: &Path, dir: &Path) -> Result<BackupContents> {
    std::fs::create_dir_all(dir).map_err(io)?;
    let work = dir.join("checking.tmp");
    let found = open_copy(source, &work).and_then(|s| contents(s.conn()));
    remove_database(&work);
    // SQLite's own words for "this is not a database" mean little to people.
    match found {
        Err(e) if is_damage(&e) => Err(StoreError::NotABackup),
        other => other,
    }
}

/// Whether the database file itself is broken, as opposed to a bug or a lock.
/// No file, or one that no version of the app has written to.
fn is_blank(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(true);
    }
    let conn = Connection::open(path)?;
    let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    Ok(tables == 0 && user_version(&conn)? == 0)
}

fn is_damage(e: &StoreError) -> bool {
    let sqlite = |e: &rusqlite::Error| {
        matches!(
            e.sqlite_error_code(),
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
        )
    };
    match e {
        StoreError::Damaged(_) => true,
        StoreError::Sqlite(e) => sqlite(e),
        StoreError::Migration(rusqlite_migration::Error::RusqliteError { err, .. }) => sqlite(err),
        _ => false,
    }
}

impl Store {
    /// Replaces everything with the backup, after keeping a copy of what is
    /// there now. All or nothing: on any error the data stays as it was.
    pub fn restore(&mut self, source: &Path, dir: &Path, now: &str) -> Result<BackupContents> {
        std::fs::create_dir_all(dir).map_err(io)?;
        let work = dir.join("restoring.tmp");
        let result = (|| {
            let copy = open_copy(source, &work)?;
            let contents = contents(copy.conn())?;
            save(self.conn(), dir, BackupKind::BeforeRestore, &stamp(now))?;
            {
                let backup = Backup::new(copy.conn(), self.conn_mut())?;
                match backup.step(-1)? {
                    rusqlite::backup::StepResult::Done => {}
                    _ => return Err(StoreError::Busy),
                }
            }
            Ok(contents)
        })();
        remove_database(&work);
        self.conn().pragma_update(None, "journal_mode", "WAL")?;
        result
    }

    /// Opens the database at app start: keeps the copies described above and,
    /// if the file is damaged, puts the newest good backup in its place.
    pub fn open_safely(path: &Path, dir: &Path, now: &str) -> Result<(Self, Option<Recovered>)> {
        // Without this a lost database would quietly become a new, empty farm,
        // and a week of daily copies later the good ones would be gone too.
        let opened = match is_blank(path) {
            Ok(true) if !list(dir).is_empty() => Err(StoreError::Damaged(
                "the database is missing or empty, but there are backups".into(),
            )),
            Err(e) => Err(e),
            Ok(_) => Self::open_with_copies(path, dir, now),
        };
        match opened {
            Err(e) if is_damage(&e) => {
                tracing::error!(error = %e, "the local database cannot be used");
                let work = dir.join("recovering.tmp");
                let good = list(dir).into_iter().find(|b| {
                    let ok = open_copy(&dir.join(&b.name), &work).is_ok();
                    remove_database(&work);
                    ok
                });
                let Some(good) = good else { return Err(e) };
                let damaged = dir.join(format!("damaged-{}.sqlite", stamp(now)));
                let had_file = path.exists();
                for (from, to) in side_files(path).iter().zip(side_files(&damaged)) {
                    if from.exists() {
                        std::fs::rename(from, to).map_err(io)?;
                    }
                }
                std::fs::copy(dir.join(&good.name), path).map_err(io)?;
                Ok((
                    Self::open(path)?,
                    Some(Recovered {
                        backup: good.taken,
                        damaged: had_file.then_some(damaged),
                    }),
                ))
            }
            other => other.map(|store| (store, None)),
        }
    }

    fn open_with_copies(path: &Path, dir: &Path, now: &str) -> Result<Self> {
        if path.exists() {
            let conn = Connection::open(path)?;
            let version = user_version(&conn)?;
            if version > SCHEMA_VERSION {
                return Err(StoreError::TooNew);
            }
            if (1..SCHEMA_VERSION).contains(&version) {
                check_health(&conn)?;
                save(&conn, dir, BackupKind::BeforeUpdate, &stamp(now))?;
            }
        }
        let store = Self::open(path)?;
        match daily(store.conn(), dir, now) {
            Err(e) if is_damage(&e) => return Err(e),
            // A full disk must not keep people out of their records.
            Err(e) => tracing::error!(error = %e, "today's backup failed"),
            Ok(()) => {}
        }
        Ok(store)
    }
}
