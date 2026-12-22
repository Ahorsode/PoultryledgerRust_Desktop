//! The stock screen's reads: `getInventoryPageData` and
//! `getInventoryItemWithUsage` from the web.

use crate::views::PersonView;
use crate::Result;
use pl_domain::Money;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

/// One stock item, as `mapInventoryRow` gives it to the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct InventoryItemView {
    pub id: String,
    pub item_name: String,
    pub stock_level: String,
    pub unit: String,
    pub category: Option<String>,
    pub cost_per_unit: Option<String>,
    pub usage_type: Option<String>,
    pub supplier_id: Option<String>,
    pub user: Option<PersonView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EggStockBatchView {
    pub batch_id: String,
    pub batch_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub eggs_remaining: i64,
}

/// Eggs left from active layer flocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EggStockView {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_eggs: i64,
    pub batches: Vec<EggStockBatchView>,
}

/// A supplier in the stock form's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SupplierOptionView {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct InventoryPageView {
    pub items: Vec<InventoryItemView>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub used_up_count: i64,
    pub egg_stock: EggStockView,
    /// Every supplier, by name; unlike the Suppliers page this needs no customer access.
    pub suppliers: Vec<SupplierOptionView>,
}

/// One use of a stock item: a feeding, or a vaccine or medicine on the schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UsageEventView {
    pub id: String,
    pub date: String,
    pub quantity: String,
    pub unit: String,
    pub batch_id: Option<String>,
    pub batch_name: Option<String>,
    /// FEED, VACCINATION or MEDICATION.
    pub kind: String,
    pub status: Option<String>,
    pub recorded_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct InventoryUsageView {
    pub item: InventoryItemView,
    pub usage_history: Vec<UsageEventView>,
    pub is_used_up: bool,
}

const ITEM_SELECT: &str = r#"
    SELECT i.id, i."itemName", i."stockLevel", i.unit, i.category, i."costPerUnit", i."usageType",
           i."supplierId", u.firstname, u.surname, u.role
    FROM inventory i
    LEFT JOIN users u ON u.id = i."userId"
"#;

fn stock(text: &str) -> Money {
    Money::from_db_text(text).unwrap_or(Money::ZERO)
}

fn item_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<InventoryItemView> {
    let level: String = r.get(2)?;
    let cost: Option<String> = r.get(5)?;
    let role: Option<String> = r.get(10)?;
    Ok(InventoryItemView {
        id: r.get(0)?,
        item_name: r.get(1)?,
        stock_level: stock(&level).to_db_text(),
        unit: r.get(3)?,
        category: r.get(4)?,
        cost_per_unit: cost.map(|c| stock(&c).to_db_text()),
        usage_type: r.get(6)?,
        supplier_id: r.get(7)?,
        user: role
            .map(|role| PersonView::new(r.get(8).ok().flatten(), r.get(9).ok().flatten(), role)),
    })
}

/// `getInventoryPageData`: items in stock (or used up), by name; the
/// used-up count; and, for the in-stock view, the eggs left in active layer flocks.
pub fn inventory_page(
    conn: &Connection,
    farm_id: &str,
    used_up: bool,
) -> Result<InventoryPageView> {
    let mut stmt = conn.prepare(&format!(
        r#"{ITEM_SELECT} WHERE i."farmId" = ?1 AND i.is_deleted = 0 ORDER BY i."itemName", i.rowid"#
    ))?;
    let all = stmt
        .query_map([farm_id], item_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let is_used_up = |i: &InventoryItemView| stock(&i.stock_level).0 <= Money::ZERO.0;
    let used_up_count = all.iter().filter(|i| is_used_up(i)).count() as i64;
    let items = all
        .into_iter()
        .filter(|i| is_used_up(i) == used_up)
        .collect();
    let egg_stock = if used_up {
        EggStockView::default()
    } else {
        active_egg_stock(conn, farm_id)?
    };
    let mut stmt =
        conn.prepare(r#"SELECT id, name FROM suppliers WHERE "farmId" = ?1 ORDER BY name, rowid"#)?;
    let suppliers = stmt
        .query_map([farm_id], |r| {
            Ok(SupplierOptionView {
                id: r.get(0)?,
                name: r.get(1)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(InventoryPageView {
        items,
        used_up_count,
        egg_stock,
        suppliers,
    })
}

/// `getActiveBatchEggStock`: eggs remaining from active, live layer flocks.
pub fn active_egg_stock(conn: &Connection, farm_id: &str) -> Result<EggStockView> {
    let mut stmt = conn.prepare(
        r#"SELECT b.id, b."batchName", SUM(e."eggsRemaining")
           FROM egg_production e
           JOIN batches b ON b.id = e."batchId"
           WHERE e."farmId" = ?1 AND e.is_deleted = 0 AND e."eggsRemaining" > 0
             AND lower(b.status) = 'active' AND b.type = 'POULTRY_LAYER' AND b.is_deleted = 0
           GROUP BY b.id"#,
    )?;
    let mut batches = stmt
        .query_map([farm_id], |r| {
            Ok(EggStockBatchView {
                batch_id: r.get(0)?,
                batch_name: r
                    .get::<_, Option<String>>(1)?
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| "Batch".into()),
                eggs_remaining: r.get(2)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    batches.sort_by_key(|b| b.batch_name.to_lowercase());
    let total_eggs = batches.iter().map(|b| b.eggs_remaining).sum();
    Ok(EggStockView {
        total_eggs,
        batches,
    })
}

fn batch_label(name: Option<String>, local: Option<i64>) -> Option<String> {
    name.filter(|n| !n.is_empty())
        .or_else(|| local.map(|n| format!("Batch {n}")))
}

/// `getInventoryItemWithUsage`: a live item and every use of it, newest first.
pub fn inventory_usage(
    conn: &Connection,
    farm_id: &str,
    id: &str,
) -> Result<Option<InventoryUsageView>> {
    let item = conn
        .query_row(
            &format!(r#"{ITEM_SELECT} WHERE i.id = ?1 AND i."farmId" = ?2 AND i.is_deleted = 0"#),
            params![id, farm_id],
            item_row,
        )
        .optional()?;
    let Some(item) = item else { return Ok(None) };
    let category = item.category.clone().unwrap_or_default().to_uppercase();
    let mut history = Vec::new();

    if category == "FEED" {
        let mut stmt = conn.prepare(
            r#"SELECT l.id, l.log_date, l.amount_consumed, l.batch_id, b."batchName", b.local_batch_id,
                      u.firstname, u.surname
               FROM daily_feeding_logs l
               LEFT JOIN batches b ON b.id = l.batch_id
               LEFT JOIN users u ON u.id = l.user_id
               WHERE l.feed_type_id = ?1 AND l."farmId" = ?2 AND l.is_deleted = 0
               ORDER BY l.log_date DESC, l.rowid"#,
        )?;
        let rows = stmt.query_map(params![id, farm_id], |r| {
            let first: Option<String> = r.get(6)?;
            let last: Option<String> = r.get(7)?;
            let who = [first, last]
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            Ok(UsageEventView {
                id: r.get(0)?,
                date: r.get(1)?,
                quantity: stock(&r.get::<_, String>(2)?).to_db_text(),
                unit: item.unit.clone(),
                batch_id: r.get(3)?,
                batch_name: batch_label(r.get(4)?, r.get(5)?),
                kind: "FEED".into(),
                status: None,
                recorded_by: (!who.is_empty()).then_some(who),
            })
        })?;
        for row in rows {
            history.push(row?);
        }
    }

    if pl_domain::inventory::is_health_category(Some(&category)) {
        for (table, name_col, kind) in [
            ("vaccination_schedules", "vaccineName", "VACCINATION"),
            ("medication_schedules", "medicationName", "MEDICATION"),
        ] {
            let mut stmt = conn.prepare(&format!(
                r#"SELECT s.id, s."scheduledDate", s.quantity, s.unit, s."batchId", b."batchName",
                          b.local_batch_id, s.status
                   FROM {table} s
                   LEFT JOIN batches b ON b.id = s."batchId"
                   WHERE s."farmId" = ?1 AND lower(s."{name_col}") = lower(?2) AND s.status <> 'CANCELLED'
                   ORDER BY s."scheduledDate" DESC, s.rowid"#
            ))?;
            let rows = stmt.query_map(params![farm_id, item.item_name], |r| {
                let qty = r
                    .get::<_, Option<String>>(2)?
                    .map(|q| stock(&q))
                    .filter(|q| q.0 != Money::ZERO.0)
                    .unwrap_or(Money(1.into()));
                Ok(UsageEventView {
                    id: r.get(0)?,
                    date: r.get(1)?,
                    quantity: qty.to_db_text(),
                    unit: r
                        .get::<_, Option<String>>(3)?
                        .filter(|u| !u.is_empty())
                        .unwrap_or_else(|| item.unit.clone()),
                    batch_id: r.get(4)?,
                    batch_name: batch_label(r.get(5)?, r.get(6)?),
                    kind: kind.into(),
                    status: r.get(7)?,
                    recorded_by: None,
                })
            })?;
            for row in rows {
                history.push(row?);
            }
        }
    }

    // A stable sort, newest first, as the web's Array.sort.
    history.sort_by(|a, b| b.date.cmp(&a.date));
    let is_used_up = stock(&item.stock_level).0 <= Money::ZERO.0;
    Ok(Some(InventoryUsageView {
        item,
        usage_history: history,
        is_used_up,
    }))
}
