//! Keeping this database in step with the server.
//!
//! Local rows are always "what the server last sent, plus my unsent changes on
//! top". To take in new server rows the unsent changes are first undone, then
//! the server's rows are written, then the unsent changes are run again
//! (a rebase). Undoing works from `base_rows`: before a local change touches a
//! row for the first time, temporary triggers save the row as the server sent it.
//!
//! Pulled pages wait in `sync_inbox` until the last one is here, so people
//! never see half a farm and an interrupted first load goes on where it stopped.

use pl_domain::{time, Mutation};
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{apply, context, Result, Store};

/// How a synced table's rows belong to a farm.
#[derive(Clone, Copy)]
enum Owner {
    /// This column holds the farm id.
    Farm(&'static str),
    /// Through a parent: key column, parent table, the parent's farm column.
    Parent(&'static str, &'static str, &'static str),
    /// People; shared between farms.
    Shared,
}
use Owner::{Farm, Parent, Shared};

/// The tables that mirror the server's, by their server names. The server's own
/// list is `src/lib/desktop/sync-tables.ts` in the web app.
const TABLES: [(&str, Owner); 29] = [
    ("users", Shared),
    ("farms", Farm("id")),
    ("farm_members", Farm("farmId")),
    ("user_permissions", Farm("farm_id")),
    ("farm_settings", Farm("farmId")),
    ("sales_settings", Farm("farm_id")),
    ("houses", Farm("farmId")),
    ("batches", Farm("farmId")),
    ("isolation_rooms", Farm("farmId")),
    ("mortality", Farm("farmId")),
    ("egg_categories", Farm("farmId")),
    ("egg_production", Farm("farmId")),
    ("inventory", Farm("farmId")),
    ("feed_formulations", Farm("farmId")),
    (
        "feed_formulation_ingredients",
        Parent("formulationId", "feed_formulations", "farmId"),
    ),
    ("daily_feeding_logs", Farm("farmId")),
    ("weight_records", Farm("farmId")),
    ("vaccination_schedules", Farm("farmId")),
    ("medication_schedules", Farm("farmId")),
    ("customers", Farm("farmId")),
    ("suppliers", Farm("farmId")),
    ("orders", Farm("farmId")),
    ("order_items", Parent("orderId", "orders", "farmId")),
    ("order_item_batch_allocations", Farm("farm_id")),
    ("expenses", Farm("farmId")),
    ("expense_allocations", Farm("farm_id")),
    ("financial_transactions", Farm("farm_id")),
    ("audit_logs", Farm("farm_id")),
    ("delete_logs", Farm("farm_id")),
];

/// The server's word on a change this computer pushed; sent like a table.
const OUTCOMES: &str = "sync_mutations";

/// Set in `app_meta` between writing the server's rows and running the unsent
/// changes again, in case the app is killed there.
const REPLAY: &str = "sync_replay_needed";

// ---------------------------------------------------------------- wire types

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Change {
    Upsert {
        table: String,
        row: Map<String, Value>,
    },
    Delete {
        table: String,
        id: String,
    },
}

/// One answer of `GET /api/desktop/sync/pull`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PulledPage {
    pub changes: Vec<Change>,
    pub next_cursor: String,
    pub has_more: bool,
    /// What this person may see has changed: the farm starts over.
    #[serde(default)]
    pub reset: bool,
}

/// A change on its way to the server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outgoing {
    pub mutation_id: String,
    pub name: String,
    pub args: Value,
    pub client_created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Outcome {
    Applied,
    Rejected { error: Rejection },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Rejection {
    pub code: String,
    pub message: String,
}

// ---------------------------------------------------------------- state

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncState {
    /// Where the last complete pull ended; None until the farm is loaded.
    pub cursor: Option<String>,
    pub last_synced_at: Option<String>,
    pub last_error: Option<String>,
    /// A change the server cannot take yet, holding back the ones after it.
    pub blocked_by: Option<String>,
    /// Records waiting in the inbox: how far a first load has come.
    pub loading: i64,
}

/// A change the server refused, to show under "Sync issues".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SyncIssue {
    pub mutation_id: String,
    pub name: String,
    pub created_at: String,
    pub reason: String,
}

fn ensure_state(conn: &Connection, farm_id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO sync_state (farm_id) VALUES (?1) ON CONFLICT DO NOTHING",
        [farm_id],
    )?;
    Ok(())
}

pub fn state(conn: &Connection, farm_id: &str) -> Result<SyncState> {
    let mut state = conn
        .query_row(
            "SELECT cursor, last_synced_at, last_error, blocked_by FROM sync_state WHERE farm_id = ?1",
            [farm_id],
            |r| {
                Ok(SyncState {
                    cursor: r.get(0)?,
                    last_synced_at: r.get(1)?,
                    last_error: r.get(2)?,
                    blocked_by: r.get(3)?,
                    loading: 0,
                })
            },
        )
        .optional()?
        .unwrap_or_default();
    state.loading = conn.query_row(
        "SELECT count(*) FROM sync_inbox WHERE farm_id = ?1",
        [farm_id],
        |r| r.get(0),
    )?;
    Ok(state)
}

pub fn set_error(conn: &Connection, farm_id: &str, error: Option<&str>) -> Result<()> {
    ensure_state(conn, farm_id)?;
    conn.execute(
        "UPDATE sync_state SET last_error = ?2 WHERE farm_id = ?1",
        [Some(farm_id), error],
    )?;
    Ok(())
}

pub fn set_blocked(conn: &Connection, farm_id: &str, by: Option<&str>) -> Result<()> {
    ensure_state(conn, farm_id)?;
    conn.execute(
        "UPDATE sync_state SET blocked_by = ?2 WHERE farm_id = ?1",
        [Some(farm_id), by],
    )?;
    Ok(())
}

/// The cursor to ask the server with: after the last page here, complete or not.
pub fn next_cursor(conn: &Connection, farm_id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT coalesce(inbox_cursor, cursor) FROM sync_state WHERE farm_id = ?1",
            [farm_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

// ---------------------------------------------------------------- pushing

/// The oldest unsent changes, in the order they were made.
pub fn next_batch(conn: &Connection, farm_id: &str, limit: usize) -> Result<Vec<Outgoing>> {
    let mut stmt = conn.prepare(
        "SELECT mutation_id, name, args_json, created_at FROM outbox
         WHERE farm_id = ?1 AND status = 'pending' ORDER BY seq LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![farm_id, limit as i64], |r| {
        Ok(Outgoing {
            mutation_id: r.get(0)?,
            name: r.get(1)?,
            args: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
            client_created_at: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Notes the server's answers. An applied change stays, as `sent`, until a pull
/// confirms it: until then the server's rows may not show it yet.
pub fn record_outcomes(conn: &mut Connection, outcomes: &[(String, Outcome)]) -> Result<()> {
    let tx = conn.transaction()?;
    for (id, outcome) in outcomes {
        match outcome {
            Outcome::Applied => {
                tx.execute(
                    "UPDATE outbox SET status = 'sent', last_error = NULL WHERE mutation_id = ?1 AND status = 'pending'",
                    [id],
                )?;
            }
            Outcome::Rejected { error } => reject(&tx, id, &error.message)?,
        }
    }
    tx.commit()?;
    Ok(())
}

fn reject(tx: &Transaction<'_>, id: &str, reason: &str) -> rusqlite::Result<()> {
    let n = tx.execute(
        "UPDATE outbox SET status = 'rejected', last_error = ?2 WHERE mutation_id = ?1 AND status <> 'rejected'",
        [id, reason],
    )?;
    if n > 0 {
        // Its effects on the local rows have to go.
        set_replay(tx)?;
    }
    Ok(())
}

/// Counts a failed try of the first waiting change.
pub fn note_retry(conn: &Connection, mutation_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE outbox SET attempts = attempts + 1 WHERE mutation_id = ?1",
        [mutation_id],
    )?;
    Ok(())
}

pub fn issues(conn: &Connection, farm_id: &str) -> Result<Vec<SyncIssue>> {
    let mut stmt = conn.prepare(
        "SELECT mutation_id, name, created_at, coalesce(last_error, '') FROM outbox
         WHERE farm_id = ?1 AND status = 'rejected' ORDER BY seq DESC",
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok(SyncIssue {
            mutation_id: r.get(0)?,
            name: r.get(1)?,
            created_at: r.get(2)?,
            reason: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Takes a refused change off the list. Its effects are already gone.
pub fn dismiss_issue(conn: &Connection, mutation_id: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM outbox WHERE mutation_id = ?1 AND status = 'rejected'",
        [mutation_id],
    )?;
    Ok(())
}

// ---------------------------------------------------------------- pulling

/// Puts one page in the inbox and moves the inbox cursor, together.
pub fn stage(conn: &mut Connection, farm_id: &str, page: &PulledPage) -> Result<()> {
    let tx = conn.transaction()?;
    ensure_state(&tx, farm_id)?;
    if page.reset {
        tx.execute("DELETE FROM sync_inbox WHERE farm_id = ?1", [farm_id])?;
        tx.execute(
            "UPDATE sync_state SET inbox_reset = 1 WHERE farm_id = ?1",
            [farm_id],
        )?;
    }
    {
        let mut insert = tx.prepare(
            "INSERT INTO sync_inbox (farm_id, table_name, row_id, row_json) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for change in &page.changes {
            match change {
                Change::Upsert { table, row } => {
                    let id = row.get("id").and_then(Value::as_str).unwrap_or_default();
                    insert.execute(params![
                        farm_id,
                        table,
                        id,
                        Value::Object(row.clone()).to_string()
                    ])?;
                }
                Change::Delete { table, id } => {
                    insert.execute(params![farm_id, table, id, None::<String>])?;
                }
            }
        }
    }
    tx.execute(
        "UPDATE sync_state SET inbox_cursor = ?2, inbox_complete = ?3 WHERE farm_id = ?1",
        params![farm_id, page.next_cursor, !page.has_more],
    )?;
    tx.commit()?;
    Ok(())
}

fn set_replay(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, '1') ON CONFLICT (key) DO NOTHING",
        [REPLAY],
    )?;
    Ok(())
}

fn replay_needed(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM app_meta WHERE key = ?1)",
        [REPLAY],
        |r| r.get(0),
    )
}

fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare("SELECT name FROM pragma_table_info(?1)")?
        .query_map([table], |r| r.get(0))?
        .collect()
}

fn to_sql(value: Option<&Value>) -> Sql {
    match value {
        None | Some(Value::Null) => Sql::Null,
        Some(Value::Bool(b)) => Sql::Integer((*b).into()),
        Some(Value::Number(n)) => n
            .as_i64()
            .map_or_else(|| Sql::Text(n.to_string()), Sql::Integer),
        Some(Value::String(s)) => Sql::Text(s.clone()),
        Some(json) => Sql::Text(json.to_string()),
    }
}

/// Writes whole rows. Run with foreign keys off: a person may see a record but
/// not the one it points to, and REPLACE must not delete a row's children.
/// A row keeps its rowid, which settles the order of entries with the same date.
struct RowWriter<'c> {
    conn: &'c Connection,
    known: std::collections::HashMap<String, (Vec<String>, String)>,
}

impl<'c> RowWriter<'c> {
    fn new(conn: &'c Connection) -> Self {
        Self {
            conn,
            known: Default::default(),
        }
    }

    /// Unknown tables are skipped: a newer server may send more than this version keeps.
    fn write(&mut self, table: &str, row: &Map<String, Value>) -> rusqlite::Result<()> {
        if !self.known.contains_key(table) {
            if !TABLES.iter().any(|(name, _)| *name == table) {
                return Ok(());
            }
            let cols = columns(self.conn, table)?;
            let names: Vec<_> = cols.iter().map(|c| format!("\"{c}\"")).collect();
            let marks: Vec<_> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
            let id = 1 + cols.iter().position(|c| c == "id").unwrap_or_default();
            let sql = format!(
                "INSERT OR REPLACE INTO \"{table}\" (rowid, {}) VALUES ((SELECT rowid FROM \"{table}\" WHERE id = ?{id}), {})",
                names.join(", "),
                marks.join(", ")
            );
            self.known.insert(table.to_owned(), (cols, sql));
        }
        let (cols, sql) = &self.known[table];
        self.conn
            .prepare_cached(sql)?
            .execute(params_from_iter(cols.iter().map(|c| to_sql(row.get(c)))))?;
        Ok(())
    }

    fn delete(&self, table: &str, id: &str) -> rusqlite::Result<()> {
        if TABLES.iter().any(|(name, _)| *name == table) {
            self.conn
                .prepare_cached(&format!("DELETE FROM \"{table}\" WHERE id = ?1"))?
                .execute([id])?;
        }
        Ok(())
    }
}

/// Puts back every row that unsent changes touched.
fn undo_local(tx: &Connection) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare("SELECT table_name, row_id, row_json FROM base_rows")?;
    let rows: Vec<(String, String, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut writer = RowWriter::new(tx);
    // Rows made here go first, so that none is in the way of an older one.
    for (table, id, _) in rows.iter().filter(|r| r.2.is_none()) {
        writer.delete(table, id)?;
    }
    for (table, _, json) in &rows {
        if let Some(Ok(Value::Object(row))) = json.as_deref().map(serde_json::from_str) {
            writer.write(table, &row)?;
        }
    }
    tx.execute("DELETE FROM base_rows", [])?;
    Ok(())
}

fn clear_farm(tx: &Connection, farm_id: &str) -> rusqlite::Result<()> {
    // Children before the parents that say whose they are.
    for (table, owner) in TABLES.iter().rev() {
        let sql = match owner {
            // The farm itself stays: the app is open on it.
            Farm("id") | Shared => continue,
            Farm(column) => format!("DELETE FROM \"{table}\" WHERE \"{column}\" = ?1"),
            Parent(key, parent, column) => format!(
                "DELETE FROM \"{table}\" WHERE \"{key}\" IN (SELECT id FROM \"{parent}\" WHERE \"{column}\" = ?1)"
            ),
        };
        tx.execute(&sql, [farm_id])?;
    }
    Ok(())
}

/// Writes everything in the farm's inbox and moves its cursor, once the last page is here.
fn take_inbox(tx: &Transaction<'_>, farm_id: &str) -> Result<()> {
    let (reset, complete): (bool, bool) = tx.query_row(
        "SELECT inbox_reset, inbox_complete FROM sync_state WHERE farm_id = ?1",
        [farm_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if !complete {
        return Ok(());
    }
    if reset {
        clear_farm(tx, farm_id)?;
    }
    let mut writer = RowWriter::new(tx);
    let mut stmt = tx.prepare(
        "SELECT table_name, row_id, row_json FROM sync_inbox WHERE farm_id = ?1 ORDER BY seq",
    )?;
    let mut rows = stmt.query([farm_id])?;
    while let Some(r) = rows.next()? {
        let (table, id): (String, String) = (r.get(0)?, r.get(1)?);
        let row = r
            .get::<_, Option<String>>(2)?
            .and_then(|json| serde_json::from_str::<Map<String, Value>>(&json).ok());
        match row {
            Some(row) if table == OUTCOMES => settle(tx, &id, &row)?,
            Some(row) => writer.write(&table, &row)?,
            None => writer.delete(&table, &id)?,
        }
    }
    tx.execute("DELETE FROM sync_inbox WHERE farm_id = ?1", [farm_id])?;
    tx.execute(
        "UPDATE sync_state SET cursor = inbox_cursor, inbox_cursor = NULL, inbox_reset = 0, inbox_complete = 0 WHERE farm_id = ?1",
        [farm_id],
    )?;
    Ok(())
}

/// A pushed change came back through the change log: it is done with.
fn settle(tx: &Transaction<'_>, id: &str, row: &Map<String, Value>) -> rusqlite::Result<()> {
    if row.get("status").and_then(Value::as_str) == Some("applied") {
        tx.execute("DELETE FROM outbox WHERE mutation_id = ?1", [id])?;
        return Ok(());
    }
    let reason = row
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("The server refused this change");
    reject(tx, id, reason)
}

fn capture(conn: &Connection, on: bool) -> rusqlite::Result<()> {
    conn.execute("UPDATE temp.sync_capture SET enabled = ?1", [on])?;
    Ok(())
}

impl Store {
    /// Starts saving the server's version of each row before a local change
    /// touches it. For databases of a signed-in account; call once after opening.
    pub fn track_changes(&mut self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS sync_capture (enabled INTEGER NOT NULL);
             DELETE FROM temp.sync_capture;
             INSERT INTO temp.sync_capture VALUES (1);",
        )?;
        for (table, _) in TABLES {
            let old = columns(&self.conn, table)?
                .iter()
                .map(|c| format!("'{c}', OLD.\"{c}\""))
                .collect::<Vec<_>>()
                .join(", ");
            // Not INSERT OR IGNORE: inside a trigger the outer statement's own
            // conflict rule would replace it.
            let save = |row: &str, value: &str| {
                format!(
                    "INSERT INTO base_rows (table_name, row_id, row_json)
                     SELECT '{table}', {row}.id, {value}
                     WHERE NOT EXISTS (SELECT 1 FROM base_rows WHERE table_name = '{table}' AND row_id = {row}.id);"
                )
            };
            let when = "WHEN (SELECT enabled FROM sync_capture)";
            self.conn.execute_batch(&format!(
                "DROP TRIGGER IF EXISTS temp.sync_{table}_insert;
                 DROP TRIGGER IF EXISTS temp.sync_{table}_update;
                 DROP TRIGGER IF EXISTS temp.sync_{table}_delete;
                 CREATE TEMP TRIGGER sync_{table}_insert AFTER INSERT ON main.\"{table}\" {when} BEGIN {} END;
                 CREATE TEMP TRIGGER sync_{table}_update BEFORE UPDATE ON main.\"{table}\" {when} BEGIN {} END;
                 CREATE TEMP TRIGGER sync_{table}_delete BEFORE DELETE ON main.\"{table}\" {when} BEGIN {} END;",
                save("NEW", "NULL"),
                save("OLD", &format!("json_object({old})")),
                save("OLD", &format!("json_object({old})")),
            ))?;
        }
        // The app was killed between the two halves of a rebase.
        self.finish_rebase()
    }

    /// Takes in the farm's pulled rows, if a whole pull is waiting, and drops the
    /// effects of refused changes. True when local rows may have changed.
    pub fn rebase(&mut self, farm_id: &str) -> Result<bool> {
        let waiting: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sync_state s WHERE s.farm_id = ?1 AND s.inbox_complete = 1
                 AND (s.inbox_reset = 1 OR EXISTS (SELECT 1 FROM sync_inbox i WHERE i.farm_id = ?1)))",
            [farm_id],
            |r| r.get(0),
        )?;
        if !waiting && !replay_needed(&self.conn)? {
            // Nothing new, but the farm counts as loaded and the cursor moves.
            self.conn.execute(
                "UPDATE sync_state SET cursor = inbox_cursor, inbox_cursor = NULL, inbox_complete = 0
                 WHERE farm_id = ?1 AND inbox_complete = 1",
                [farm_id],
            )?;
            return Ok(false);
        }

        // Cannot be changed inside a transaction, and must come back on whatever happens.
        self.conn.pragma_update(None, "foreign_keys", "OFF")?;
        let written = self.write_server_rows(farm_id);
        self.conn.pragma_update(None, "foreign_keys", "ON")?;
        written?;
        self.finish_rebase()?;
        Ok(true)
    }

    fn write_server_rows(&mut self, farm_id: &str) -> Result<()> {
        capture(&self.conn, false)?;
        let result = (|| {
            let tx = self.conn.transaction()?;
            undo_local(&tx)?;
            ensure_state(&tx, farm_id)?;
            take_inbox(&tx, farm_id)?;
            set_replay(&tx)?;
            tx.commit()?;
            Ok(())
        })();
        capture(&self.conn, true)?;
        result
    }

    /// Runs the unsent changes again, oldest first. One that no longer fits (its
    /// record was deleted elsewhere) has no effect here; the server decides on it.
    fn finish_rebase(&mut self) -> Result<()> {
        if !replay_needed(&self.conn)? {
            return Ok(());
        }
        let user_id: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM app_meta WHERE key = 'local_user_id'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let waiting: Vec<(String, String, String, String)> = self
            .conn
            .prepare(
                "SELECT mutation_id, farm_id, name, args_json FROM outbox
                 WHERE status IN ('pending', 'sent') ORDER BY seq",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;

        let tx = self.conn.transaction()?;
        for (id, farm_id, name, args) in waiting {
            let (Some(user_id), Ok(mutation)) = (&user_id, Mutation::from_outbox(&name, &args))
            else {
                tracing::error!(%id, %name, "an unsent change could not be read");
                continue;
            };
            let ctx = context::load(&tx, user_id, &farm_id)?;
            tx.execute_batch("SAVEPOINT one_change")?;
            match apply::apply(&tx, &ctx, mutation) {
                Ok(_) => tx.execute_batch("RELEASE one_change")?,
                Err(error) => {
                    tracing::info!(%id, %name, %error, "an unsent change has no effect any more");
                    tx.execute_batch("ROLLBACK TO one_change; RELEASE one_change")?;
                }
            }
        }
        tx.execute("DELETE FROM app_meta WHERE key = ?1", [REPLAY])?;
        tx.commit()?;
        Ok(())
    }

    /// Notes that a full cycle with the server is done.
    pub fn synced(&mut self, farm_id: &str) -> Result<()> {
        ensure_state(&self.conn, farm_id)?;
        self.conn.execute(
            "UPDATE sync_state SET last_synced_at = ?2, last_error = NULL WHERE farm_id = ?1",
            [farm_id, &time::now()],
        )?;
        Ok(())
    }
}

/// The local columns of every synced table, for checking against the server's list.
pub fn synced_columns(conn: &Connection) -> Result<Vec<(&'static str, Vec<String>)>> {
    TABLES
        .iter()
        .map(|(table, _)| Ok((*table, columns(conn, table)?)))
        .collect()
}
