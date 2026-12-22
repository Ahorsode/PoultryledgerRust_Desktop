//! Local SQLite store: schema and migrations, repositories, the outbox of
//! pending mutations and per-farm sync cursors.
//!
//! Conventions (used everywhere in the desktop app):
//! - ids are TEXT (server cuid or desktop UUIDv7);
//! - money is TEXT holding a `rust_decimal` value;
//! - timestamps are UTC RFC 3339 TEXT with milliseconds, e.g. `2026-12-14T09:30:00.000Z`.

mod health;
mod migrations;

pub mod admin;
pub mod analytics;
pub mod apply;
mod apply_admin;
pub mod apply_finance;
mod apply_inventory;
mod apply_sales;
pub mod backup;
pub mod batch_finance;
pub mod context;
pub mod dashboard;
pub mod detail;
pub mod finance;
pub mod inventory;
pub mod outbox;
pub mod partners;
pub mod profile;
pub mod reports;
pub mod sales;
pub mod sync;
pub mod views;

use std::path::Path;

use rusqlite::Connection;

pub use rusqlite;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("migration: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("file: {0}")]
    File(std::io::Error),
    #[error("the database is damaged: {0}")]
    Damaged(String),
    #[error("This file is not a Poultry Ledger backup, or it is damaged.")]
    NotABackup,
    #[error("These records were saved by a newer version of Poultry Ledger. Update the app to open them.")]
    TooNew,
    #[error("The database is busy. Try again.")]
    Busy,
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// One account's local database.
pub struct Store {
    conn: Connection,
    read_only: Option<&'static str>,
}

impl Store {
    /// Opens (or creates) the database file and brings its schema up to date.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    /// A private in-memory database, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrations::migrations().to_latest(&mut conn)?;
        Ok(Self {
            conn,
            read_only: None,
        })
    }

    /// The schema version (`PRAGMA user_version`) after migrations.
    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// While set, changes are refused with this reason; reading goes on.
    pub fn set_read_only(&mut self, reason: Option<&'static str>) {
        self.read_only = reason;
    }

    pub fn read_only(&self) -> Option<&'static str> {
        self.read_only
    }

    /// Applies one user action and queues it for sync, in one transaction:
    /// either both happen or neither does.
    pub fn run_mutation(
        &mut self,
        ctx: &pl_domain::access::AuthContext,
        m: pl_domain::Mutation,
    ) -> std::result::Result<String, apply::ApplyError> {
        if let Some(reason) = self.read_only {
            return Err(pl_domain::DomainError::failed(reason).into());
        }
        let tx = self.conn.transaction()?;
        let stored = apply::apply(&tx, ctx, m)?;
        let mutation_id = outbox::append(&tx, &ctx.farm_id, &stored)?;
        tx.commit()?;
        Ok(mutation_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        migrations::migrations().validate().unwrap();
    }

    #[test]
    fn opens_in_memory_with_foreign_keys() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.schema_version().unwrap(), migrations::SCHEMA_VERSION);
        let fk: i64 = store
            .conn()
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
    }

    #[test]
    fn file_database_uses_wal_and_reopens() {
        let dir = std::env::temp_dir().join(format!("pl-store-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.sqlite");
        {
            let store = Store::open(&path).unwrap();
            let mode: String = store
                .conn()
                .pragma_query_value(None, "journal_mode", |r| r.get(0))
                .unwrap();
            assert_eq!(mode.to_lowercase(), "wal");
            store
                .conn()
                .execute(
                    "INSERT INTO outbox (mutation_id, name, args_json, farm_id, created_at)
                     VALUES ('m1', 'house.create', '{}', 'f1', '2026-12-14T09:30:00.000Z')",
                    [],
                )
                .unwrap();
        }
        let store = Store::open(&path).unwrap();
        let (status, attempts): (String, i64) = store
            .conn()
            .query_row(
                "SELECT status, attempts FROM outbox WHERE mutation_id = 'm1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "pending");
        assert_eq!(attempts, 0);
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn outbox_rejects_unknown_status() {
        let store = Store::open_in_memory().unwrap();
        let err = store.conn().execute(
            "INSERT INTO outbox (mutation_id, name, args_json, farm_id, created_at, status)
             VALUES ('m1', 'x', '{}', 'f1', '2026-12-14T09:30:00.000Z', 'done')",
            [],
        );
        assert!(err.is_err());
    }
}
