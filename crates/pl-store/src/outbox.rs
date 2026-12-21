//! The outbox: local mutations waiting to reach the server, in local order.

use pl_domain::{new_id, time, Mutation};
use rusqlite::{params, Connection, Transaction};
use serde::Serialize;

use crate::Result;

pub fn append(tx: &Transaction<'_>, farm_id: &str, m: &Mutation) -> rusqlite::Result<String> {
    let mutation_id = new_id();
    tx.execute(
        "INSERT INTO outbox (mutation_id, name, args_json, farm_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            mutation_id,
            m.name(),
            m.args_json().to_string(),
            farm_id,
            time::now()
        ],
    )?;
    Ok(mutation_id)
}

/// What the status bar shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct OutboxCounts {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub pending: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub rejected: i64,
}

pub fn counts(conn: &Connection, farm_id: &str) -> Result<OutboxCounts> {
    Ok(conn.query_row(
        "SELECT
            COALESCE(SUM(status = 'pending'), 0),
            COALESCE(SUM(status = 'rejected'), 0)
         FROM outbox WHERE farm_id = ?1",
        [farm_id],
        |r| {
            Ok(OutboxCounts {
                pending: r.get(0)?,
                rejected: r.get(1)?,
            })
        },
    )?)
}

/// Pending mutations for a farm, oldest first.
pub fn pending(conn: &Connection, farm_id: &str) -> Result<Vec<(String, Mutation)>> {
    let mut stmt = conn.prepare(
        "SELECT mutation_id, name, args_json FROM outbox
         WHERE farm_id = ?1 AND status = 'pending' ORDER BY seq",
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, name, args) = row?;
        match Mutation::from_outbox(&name, &args) {
            Ok(m) => out.push((id, m)),
            Err(e) => tracing::error!(%id, %name, error = %e, "unreadable outbox row"),
        }
    }
    Ok(out)
}
