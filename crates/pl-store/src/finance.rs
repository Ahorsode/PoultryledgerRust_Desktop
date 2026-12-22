//! The Finance hub's reads: `getFinancialTransactions`, the flocks and health
//! stock without a cost (finance `page.tsx`), and the flocks a cost can be split
//! between (`getActiveExpenseAllocationBatches`).

use pl_domain::finance::{expense_category_label, HEALTH_STOCK_COST_PREFIX};
use pl_domain::health::{is_health_category, is_vaccine_category};
use pl_domain::{Decimal, Money};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::Result;

fn money(text: Option<String>) -> Money {
    text.and_then(|t| Money::from_db_text(&t).ok())
        .unwrap_or(Money::ZERO)
}

/// One ledger line: a manual entry, or an expense logged elsewhere (read-only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntryView {
    pub id: String,
    /// REVENUE or EXPENSE.
    #[serde(rename = "type")]
    pub kind: String,
    pub category: String,
    pub amount: String,
    pub payment_status: String,
    pub payment_method: String,
    pub reference_num: Option<String>,
    pub transaction_date: String,
    pub description: Option<String>,
    /// LEDGER or EXPENSE.
    pub source: String,
}

/// `getFinancialTransactions`: live entries and live expenses, newest first.
pub fn ledger(conn: &Connection, farm_id: &str) -> Result<Vec<LedgerEntryView>> {
    let mut stmt = conn.prepare(
        "SELECT id, type, category, amount, payment_status, payment_method, reference_num, transaction_date,
                description
         FROM financial_transactions
         WHERE farm_id = ?1 AND is_deleted = 0 AND deleted_at IS NULL
         ORDER BY transaction_date DESC, rowid DESC",
    )?;
    let mut rows: Vec<LedgerEntryView> = stmt
        .query_map([farm_id], |r| {
            Ok(LedgerEntryView {
                id: r.get(0)?,
                kind: r.get(1)?,
                category: r.get(2)?,
                amount: money(r.get(3)?).to_db_text(),
                payment_status: r.get(4)?,
                payment_method: r.get(5)?,
                reference_num: r.get(6)?,
                transaction_date: r.get(7)?,
                description: r.get(8)?,
                source: "LEDGER".into(),
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut stmt = conn.prepare(
        r#"SELECT id, category, amount, expense_date, description FROM expenses
           WHERE "farmId" = ?1 AND is_deleted = 0 ORDER BY expense_date DESC, rowid DESC"#,
    )?;
    for e in stmt.query_map([farm_id], |r| {
        let category: Option<String> = r.get(1)?;
        Ok(LedgerEntryView {
            id: r.get(0)?,
            kind: "EXPENSE".into(),
            category: expense_category_label(category.as_deref().unwrap_or("")),
            amount: money(r.get(2)?).to_db_text(),
            payment_status: "PAID".into(),
            payment_method: "Operational".into(),
            reference_num: None,
            transaction_date: r.get(3)?,
            description: r.get(4)?,
            source: "EXPENSE".into(),
        })
    })? {
        rows.push(e?);
    }
    // A stable sort, newest first: ledger rows stay ahead of expenses on the same instant.
    rows.sort_by(|a, b| {
        let t = |d: &str| pl_domain::time::epoch_millis(d).unwrap_or(0);
        t(&b.transaction_date).cmp(&t(&a.transaction_date))
    });
    Ok(rows)
}

/// An active flock with no buying cost yet (`MissingCostPrompt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MissingCostBatchView {
    pub id: String,
    pub batch_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub initial_count: i64,
    #[serde(rename = "type")]
    pub kind: String,
}

/// Active flocks whose `initialCostActual` is empty or zero.
pub fn missing_cost_batches(conn: &Connection, farm_id: &str) -> Result<Vec<MissingCostBatchView>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, "batchName", "initialCount", type, "initialCostActual" FROM batches
           WHERE "farmId" = ?1 AND status = 'active' AND is_deleted = 0 ORDER BY rowid"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok((
            MissingCostBatchView {
                id: r.get(0)?,
                batch_name: r.get(1)?,
                initial_count: r.get(2)?,
                kind: r.get(3)?,
            },
            r.get::<_, Option<String>>(4)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (view, cost) = row?;
        if cost.is_none() || money(cost).0.is_zero() {
            out.push(view);
        }
    }
    Ok(out)
}

/// Health stock a worker added without a price (`MissingHealthCostPrompt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MissingCostHealthItemView {
    pub id: String,
    pub item_name: String,
    pub unit: String,
    pub stock_level: String,
    /// VACCINE or MEDICATION.
    pub kind: String,
}

/// `getHealthItemsMissingCost`: live health stock with no unit cost, by name.
pub fn health_items_missing_cost(
    conn: &Connection,
    farm_id: &str,
) -> Result<Vec<MissingCostHealthItemView>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, "itemName", unit, "stockLevel", category FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 0 AND "costPerUnit" IS NULL ORDER BY "itemName", rowid"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, item_name, unit, stock, category) = row?;
        if !is_health_category(category.as_deref()) {
            continue;
        }
        out.push(MissingCostHealthItemView {
            id,
            item_name,
            unit: unit.unwrap_or_default(),
            stock_level: money(stock).to_db_text(),
            kind: if is_vaccine_category(category.as_deref()) {
                "VACCINE"
            } else {
                "MEDICATION"
            }
            .into(),
        });
    }
    Ok(out)
}

/// Priced health stock with no purchase expense yet: what
/// `repairMissingHealthStockExpenses` would backfill.
pub fn health_expense_repair_candidates(conn: &Connection, farm_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, "itemName", "costPerUnit", category FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 0 AND "costPerUnit" IS NOT NULL ORDER BY rowid"#,
    )?;
    let rows: Vec<(String, String, Option<String>, Option<String>)> = stmt
        .query_map([farm_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut out = Vec::new();
    for (id, name, cost, category) in rows {
        if !is_health_category(category.as_deref()) || money(cost).0 <= Decimal::ZERO {
            continue;
        }
        let prefix = format!("{HEALTH_STOCK_COST_PREFIX} {name}");
        let found: i64 = conn.query_row(
            r#"SELECT COUNT(*) FROM expenses
               WHERE "farmId" = ?1 AND is_deleted = 0 AND substr(description, 1, length(?2)) = ?2"#,
            params![farm_id, prefix],
            |r| r.get(0),
        )?;
        if found == 0 {
            out.push(id);
        }
    }
    Ok(out)
}

/// A flock a cost can be split across.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AllocationBatchView {
    pub id: String,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current_count: i64,
    pub house_name: String,
}

/// `getActiveExpenseAllocationBatches`: by name, then newest arrival.
pub fn allocation_batches(conn: &Connection, farm_id: &str) -> Result<Vec<AllocationBatchView>> {
    let mut stmt = conn.prepare(
        r#"SELECT b.id, b."batchName", b.local_batch_id, b."currentCount", h.name
           FROM batches b LEFT JOIN houses h ON h.id = b."houseId"
           WHERE b."farmId" = ?1 AND b.status = 'active' AND b.is_deleted = 0
           ORDER BY b."batchName", b."arrivalDate" DESC, b.rowid"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        let id: String = r.get(0)?;
        let name: String = r.get(1)?;
        let local: Option<i64> = r.get(2)?;
        let house: Option<String> = r.get(4)?;
        Ok(AllocationBatchView {
            name: if name.is_empty() {
                format!(
                    "Batch {}",
                    local.map_or_else(|| id.clone(), |l| l.to_string())
                )
            } else {
                name
            },
            id,
            current_count: r.get(3)?,
            house_name: house
                .filter(|h| !h.is_empty())
                .unwrap_or_else(|| "Unassigned".into()),
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}
