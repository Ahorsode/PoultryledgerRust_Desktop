//! Loads what `getFlockDeepDive` and `getBatchPerformanceReports` read to work
//! out a flock's money, and runs the web's rules over it
//! ([`pl_domain::batch_finance`]).

use std::collections::HashMap;

use pl_domain::batch_consumption::{
    ConsumptionContext, FeedingRow, FormulationRow, HealthUseRow, IngredientRow, StockRow,
};
use pl_domain::batch_finance::{
    compute_batch_finance, farm_revenue_by_batch, AllocatedExpenseRow, BatchFinance,
    BatchFinanceInput, ExpenseRow, HeadcountBatch, InitialCosts, LedgerRevenueRow, OrderItemRow,
    OtherCost, RevenueItem, SaleAllocationRow,
};
use rusqlite::{params, Connection, Params, Row};
use serde::Serialize;

use crate::Result;

/// An active flock a shared expense can be split across.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AllocationFlockView {
    pub id: String,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current_count: i64,
}

/// A decimal column as a number; empty or unreadable is 0, as `Number(x || 0)`.
pub(crate) fn num(r: &Row<'_>, i: usize) -> rusqlite::Result<f64> {
    let text: Option<String> = r.get(i)?;
    Ok(text.and_then(|t| t.trim().parse().ok()).unwrap_or(0.0))
}

pub(crate) fn rows<T>(
    conn: &Connection,
    sql: &str,
    params: impl Params,
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut stmt = conn.prepare(sql)?;
    let out = stmt
        .query_map(params, map)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(out)
}

/// The flock's buying costs. The web sends these whether or not the viewer may
/// see finance.
pub(crate) fn initial_costs(conn: &Connection, batch_id: &str) -> Result<InitialCosts> {
    Ok(conn.query_row(
        r#"SELECT "initialCostActual", "initialCostCarriage", "initialCostOther"
           FROM batches WHERE id = ?1"#,
        [batch_id],
        |r| {
            let other: Option<String> = r.get(2)?;
            let parsed: serde_json::Value = other
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
            let other = parsed.as_array().map(Vec::as_slice).unwrap_or_default();
            Ok(InitialCosts {
                actual: num(r, 0)?,
                carriage: num(r, 1)?,
                other: other
                    .iter()
                    .map(|o| OtherCost {
                        label: o["label"].as_str().unwrap_or_default().into(),
                        amount: o["amount"]
                            .as_f64()
                            .or_else(|| o["amount"].as_str()?.trim().parse().ok())
                            .unwrap_or(0.0),
                    })
                    .collect(),
            })
        },
    )?)
}

fn expense(r: &Row<'_>) -> rusqlite::Result<ExpenseRow> {
    Ok(ExpenseRow {
        id: r.get(0)?,
        amount: num(r, 1)?,
        category: r.get(2)?,
        description: r.get(3)?,
        expense_date: r.get(4)?,
    })
}

fn consumption(conn: &Connection, farm_id: &str) -> Result<ConsumptionContext> {
    let feedings = rows(
        conn,
        r#"SELECT batch_id, feed_type_id, formulation_id, amount_consumed, log_date
           FROM daily_feeding_logs WHERE "farmId" = ?1 AND is_deleted = 0 ORDER BY rowid"#,
        [farm_id],
        |r| {
            Ok(FeedingRow {
                batch_id: r.get(0)?,
                feed_type_id: r.get(1)?,
                formulation_id: r.get(2)?,
                amount_consumed: num(r, 3)?,
                log_date: r.get(4)?,
            })
        },
    )?;
    let health = rows(
        conn,
        r#"SELECT "batchId", "vaccineName", quantity, status FROM vaccination_schedules WHERE "farmId" = ?1
           UNION ALL
           SELECT "batchId", "medicationName", quantity, status FROM medication_schedules WHERE "farmId" = ?1"#,
        [farm_id],
        |r| {
            Ok(HealthUseRow {
                batch_id: r.get(0)?,
                name: r.get(1)?,
                quantity: num(r, 2)?,
                status: r.get(3)?,
            })
        },
    )?;
    let stock = rows(
        conn,
        r#"SELECT id, "itemName", "costPerUnit" FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 0 ORDER BY rowid"#,
        [farm_id],
        |r| {
            Ok(StockRow {
                id: r.get(0)?,
                item_name: r.get(1)?,
                cost_per_unit: num(r, 2)?,
            })
        },
    )?;
    let mut formulations = rows(
        conn,
        r#"SELECT id, "createdAt" FROM feed_formulations WHERE "farmId" = ?1"#,
        [farm_id],
        |r| {
            Ok(FormulationRow {
                id: r.get(0)?,
                created_at: r.get(1)?,
                ingredients: Vec::new(),
            })
        },
    )?;
    for f in &mut formulations {
        f.ingredients = rows(
            conn,
            r#"SELECT "inventoryId", quantity FROM feed_formulation_ingredients
               WHERE "formulationId" = ?1 ORDER BY rowid"#,
            [&f.id],
            |r| {
                Ok(IngredientRow {
                    inventory_id: r.get(0)?,
                    quantity: num(r, 1)?,
                })
            },
        )?;
    }
    Ok(ConsumptionContext::new(
        &feedings,
        &health,
        &stock,
        formulations,
    ))
}

fn active_flocks(conn: &Connection, farm_id: &str) -> Result<Vec<AllocationFlockView>> {
    rows(
        conn,
        r#"SELECT id, "batchName", "currentCount", local_batch_id FROM batches
           WHERE "farmId" = ?1 AND status = 'active' AND is_deleted = 0
           ORDER BY "batchName" ASC, rowid ASC"#,
        [farm_id],
        |r| {
            let id: String = r.get(0)?;
            let name: String = r.get(1)?;
            let local: Option<i64> = r.get(3)?;
            Ok(AllocationFlockView {
                name: match (name.is_empty(), local.filter(|n| *n != 0)) {
                    (false, _) => name,
                    (true, Some(n)) => format!("Batch {n}"),
                    (true, None) => format!("Batch {id}"),
                },
                id,
                current_count: r.get(2)?,
            })
        },
    )
}

fn revenue(
    conn: &Connection,
    farm_id: &str,
    batches: &[HeadcountBatch],
    now: &str,
) -> Result<HashMap<String, Vec<RevenueItem>>> {
    let items = rows(
        conn,
        r#"SELECT i.id, i.description, i.quantity, i."unitPrice", i."totalPrice", i."livestockId",
                  i.egg_allocation_mode, i.egg_batch_id, o.order_date, o.status
           FROM order_items i JOIN orders o ON o.id = i."orderId"
           WHERE o."farmId" = ?1 AND o.is_deleted = 0 ORDER BY i.rowid"#,
        [farm_id],
        |r| {
            Ok(OrderItemRow {
                id: r.get(0)?,
                description: r.get(1)?,
                quantity: r.get::<_, i64>(2)? as f64,
                unit_price: num(r, 3)?,
                total_price: num(r, 4)?,
                livestock_id: r.get(5)?,
                egg_allocation_mode: r.get(6)?,
                egg_batch_id: r.get(7)?,
                order_date: r.get(8)?,
                order_status: r.get(9)?,
            })
        },
    )?;
    // Like the web, this does not leave out deleted orders.
    let shares = rows(
        conn,
        r#"SELECT a.id, a.order_item_id, a.batch_id, a.revenue_amount, a.eggs_used,
                  i.description, o.order_date, o.status
           FROM order_item_batch_allocations a
           JOIN order_items i ON i.id = a.order_item_id
           JOIN orders o ON o.id = i."orderId"
           WHERE a.farm_id = ?1 ORDER BY a.rowid"#,
        [farm_id],
        |r| {
            Ok(SaleAllocationRow {
                id: r.get(0)?,
                order_item_id: r.get(1)?,
                batch_id: r.get(2)?,
                revenue_amount: num(r, 3)?,
                eggs_used: r.get::<_, i64>(4)? as f64,
                description: r.get(5)?,
                order_date: r.get(6)?,
                order_status: r.get(7)?,
            })
        },
    )?;
    let ledger = rows(
        conn,
        "SELECT id, transaction_date, description FROM financial_transactions
         WHERE farm_id = ?1 AND type = 'REVENUE' AND is_deleted = 0 AND order_id IS NULL
           AND instr(description, '[LEDGER_ALLOC:') > 0
         ORDER BY rowid",
        [farm_id],
        |r| {
            Ok(LedgerRevenueRow {
                id: r.get(0)?,
                transaction_date: r.get(1)?,
                description: r.get(2)?,
            })
        },
    )?;
    Ok(farm_revenue_by_batch(
        &items, &shares, &ledger, batches, now,
    ))
}

/// What every flock's figures need, read once for the whole farm.
pub(crate) struct FarmMoney {
    general: Vec<ExpenseRow>,
    pub active: Vec<AllocationFlockView>,
    batches: Vec<HeadcountBatch>,
    revenue: HashMap<String, Vec<RevenueItem>>,
    consumption: ConsumptionContext,
}

impl FarmMoney {
    pub fn load(conn: &Connection, farm_id: &str, now: &str) -> Result<Self> {
        let general = rows(
            conn,
            r#"SELECT id, amount, category, description, expense_date FROM expenses e
               WHERE "farmId" = ?1 AND is_deleted = 0 AND batch_id IS NULL
                 AND NOT EXISTS (SELECT 1 FROM expense_allocations a WHERE a.expense_id = e.id)"#,
            [farm_id],
            expense,
        )?;
        let active = active_flocks(conn, farm_id)?;
        let batches: Vec<HeadcountBatch> = active
            .iter()
            .map(|b| HeadcountBatch {
                id: b.id.clone(),
                current_count: b.current_count,
            })
            .collect();
        Ok(Self {
            general,
            active,
            revenue: revenue(conn, farm_id, &batches, now)?,
            batches,
            consumption: consumption(conn, farm_id)?,
        })
    }

    /// The flock's sales, newest first.
    pub fn sales(&self, batch_id: &str) -> &[RevenueItem] {
        self.revenue.get(batch_id).map_or(&[], Vec::as_slice)
    }

    pub fn flock(
        &self,
        conn: &Connection,
        farm_id: &str,
        batch_id: &str,
        arrival_date: &str,
        initial: &InitialCosts,
    ) -> Result<BatchFinance> {
        let direct = rows(
            conn,
            r#"SELECT id, amount, category, description, expense_date FROM expenses
               WHERE batch_id = ?1 AND "farmId" = ?2 AND is_deleted = 0"#,
            params![batch_id, farm_id],
            expense,
        )?;
        let allocated = rows(
            conn,
            "SELECT a.id, a.allocated_amount, e.category, e.description, e.expense_date, a.allocation_percentage
             FROM expense_allocations a JOIN expenses e ON e.id = a.expense_id
             WHERE a.batch_id = ?1 AND a.farm_id = ?2 AND e.is_deleted = 0",
            params![batch_id, farm_id],
            |r| {
                Ok(AllocatedExpenseRow {
                    expense: expense(r)?,
                    percentage: r
                        .get::<_, Option<String>>(5)?
                        .and_then(|p| p.trim().parse().ok()),
                })
            },
        )?;
        Ok(compute_batch_finance(&BatchFinanceInput {
            batch_id,
            arrival_date,
            initial,
            direct: &direct,
            allocated: &allocated,
            general: &self.general,
            revenue: self.sales(batch_id),
            batches: &self.batches,
            consumption: &self.consumption,
        }))
    }
}
