//! The flock page (`getFlockDeepDive` in `flock-detail-actions.ts`): the unit,
//! everything logged against it, the headline numbers and the daily series
//! behind its charts, and its money for those who may see it.
//!
//! Like the web, the logs are read without filtering deleted rows.

use pl_domain::batch_finance::{round_money, BatchFinance, InitialCosts, RevenueItem};
use pl_domain::money::Quantity;
use pl_domain::time;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::batch_finance::{flock_money, initial_costs, AllocationFlockView};
use crate::views::{
    self, flock_row, FlockView, HealthItemView, PersonView, ScheduleView, FLOCK_SELECT,
};
use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FeedLogEntry {
    pub id: String,
    pub amount_consumed: String,
    pub log_date: String,
    /// The stock item fed; none for a feed mix.
    pub item_name: Option<String>,
    pub unit: Option<String>,
    pub user: Option<PersonView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MortalityEntry {
    pub id: String,
    /// "DEAD" or "SICK".
    #[serde(rename = "type")]
    pub kind: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: i64,
    pub log_date: String,
    pub user: Option<PersonView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EggEntry {
    pub id: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub eggs_collected: i64,
    pub log_date: String,
    pub user: Option<PersonView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct WeightEntry {
    pub id: String,
    pub average_weight: String,
    pub log_date: String,
    pub user: Option<PersonView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FlockLogs {
    pub feeding_logs: Vec<FeedLogEntry>,
    pub mortality_records: Vec<MortalityEntry>,
    pub egg_production: Vec<EggEntry>,
    pub weight_records: Vec<WeightEntry>,
    pub vaccinations: Vec<ScheduleView>,
    pub medications: Vec<ScheduleView>,
    /// Empty for those who may not see finance.
    pub sales_records: Vec<SaleEntry>,
}

/// Money the flock earned.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SaleEntry {
    pub id: String,
    pub description: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub total_price: f64,
    pub log_date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SalesPoint {
    pub label: String,
    pub revenue: f64,
    pub units: f64,
}

/// What the viewer may do, which decides what is loaded.
#[derive(Debug, Clone, Copy, Default)]
pub struct DetailAccess {
    pub edit_health: bool,
    pub view_finance: bool,
    pub edit_finance: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FlockMetrics {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub age_in_days: i64,
    pub total_feed: f64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_eggs: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_mortality: i64,
    /// Percent of the starting count, two decimals.
    pub mortality_rate: f64,
    pub latest_weight: f64,
    /// Two decimals; 0 when there is no weighing.
    pub fcr: f64,
    pub is_layer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct EggPoint {
    pub label: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub eggs: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct MortalityPoint {
    pub label: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub deaths: i64,
    /// Cumulative deaths as a percent of the starting count.
    pub rate: f64,
}

/// A feed item for the quick log's feeding form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FeedOption {
    pub id: String,
    pub item_name: String,
    pub stock_level: String,
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FlockDetailView {
    pub batch: FlockView,
    pub logs: FlockLogs,
    pub metrics: FlockMetrics,
    pub egg_daily: Vec<EggPoint>,
    pub mortality_daily: Vec<MortalityPoint>,
    pub feed_inventory: Vec<FeedOption>,
    /// Only for those who may edit health, as on the web.
    pub vaccine_inventory: Vec<HealthItemView>,
    pub medicine_inventory: Vec<HealthItemView>,
    /// None for those who may not see finance.
    pub finance: Option<BatchFinance>,
    pub can_edit_finance: bool,
    pub sales_daily: Vec<SalesPoint>,
    /// Shown to everyone who can open the page, as on the web.
    pub initial_costs: InitialCosts,
    /// Active flocks a shared expense is split across; only for finance editors.
    pub allocation_batches: Vec<AllocationFlockView>,
}

const FEED_CATEGORIES: &str = "'FEED', 'FEEDS', 'FEED_RAW', 'FEED_FINISHED'";
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `dayLabel`: "Dec 21" for the UTC day `2026-12-21`.
pub fn day_label(key: &str) -> String {
    let month: usize = key.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    let day: u32 = key.get(8..10).and_then(|d| d.parse().ok()).unwrap_or(1);
    format!("{} {day}", MONTHS[month.clamp(1, 12) - 1])
}

/// `Math.round(x * 100) / 100`.
fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn qty(text: &str) -> Quantity {
    Quantity::from_db_text(text).unwrap_or(Quantity::ZERO)
}

fn to_f64(q: Quantity) -> f64 {
    q.to_db_text().parse().unwrap_or(0.0)
}

fn person(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Option<PersonView>> {
    let role: Option<String> = r.get(first + 2)?;
    Ok(role.map(|role| {
        PersonView::new(
            r.get(first).ok().flatten(),
            r.get(first + 1).ok().flatten(),
            role,
        )
    }))
}

/// Groups `(UTC day, amount)` pairs by day, oldest first, last 30 days that have entries.
fn by_day(rows: impl Iterator<Item = (String, i64)>) -> Vec<(String, i64)> {
    let mut map = std::collections::BTreeMap::<String, i64>::new();
    for (date, n) in rows {
        *map.entry(date.chars().take(10).collect()).or_default() += n;
    }
    let all: Vec<_> = map.into_iter().collect();
    let skip = all.len().saturating_sub(30);
    all.into_iter().skip(skip).collect()
}

/// Money and units sold per UTC day, the last 30 days that have sales.
fn sales_by_day(items: &[RevenueItem]) -> Vec<SalesPoint> {
    let mut map = std::collections::BTreeMap::<String, (f64, f64)>::new();
    for item in items {
        let day = map.entry(item.date.chars().take(10).collect()).or_default();
        day.0 += item.total_price;
        day.1 += item.quantity.unwrap_or(0.0);
    }
    let skip = map.len().saturating_sub(30);
    map.iter()
        .skip(skip)
        .map(|(key, (revenue, units))| SalesPoint {
            label: day_label(key),
            revenue: round_money(*revenue),
            units: *units,
        })
        .collect()
}

pub fn flock_detail(
    conn: &Connection,
    farm_id: &str,
    id: &str,
    now: &str,
    access: DetailAccess,
) -> Result<Option<FlockDetailView>> {
    // `findUnique({ id, farmId })`: deleted units open too.
    let sql = format!(r#"{FLOCK_SELECT} WHERE b.id = ?1 AND b."farmId" = ?2"#);
    let Some(batch) = conn
        .query_row(&sql, params![id, farm_id], flock_row)
        .optional()?
    else {
        return Ok(None);
    };

    let mut stmt = conn.prepare(
        r#"SELECT l.id, l.amount_consumed, l.log_date, i."itemName", i.unit, u.firstname, u.surname, u.role
           FROM daily_feeding_logs l
           LEFT JOIN inventory i ON i.id = l.feed_type_id
           LEFT JOIN users u ON u.id = l.user_id
           WHERE l.batch_id = ?1 ORDER BY l.log_date DESC, l.rowid DESC"#,
    )?;
    let feeding_logs: Vec<FeedLogEntry> = stmt
        .query_map([id], |r| {
            let amount: String = r.get(1)?;
            Ok(FeedLogEntry {
                id: r.get(0)?,
                amount_consumed: qty(&amount).to_db_text(),
                log_date: r.get(2)?,
                item_name: r.get(3)?,
                unit: r.get(4)?,
                user: person(r, 5)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;

    let mut stmt = conn.prepare(
        r#"SELECT m.id, m.type, m.count, m."logDate", u.firstname, u.surname, u.role
           FROM mortality m LEFT JOIN users u ON u.id = m."userId"
           WHERE m."batchId" = ?1 ORDER BY m."logDate" DESC, m.rowid DESC"#,
    )?;
    let mortality_records: Vec<MortalityEntry> = stmt
        .query_map([id], |r| {
            Ok(MortalityEntry {
                id: r.get(0)?,
                kind: r.get(1)?,
                count: r.get(2)?,
                log_date: r.get(3)?,
                user: person(r, 4)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;

    let mut stmt = conn.prepare(
        r#"SELECT e.id, e."eggsCollected", e."logDate", u.firstname, u.surname, u.role
           FROM egg_production e LEFT JOIN users u ON u.id = e."userId"
           WHERE e."batchId" = ?1 ORDER BY e."logDate" DESC, e.rowid DESC"#,
    )?;
    let egg_production: Vec<EggEntry> = stmt
        .query_map([id], |r| {
            Ok(EggEntry {
                id: r.get(0)?,
                eggs_collected: r.get(1)?,
                log_date: r.get(2)?,
                user: person(r, 3)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;

    let mut stmt = conn.prepare(
        r#"SELECT w.id, w."averageWeight", w."logDate", u.firstname, u.surname, u.role
           FROM weight_records w LEFT JOIN users u ON u.id = w."userId"
           WHERE w."batchId" = ?1 ORDER BY w."logDate" DESC, w.rowid DESC"#,
    )?;
    let weight_records: Vec<WeightEntry> = stmt
        .query_map([id], |r| {
            let w: String = r.get(1)?;
            Ok(WeightEntry {
                id: r.get(0)?,
                average_weight: qty(&w).to_db_text(),
                log_date: r.get(2)?,
                user: person(r, 3)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;

    let schedules = views::health_schedules(conn, farm_id)?;
    let mine = |v: Vec<ScheduleView>| {
        v.into_iter()
            .filter(|s| s.batch_id == id)
            .collect::<Vec<_>>()
    };

    // ---- Metrics
    let age_in_days = match (
        time::epoch_millis(now),
        time::epoch_millis(&batch.arrival_date),
    ) {
        (Some(n), Some(a)) => ((n - a).max(0) / 86_400_000) as i64,
        _ => 0,
    };
    let total_feed = feeding_logs
        .iter()
        .fold(Quantity::ZERO, |s, l| s + qty(&l.amount_consumed));
    let total_eggs: i64 = egg_production.iter().map(|e| e.eggs_collected).sum();
    let dead: Vec<&MortalityEntry> = mortality_records
        .iter()
        .filter(|m| m.kind == "DEAD")
        .collect();
    let total_mortality: i64 = dead.iter().map(|m| m.count).sum();
    let initial = batch.initial_count;
    let mortality_rate = if initial > 0 {
        total_mortality as f64 / initial as f64 * 100.0
    } else {
        0.0
    };
    let latest_weight = weight_records
        .first()
        .map(|w| to_f64(qty(&w.average_weight)))
        .unwrap_or(0.0);
    let divisor = batch.current_count as f64 * latest_weight;
    let fcr = if latest_weight > 0.0 && divisor > 0.0 {
        to_f64(total_feed) / divisor
    } else {
        0.0
    };

    // ---- Daily series
    let egg_daily = by_day(
        egg_production
            .iter()
            .map(|e| (e.log_date.clone(), e.eggs_collected)),
    )
    .into_iter()
    .map(|(key, eggs)| EggPoint {
        label: day_label(&key),
        eggs,
    })
    .collect();
    let mut cumulative = 0;
    let mortality_daily = by_day(dead.iter().map(|m| (m.log_date.clone(), m.count)))
        .into_iter()
        .map(|(key, deaths)| {
            cumulative += deaths;
            MortalityPoint {
                label: day_label(&key),
                deaths,
                rate: if initial > 0 {
                    (cumulative as f64 / initial as f64 * 10000.0).round() / 100.0
                } else {
                    0.0
                },
            }
        })
        .collect();

    let mut stmt = conn.prepare(&format!(
        r#"SELECT id, "itemName", "stockLevel", unit FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 0 AND category IN ({FEED_CATEGORIES})
           ORDER BY "itemName" ASC, rowid ASC"#
    ))?;
    let feed_inventory = stmt
        .query_map([farm_id], |r| {
            let level: String = r.get(2)?;
            Ok(FeedOption {
                id: r.get(0)?,
                item_name: r.get(1)?,
                stock_level: qty(&level).to_db_text(),
                unit: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;

    let (vaccine_inventory, medicine_inventory) = if access.edit_health {
        let inv = views::health_inventory(conn, farm_id)?;
        (inv.vaccine, inv.medicine)
    } else {
        (Vec::new(), Vec::new())
    };

    let initial_costs = initial_costs(conn, id)?;
    let (finance, sales, active) = if access.view_finance {
        let m = flock_money(conn, farm_id, id, &batch.arrival_date, &initial_costs, now)?;
        (Some(m.finance), m.revenue, m.active)
    } else {
        (None, Vec::new(), Vec::new())
    };

    let is_layer = batch.kind == "POULTRY_LAYER";
    Ok(Some(FlockDetailView {
        metrics: FlockMetrics {
            age_in_days,
            total_feed: to_f64(total_feed),
            total_eggs,
            total_mortality,
            mortality_rate: round2(mortality_rate),
            latest_weight,
            fcr: round2(fcr),
            is_layer,
        },
        logs: FlockLogs {
            feeding_logs,
            mortality_records,
            egg_production,
            weight_records,
            vaccinations: mine(schedules.vaccinations),
            medications: mine(schedules.medications),
            sales_records: sales
                .iter()
                .map(|s| SaleEntry {
                    id: s.id.clone(),
                    description: s.description.clone(),
                    quantity: s.quantity.unwrap_or(0.0),
                    unit_price: s.unit_price.unwrap_or(0.0),
                    total_price: s.total_price,
                    log_date: s.date.clone(),
                })
                .collect(),
        },
        batch,
        egg_daily,
        mortality_daily,
        feed_inventory,
        vaccine_inventory,
        medicine_inventory,
        finance,
        can_edit_finance: access.edit_finance,
        sales_daily: sales_by_day(&sales),
        initial_costs,
        allocation_batches: if access.edit_finance {
            active
        } else {
            Vec::new()
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_labels_read_like_the_web() {
        assert_eq!(day_label("2026-12-21"), "Dec 21");
        assert_eq!(day_label("2026-01-05"), "Jan 5");
    }

    #[test]
    fn series_keep_the_last_thirty_days() {
        let rows = (1..=40).map(|d| (format!("2026-01-{d:02}T08:00:00.000Z"), 1));
        let days = by_day(rows);
        assert_eq!(days.len(), 30);
        assert_eq!(days[0].0, "2026-01-11");
        let same = by_day(
            vec![
                ("2026-01-01T01:00:00.000Z".to_string(), 2),
                ("2026-01-01T23:00:00.000Z".to_string(), 3),
            ]
            .into_iter(),
        );
        assert_eq!(same, vec![("2026-01-01".to_string(), 5)]);
    }
}
