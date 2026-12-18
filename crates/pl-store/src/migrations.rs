//! Schema migrations, applied in order and tracked in `PRAGMA user_version`.
//! Append new migrations; never edit one that has shipped.

use rusqlite_migration::{Migrations, M};

pub(crate) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(V1_SYNC_CORE)])
}

/// Outbox of local mutations waiting to reach the server, and per-farm pull cursors.
const V1_SYNC_CORE: &str = r#"
CREATE TABLE outbox (
    seq          INTEGER PRIMARY KEY AUTOINCREMENT, -- local apply order; never a clock
    mutation_id  TEXT    NOT NULL UNIQUE,           -- UUIDv7, the server's idempotency key
    name         TEXT    NOT NULL,                  -- e.g. 'feeding.create'
    args_json    TEXT    NOT NULL,
    farm_id      TEXT    NOT NULL,
    created_at   TEXT    NOT NULL,                  -- display/audit only
    status       TEXT    NOT NULL DEFAULT 'pending'
                         CHECK (status IN ('pending', 'applied', 'rejected')),
    attempts     INTEGER NOT NULL DEFAULT 0,
    last_error   TEXT
);
CREATE INDEX outbox_farm_status_seq ON outbox (farm_id, status, seq);

CREATE TABLE sync_state (
    farm_id         TEXT    PRIMARY KEY,
    cursor          INTEGER NOT NULL DEFAULT 0,     -- server syncVersion already applied
    last_synced_at  TEXT,
    last_error      TEXT
);
"#;
