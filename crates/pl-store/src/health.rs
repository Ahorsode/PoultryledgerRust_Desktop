//! Health stock rules (`health-actions.ts`): finding a vaccine or medicine by
//! name, taking it from stock when a schedule is completed, putting it back,
//! and the one-time-use checks. Names are matched ignoring case, as Prisma's
//! `mode: "insensitive"` does; categories are matched exactly.

use pl_domain::health::{self, health_categories, normalize_usage, same_name, COMPLETED, ONE_TIME};
use pl_domain::money::Quantity;
use pl_domain::DomainError;
use rusqlite::{params, Connection};

use crate::apply::{ApplyError, Result};

pub(crate) struct HealthItem {
    pub id: String,
    pub item_name: String,
    pub stock: Quantity,
    pub unit: String,
    pub usage_type: Option<String>,
    pub category: Option<String>,
}

fn quantity(text: Option<String>) -> Quantity {
    text.and_then(|t| Quantity::from_db_text(&t).ok())
        .unwrap_or(Quantity::ZERO)
}

/// Health stock not deleted, by name.
pub(crate) fn health_items(conn: &Connection, farm_id: &str) -> rusqlite::Result<Vec<HealthItem>> {
    let list = health_categories()
        .map(|c| format!("'{c}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        r#"SELECT id, "itemName", "stockLevel", unit, "usageType", category FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 0 AND category IN ({list})
           ORDER BY "itemName" ASC, rowid ASC"#
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok(HealthItem {
            id: r.get(0)?,
            item_name: r.get(1)?,
            stock: quantity(r.get(2)?),
            unit: r.get(3)?,
            usage_type: r.get(4)?,
            category: r.get(5)?,
        })
    })?;
    rows.collect()
}

/// `findHealthInventoryItem`.
pub(crate) fn find_item(
    conn: &Connection,
    farm_id: &str,
    name: &str,
) -> rusqlite::Result<Option<HealthItem>> {
    Ok(health_items(conn, farm_id)?
        .into_iter()
        .find(|i| same_name(&i.item_name, name)))
}

/// Completed one-time schedules, of either kind, for this name.
fn completed_one_time(conn: &Connection, farm_id: &str, name: &str) -> rusqlite::Result<usize> {
    let mut count = 0;
    for kind in [
        health::ScheduleKind::Vaccination,
        health::ScheduleKind::Medication,
    ] {
        let sql = format!(
            r#"SELECT {} FROM {} WHERE "farmId" = ?1 AND status = 'COMPLETED' AND "usageType" = 'ONE_TIME'"#,
            kind.name_column(),
            kind.table()
        );
        let mut stmt = conn.prepare(&sql)?;
        let names = stmt.query_map([farm_id], |r| r.get::<_, String>(0))?;
        for n in names {
            if same_name(&n?, name) {
                count += 1;
            }
        }
    }
    Ok(count)
}

/// `isOneTimeItemUsedUp`: hidden from the vaccine and medicine lists.
pub(crate) fn is_used_up(
    conn: &Connection,
    farm_id: &str,
    item: &HealthItem,
) -> rusqlite::Result<bool> {
    if normalize_usage(item.usage_type.as_deref()) != ONE_TIME {
        return Ok(false);
    }
    if item.stock <= Quantity::ZERO {
        return Ok(true);
    }
    Ok(completed_one_time(conn, farm_id, &item.item_name)? > 0)
}

fn db(fail: &str) -> impl Fn(rusqlite::Error) -> ApplyError + '_ {
    move |e| {
        tracing::warn!(error = %e, "{fail}");
        DomainError::failed(fail).into()
    }
}

fn set_stock(conn: &Connection, id: &str, level: Quantity, at: &str, fail: &str) -> Result<()> {
    conn.execute(
        r#"UPDATE inventory SET "stockLevel" = ?2, "updatedAt" = ?3 WHERE id = ?1"#,
        params![id, level.to_db_text(), at],
    )
    .map_err(db(fail))?;
    Ok(())
}

/// `assertOneTimeHealthItemAvailable`.
pub(crate) fn assert_one_time_available(
    conn: &Connection,
    farm_id: &str,
    name: &str,
    fail: &str,
) -> Result<()> {
    let Some(item) = find_item(conn, farm_id, name).map_err(db(fail))? else {
        return Ok(());
    };
    if normalize_usage(item.usage_type.as_deref()) != ONE_TIME {
        return Ok(());
    }
    if item.stock <= Quantity::ZERO {
        return Err(DomainError::failed(health::one_time_used(name)).into());
    }
    if completed_one_time(conn, farm_id, name).map_err(db(fail))? > 0 {
        return Err(DomainError::failed(health::one_time_applied(name)).into());
    }
    Ok(())
}

/// `consumeHealthInventory`: one-time items go to zero, measured ones lose the amount.
pub(crate) fn consume(
    conn: &Connection,
    farm_id: &str,
    name: &str,
    usage_type: Option<&str>,
    amount: Option<Quantity>,
    at: &str,
    fail: &str,
) -> Result<()> {
    let Some(item) = find_item(conn, farm_id, name).map_err(db(fail))? else {
        return Ok(());
    };
    let usage = normalize_usage(usage_type.or(item.usage_type.as_deref()));
    if item.stock <= Quantity::ZERO {
        return Err(DomainError::failed(health::no_longer_in_stock(name)).into());
    }
    if usage == ONE_TIME {
        return set_stock(conn, &item.id, Quantity::ZERO, at, fail);
    }
    let deduct = amount.unwrap_or(Quantity::ZERO);
    if deduct <= Quantity::ZERO {
        return Err(DomainError::failed(health::use_quantity_invalid(name)).into());
    }
    if item.stock < deduct {
        return Err(
            DomainError::failed(health::not_enough(name, item.stock, &item.unit, deduct)).into(),
        );
    }
    set_stock(
        conn,
        &item.id,
        (item.stock - deduct).max(Quantity::ZERO),
        at,
        fail,
    )
}

/// `restoreHealthInventory`: a one-time item is back to one, a measured one gets the amount back.
pub(crate) fn restore(
    conn: &Connection,
    farm_id: &str,
    name: &str,
    usage_type: Option<&str>,
    amount: Option<Quantity>,
    at: &str,
    fail: &str,
) -> Result<()> {
    let Some(item) = find_item(conn, farm_id, name).map_err(db(fail))? else {
        return Ok(());
    };
    if normalize_usage(usage_type.or(item.usage_type.as_deref())) == ONE_TIME {
        return set_stock(
            conn,
            &item.id,
            Quantity::from_db_text("1").expect("one"),
            at,
            fail,
        );
    }
    let back = amount.unwrap_or(Quantity::ZERO);
    if back <= Quantity::ZERO {
        return Ok(());
    }
    set_stock(conn, &item.id, item.stock + back, at, fail)
}

/// Whether a stored status is "completed".
pub(crate) fn is_completed(status: &str) -> bool {
    status == COMPLETED
}
