//! The analytics screens: flock performance (`getBatchPerformanceReports`, also
//! behind the comparison page), eggs (`getGlobalEggStats`) and feed
//! (`getGlobalFeedStats`).

use pl_domain::feed::{is_feed_category, is_low_stock, DEFAULT_REORDER_LEVEL};
use pl_domain::livestock::breed_display_name;
use pl_domain::money::Quantity;
use pl_domain::performance::{
    biomass_gain, feed_conversion, mortality_rate, sum, weekly_fcr, weight_span, WeeklyFcrPoint,
};
use rusqlite::Connection;
use serde::Serialize;

use crate::batch_finance::{initial_costs, num, rows, FarmMoney};
use crate::Result;

/// One flock's performance. The money is 0 for those who may not see finance.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct BatchReportView {
    pub id: String,
    pub name: String,
    pub status: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub house_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub initial_count: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current_count: i64,
    pub total_feed: f64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_eggs: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_dead: i64,
    pub fcr: f64,
    pub mortality_rate: f64,
    pub initial_investment: f64,
    pub direct_expenses: f64,
    pub allocated_expenses: f64,
    pub consumption_share: f64,
    pub general_share: f64,
    pub total_expenses: f64,
    pub total_revenue: f64,
    pub net_profitability: f64,
    pub fcr_trend: Vec<WeeklyFcrPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct BatchReportsView {
    pub batches: Vec<BatchReportView>,
    /// The first active flock, else the first.
    pub selected_batch_id: Option<String>,
    pub can_view_finance: bool,
}

/// `batchName`, else "Batch 3" from the web's running number, else the id.
pub(crate) fn flock_name(name: String, local: Option<i64>, id: &str) -> String {
    if !name.is_empty() {
        return name;
    }
    match local.filter(|n| *n != 0) {
        Some(n) => format!("Batch {n}"),
        None => format!("Batch {id}"),
    }
}

/// `(timestamp, amount)` rows of one flock, oldest first.
pub(crate) fn dated(conn: &Connection, sql: &str, batch_id: &str) -> Result<Vec<(String, f64)>> {
    rows(conn, sql, [batch_id], |r| Ok((r.get(0)?, num(r, 1)?)))
}

pub(crate) const FEEDINGS: &str = "SELECT log_date, amount_consumed FROM daily_feeding_logs
     WHERE batch_id = ?1 AND is_deleted = 0 ORDER BY log_date, rowid";
pub(crate) const EGGS: &str = r#"SELECT "logDate", CAST("eggsCollected" AS TEXT) FROM egg_production
     WHERE "batchId" = ?1 AND is_deleted = 0 ORDER BY "logDate", rowid"#;
pub(crate) const WEIGHTS: &str = r#"SELECT "logDate", "averageWeight" FROM weight_records
     WHERE "batchId" = ?1 ORDER BY "logDate", rowid"#;

pub(crate) fn total(list: &[(String, f64)]) -> f64 {
    sum(list.iter().map(|x| x.1))
}

pub fn batch_reports(
    conn: &Connection,
    farm_id: &str,
    now: &str,
    view_finance: bool,
) -> Result<BatchReportsView> {
    struct Flock {
        id: String,
        name: String,
        status: String,
        kind: String,
        house: Option<String>,
        initial: i64,
        current: i64,
        arrival: String,
        dead: i64,
    }
    let flocks = rows(
        conn,
        r#"SELECT b.id, b."batchName", b.local_batch_id, b.status, b.type, h.name, b."initialCount",
                  b."currentCount", b."arrivalDate",
                  (SELECT COALESCE(SUM(m.count), 0) FROM mortality m
                   WHERE m."batchId" = b.id AND m.type = 'DEAD' AND m.is_deleted = 0)
           FROM batches b LEFT JOIN houses h ON h.id = b."houseId"
           WHERE b."farmId" = ?1 AND b.is_deleted = 0
           ORDER BY b.status, b."batchName", b.rowid"#,
        [farm_id],
        |r| {
            let id: String = r.get(0)?;
            Ok(Flock {
                name: flock_name(r.get(1)?, r.get(2)?, &id),
                id,
                status: r.get(3)?,
                kind: r.get(4)?,
                house: r.get(5)?,
                initial: r.get(6)?,
                current: r.get(7)?,
                arrival: r.get(8)?,
                dead: r.get(9)?,
            })
        },
    )?;
    let farm = if view_finance {
        Some(FarmMoney::load(conn, farm_id, now)?)
    } else {
        None
    };
    let batches = flocks
        .into_iter()
        .map(|f| {
            let feedings = dated(conn, FEEDINGS, &f.id)?;
            let eggs = dated(conn, EGGS, &f.id)?;
            let weights = dated(conn, WEIGHTS, &f.id)?;
            let (first, latest) = weight_span(&weights);
            let gain = biomass_gain(first, latest, f.current);
            let (total_feed, total_eggs) = (total(&feedings), total(&eggs));
            let money = match &farm {
                Some(farm) => {
                    let initial = initial_costs(conn, &f.id)?;
                    Some(farm.flock(conn, farm_id, &f.id, &f.arrival, &initial)?)
                }
                None => None,
            };
            let m = |pick: fn(&pl_domain::batch_finance::BatchFinance) -> f64| {
                money.as_ref().map_or(0.0, pick)
            };
            Ok(BatchReportView {
                fcr: feed_conversion(&f.kind, total_feed, total_eggs, gain),
                mortality_rate: mortality_rate(f.dead, f.initial),
                fcr_trend: weekly_fcr(&f.kind, &feedings, &eggs, &weights, f.current),
                id: f.id,
                name: f.name,
                status: f.status,
                kind: f.kind,
                house_name: f
                    .house
                    .filter(|h| !h.is_empty())
                    .unwrap_or_else(|| "Unassigned".into()),
                initial_count: f.initial,
                current_count: f.current,
                total_feed,
                total_eggs: total_eggs as i64,
                total_dead: f.dead,
                initial_investment: m(|x| x.initial_investment),
                direct_expenses: m(|x| x.direct_expense_total),
                allocated_expenses: m(|x| x.allocated_expense_total),
                consumption_share: m(|x| x.consumption_allocated_total),
                general_share: m(|x| x.general_allocated_total),
                total_expenses: m(|x| x.total_expenses),
                total_revenue: m(|x| x.total_revenue),
                net_profitability: m(|x| x.net_profit),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(BatchReportsView {
        selected_batch_id: batches
            .iter()
            .find(|b| b.status == "active")
            .or(batches.first())
            .map(|b| b.id.clone()),
        batches,
        can_view_finance: view_finance,
    })
}

// ---------------------------------------------------------------- eggs

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EggYieldView {
    pub id: String,
    pub log_date: String,
    pub breed_label: String,
    pub batch_name: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub cracked: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub quantity: i64,
}

/// The egg analytics page. The web reads fields its rows do not have, so it
/// always shows 0; here the collected and unusable eggs are counted, without
/// deleted collections (see PROGRESS.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EggStatsView {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_eggs: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub collections: i64,
    /// The 15 latest.
    pub recent: Vec<EggYieldView>,
}

pub fn egg_stats(conn: &Connection, farm_id: &str) -> Result<EggStatsView> {
    let (total_eggs, collections) = conn.query_row(
        r#"SELECT COALESCE(SUM("eggsCollected"), 0), count(*) FROM egg_production
           WHERE "farmId" = ?1 AND is_deleted = 0"#,
        [farm_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let recent = rows(
        conn,
        r#"SELECT e.id, e."logDate", b."breedType", b."batchName", e."unusableCount", e."eggsCollected"
           FROM egg_production e LEFT JOIN batches b ON b.id = e."batchId"
           WHERE e."farmId" = ?1 AND e.is_deleted = 0
           ORDER BY e."logDate" DESC, e.rowid DESC LIMIT 15"#,
        [farm_id],
        |r| {
            let breed: Option<String> = r.get(2)?;
            Ok(EggYieldView {
                id: r.get(0)?,
                log_date: r.get(1)?,
                breed_label: breed_display_name(&breed.unwrap_or_default()),
                batch_name: r.get(3)?,
                cracked: r.get(4)?,
                quantity: r.get(5)?,
            })
        },
    )?;
    Ok(EggStatsView {
        total_eggs,
        collections,
        recent,
    })
}

// ---------------------------------------------------------------- feed

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FeedLevelView {
    pub id: String,
    pub item_name: String,
    pub stock_level: String,
    pub unit: String,
    pub is_low: bool,
    /// Stock against the reorder level, 0 to 100.
    pub percent: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FeedUseView {
    pub id: String,
    pub breed_label: String,
    pub item_name: String,
    pub amount_consumed: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FeedStatsView {
    /// Every feed item, used-up ones included.
    pub items: Vec<FeedLevelView>,
    /// The 10 latest feedings from stock (feed mixes are not stock items).
    pub recent: Vec<FeedUseView>,
}

pub fn feed_stats(conn: &Connection, farm_id: &str) -> Result<FeedStatsView> {
    let quantity = |t: Option<String>| t.and_then(|t| Quantity::from_db_text(&t).ok());
    let items = rows(
        conn,
        r#"SELECT id, "itemName", "stockLevel", unit, category, "reorderLevel" FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 0 ORDER BY rowid"#,
        [farm_id],
        |r| {
            let category: Option<String> = r.get(4)?;
            if !is_feed_category(category.as_deref()) {
                return Ok(None);
            }
            let stock = quantity(r.get(2)?).unwrap_or(Quantity::ZERO);
            let reorder = quantity(r.get(5)?);
            let threshold = reorder.map_or(DEFAULT_REORDER_LEVEL as f64, |_| {
                num(r, 5).unwrap_or(0.0).max(0.0)
            });
            let level = num(r, 2)?;
            Ok(Some(FeedLevelView {
                id: r.get(0)?,
                item_name: r.get(1)?,
                stock_level: stock.to_db_text(),
                unit: r.get(3)?,
                is_low: is_low_stock(stock, reorder),
                percent: if threshold > 0.0 {
                    (level / threshold * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                },
            }))
        },
    )?;
    let recent = rows(
        conn,
        r#"SELECT l.id, b."breedType", i."itemName", l.amount_consumed
           FROM daily_feeding_logs l
           JOIN inventory i ON i.id = l.feed_type_id
           LEFT JOIN batches b ON b.id = l.batch_id
           WHERE l."farmId" = ?1 AND l.is_deleted = 0 AND i.is_deleted = 0
           ORDER BY l.log_date DESC, l.id DESC LIMIT 10"#,
        [farm_id],
        |r| {
            let breed: Option<String> = r.get(1)?;
            Ok(FeedUseView {
                id: r.get(0)?,
                breed_label: breed_display_name(&breed.unwrap_or_default()),
                item_name: r.get(2)?,
                amount_consumed: quantity(r.get(3)?).unwrap_or(Quantity::ZERO).to_db_text(),
            })
        },
    )?;
    Ok(FeedStatsView {
        items: items.into_iter().flatten().collect(),
        recent,
    })
}
