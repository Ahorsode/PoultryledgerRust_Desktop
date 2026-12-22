//! The dashboard (`getDashboardStats` and `getMonthlyProductionSummary`).
//!
//! Like the web, most totals do not leave out deleted rows. The web also adds
//! its old `sales` table to revenue; nothing writes it any more and this
//! database has no such table, so orders are all the revenue there is.

use std::collections::{BTreeMap, HashMap};

use pl_domain::access::{Action, AuthContext, Module};
use pl_domain::feed::{is_feed_category, is_low_stock, DEFAULT_REORDER_LEVEL};
use pl_domain::livestock::{breed_display_name, format_livestock_type, normalize_breed_value};
use pl_domain::money::Quantity;
use pl_domain::performance::{
    biomass_gain, fcr_target, feed_conversion, fixed, global_fcr, is_past_reminder, priorities,
    profit_trend, revenue_target, sum, weight_span, FeedShortfall, FlockFcr, Priority,
};
use pl_domain::{time, Role};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::analytics::{dated, flock_name, total, EGGS, FEEDINGS, WEIGHTS};
use crate::batch_finance::{num, rows};
use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DashboardAlert {
    /// "VACCINE", "MEDICATION", "EGGS" or "FEED".
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub message: String,
    /// "warning" or "error".
    pub severity: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct LowStockItem {
    pub name: String,
    pub stock_level: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DayCount {
    /// `YYYY-MM-DD`.
    pub date: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ActiveUnit {
    pub id: String,
    pub batch_name: String,
    pub type_label: String,
    pub breed_label: String,
    pub house_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub quantity: i64,
    /// "kg", or "Tonnes" for cattle.
    pub unit: String,
    pub started: String,
    /// "Day 12" for poultry, "2 Mon, 5 Days" for the rest.
    pub age_label: String,
    /// Age against the breed's target age, 0 to 100.
    pub progress: f64,
}

/// Money and eggs of the last 30 days.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct MonthSummary {
    pub revenue: f64,
    pub expenses: f64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub eggs: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RevenuePoint {
    pub date: String,
    pub revenue: f64,
    /// The mean over the days that had sales.
    pub target: f64,
}

/// The owner's "Farm summary".
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ExecutiveView {
    pub total_profit: f64,
    pub profit_trend: f64,
    pub global_fcr: f64,
    pub total_debt: f64,
    pub supplier_debt: f64,
    pub customer_debt: f64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub active_livestock: i64,
    pub priorities: Vec<Priority>,
    pub revenue: Vec<RevenuePoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RecentOrder {
    pub order_date: String,
    pub total_amount: f64,
    /// The web forgets to read the name and status and says "Walk-in" for all.
    pub customer_name: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DashboardView {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_birds: i64,
    pub mortality_rate: f64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub overall_dead: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub today_dead: i64,
    /// Eggs in the first egg stock item.
    pub egg_stock: f64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub today_eggs: i64,
    pub feed_week: f64,
    pub egg_week: Vec<DayCount>,
    pub alerts: Vec<DashboardAlert>,
    pub low_feed_items: Vec<LowStockItem>,
    pub active_units: Vec<ActiveUnit>,
    /// None for those who may not see finance.
    pub summary: Option<MonthSummary>,
    /// Only for the owner.
    pub executive: Option<ExecutiveView>,
    /// The 5 newest orders of the last 7 days, for the finance roles.
    pub recent_orders: Vec<RecentOrder>,
    /// The farm's plan is PREMIUM, which gives the owner the summary.
    pub is_premium: bool,
}

fn count(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<i64> {
    Ok(conn
        .query_row(sql, params, |r| r.get::<_, Option<i64>>(0))?
        .unwrap_or(0))
}

fn money(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<f64> {
    Ok(sum(rows(conn, sql, params, |r| num(r, 0))?))
}

fn alerts(
    conn: &Connection,
    farm: &str,
    now: &str,
    eggs: i64,
    layers: usize,
) -> Result<Vec<DashboardAlert>> {
    let mut out = Vec::new();
    let mut schedules =
        |sql: &str, until: Option<&str>, kind: &str, title: &str, severity: &str| {
            let list = rows(conn, sql, params![farm, until], |r| {
                let (name, batch, id): (String, Option<String>, String) =
                    (r.get(0)?, r.get(1)?, r.get(2)?);
                Ok(DashboardAlert {
                    kind: kind.into(),
                    title: title.into(),
                    message: format!(
                        "{name} for {}",
                        batch.filter(|b| !b.is_empty()).unwrap_or(id)
                    ),
                    severity: severity.into(),
                })
            })?;
            out.extend(list);
            Ok::<_, crate::StoreError>(())
        };
    let soon = time::add_days(now, 3).unwrap_or_default();
    schedules(
        r#"SELECT s."vaccineName", b."batchName", s."batchId" FROM vaccination_schedules s
           LEFT JOIN batches b ON b.id = s."batchId"
           WHERE s."farmId" = ?1 AND s.status = 'PENDING' AND s."scheduledDate" <= ?2 ORDER BY s.rowid"#,
        Some(&soon),
        "VACCINE",
        "Upcoming Vaccination",
        "warning",
    )?;
    // Every pending medication, however far off, as on the web.
    schedules(
        r#"SELECT s."medicationName", b."batchName", s."batchId" FROM medication_schedules s
           LEFT JOIN batches b ON b.id = s."batchId"
           WHERE s."farmId" = ?1 AND s.status = 'PENDING' AND ?2 IS NULL ORDER BY s.rowid"#,
        None,
        "MEDICATION",
        "Medication Due",
        "error",
    )?;

    let (egg_time, feed_time): (Option<String>, Option<String>) = conn
        .query_row(
            r#"SELECT "eggRecordReminderTime", "feedRecordReminderTime" FROM farm_settings WHERE "farmId" = ?1"#,
            [farm],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or_default();
    let egg_time = egg_time.unwrap_or_else(|| "18:00".into());
    let feed_time = feed_time.unwrap_or_else(|| "18:00".into());
    let fed_today = count(
        conn,
        r#"SELECT count(*) FROM daily_feeding_logs
           WHERE "farmId" = ?1 AND is_deleted = 0 AND substr(log_date, 1, 10) = ?2"#,
        [farm, time::day_key(now)],
    )?;
    let mut remind = |kind: &str, title: &str, message: String| {
        out.push(DashboardAlert {
            kind: kind.into(),
            title: title.into(),
            message,
            severity: "warning".into(),
        });
    };
    if layers > 0 && eggs <= 0 && is_past_reminder(&egg_time, now) {
        remind(
            "EGGS",
            "Egg Collection Reminder",
            format!("No egg record logged today (reminder: {egg_time})"),
        );
    }
    if fed_today == 0 && is_past_reminder(&feed_time, now) {
        remind(
            "FEED",
            "Feed Log Reminder",
            format!("No feeding record logged today (reminder: {feed_time})"),
        );
    }
    Ok(out)
}

struct FeedItem {
    id: String,
    name: String,
    stock: f64,
    unit: String,
    low: bool,
    threshold: f64,
}

fn feed_items(conn: &Connection, farm: &str) -> Result<Vec<FeedItem>> {
    let list = rows(
        conn,
        r#"SELECT id, "itemName", "stockLevel", unit, category, "reorderLevel" FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 0 ORDER BY rowid"#,
        [farm],
        |r| {
            let category: Option<String> = r.get(4)?;
            if !is_feed_category(category.as_deref()) {
                return Ok(None);
            }
            let read = |t: Option<String>| t.and_then(|t| Quantity::from_db_text(&t).ok());
            let reorder = read(r.get(5)?);
            Ok(Some(FeedItem {
                id: r.get(0)?,
                name: r.get(1)?,
                stock: num(r, 2)?,
                unit: r.get(3)?,
                low: is_low_stock(read(r.get(2)?).unwrap_or(Quantity::ZERO), reorder),
                threshold: match reorder {
                    Some(_) => num(r, 5)?.max(0.0),
                    None => DEFAULT_REORDER_LEVEL as f64,
                },
            }))
        },
    )?;
    Ok(list.into_iter().flatten().collect())
}

/// The feed items that will not last two days (or are under their reorder
/// level when nothing was fed from them), the soonest first.
fn shortfalls(items: &[FeedItem], used: &HashMap<String, f64>) -> Vec<FeedShortfall> {
    let mut list: Vec<FeedShortfall> = items
        .iter()
        .filter(|i| i.stock > 0.0)
        .filter_map(|i| {
            let daily = used.get(&i.id).copied().unwrap_or(0.0) / 7.0;
            let short = if daily > 0.0 {
                i.stock < daily * 2.0
            } else {
                i.stock < i.threshold
            };
            short.then(|| FeedShortfall {
                name: i.name.clone(),
                stock_level: i.stock,
                unit: if i.unit.is_empty() {
                    "units".into()
                } else {
                    i.unit.clone()
                },
                hours_of_reserve: if daily > 0.0 {
                    i.stock / daily * 24.0
                } else {
                    0.0
                },
            })
        })
        .collect();
    list.sort_by(|a, b| a.hours_of_reserve.total_cmp(&b.hours_of_reserve));
    list
}

fn flock_ratios(conn: &Connection, farm: &str) -> Result<Vec<FlockFcr>> {
    let flocks = rows(
        conn,
        r#"SELECT id, "batchName", local_batch_id, type, "currentCount" FROM batches
           WHERE "farmId" = ?1 AND status = 'active' AND is_deleted = 0 ORDER BY rowid"#,
        [farm],
        |r| {
            let id: String = r.get(0)?;
            Ok((
                flock_name(r.get(1)?, r.get(2)?, &id),
                id,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
            ))
        },
    )?;
    flocks
        .into_iter()
        .map(|(name, id, kind, birds)| {
            let (first, latest) = weight_span(&dated(conn, WEIGHTS, &id)?);
            let fcr = feed_conversion(
                &kind,
                total(&dated(conn, FEEDINGS, &id)?),
                total(&dated(conn, EGGS, &id)?),
                biomass_gain(first, latest, birds),
            );
            Ok((name, fcr, fcr_target(&kind)))
        })
        .collect()
}

/// `formatAge` of `useLivestockStats`.
fn age_label(days: i64, kind: &str) -> String {
    if kind.starts_with("POULTRY") {
        return format!("Day {days}");
    }
    let (months, rest) = (days.div_euclid(30), days % 30);
    if months == 0 {
        format!("{rest} Days")
    } else {
        format!("{months} Mon, {rest} Days")
    }
}

pub fn dashboard(conn: &Connection, ctx: &AuthContext, now: &str) -> Result<DashboardView> {
    let farm = ctx.farm_id.as_str();
    let view_finance = ctx.can(Module::Finance, Action::View);
    let today = time::day_start(now);
    let week_start = time::day_start(&time::add_days(now, -6).unwrap_or_default());
    let days = time::days_between(&week_start, now);

    let total_birds = count(
        conn,
        r#"SELECT SUM("currentCount") FROM batches WHERE "farmId" = ?1 AND status = 'active'"#,
        [farm],
    )?;
    let overall_dead = count(
        conn,
        r#"SELECT SUM(count) FROM mortality WHERE "farmId" = ?1 AND type = 'DEAD'"#,
        [farm],
    )?;
    let today_dead = count(
        conn,
        r#"SELECT SUM(count) FROM mortality WHERE "farmId" = ?1 AND type = 'DEAD' AND "logDate" >= ?2"#,
        [farm, &today],
    )?;
    let initial = count(
        conn,
        r#"SELECT SUM("initialCount") FROM batches WHERE "farmId" = ?1"#,
        [farm],
    )?;
    let today_eggs = count(
        conn,
        r#"SELECT SUM("eggsCollected") FROM egg_production WHERE "farmId" = ?1 AND "logDate" >= ?2"#,
        [farm, &today],
    )?;
    let egg_stock = rows(
        conn,
        r#"SELECT "stockLevel" FROM inventory WHERE "farmId" = ?1 AND category = 'EGGS' ORDER BY rowid LIMIT 1"#,
        [farm],
        |r| num(r, 0),
    )?
    .first()
    .copied()
    .unwrap_or(0.0);

    let by_day: BTreeMap<String, i64> = rows(
        conn,
        r#"SELECT substr("logDate", 1, 10), SUM("eggsCollected") FROM egg_production
           WHERE "farmId" = ?1 AND "logDate" >= ?2 GROUP BY 1"#,
        [farm, &week_start],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?
    .into_iter()
    .collect();
    let egg_week = days
        .iter()
        .map(|d| DayCount {
            date: d.clone(),
            count: by_day.get(d).copied().unwrap_or(0),
        })
        .collect();

    let fed = rows(
        conn,
        r#"SELECT feed_type_id, amount_consumed, substr(log_date, 1, 10) FROM daily_feeding_logs
           WHERE "farmId" = ?1 AND is_deleted = 0 AND log_date >= ?2 ORDER BY log_date, rowid"#,
        [farm, &week_start],
        |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                num(r, 1)?,
                r.get::<_, String>(2)?,
            ))
        },
    )?;
    // Feedings dated after today are in no day's total.
    let feed_week = sum(fed.iter().filter(|f| days.contains(&f.2)).map(|f| f.1));
    let mut used = HashMap::<String, f64>::new();
    for (item, amount, _) in &fed {
        if let Some(item) = item {
            *used.entry(item.clone()).or_default() += amount;
        }
    }
    let items = feed_items(conn, farm)?;

    let mut layers = 0;
    let active_units = rows(
        conn,
        r#"SELECT b.id, b."batchName", b.type, b."breedType", h.name, b."currentCount", b."arrivalDate"
           FROM batches b LEFT JOIN houses h ON h.id = b."houseId"
           WHERE b."farmId" = ?1 AND b.status = 'active' ORDER BY b.rowid"#,
        [farm],
        |r| {
            let (kind, breed, started): (String, String, String) =
                (r.get(2)?, r.get(3)?, r.get(6)?);
            layers += usize::from(kind.contains("LAYER"));
            let age = time::whole_days(&started, now);
            let target = if normalize_breed_value(&breed) == "ross_308" {
                42.0
            } else {
                700.0
            };
            Ok(ActiveUnit {
                id: r.get(0)?,
                batch_name: r.get(1)?,
                type_label: format_livestock_type(&kind),
                breed_label: breed_display_name(if breed.is_empty() { "Unknown" } else { &breed }),
                house_name: r
                    .get::<_, Option<String>>(4)?
                    .unwrap_or_else(|| "N/A".into()),
                quantity: r.get(5)?,
                unit: if kind == "CATTLE" { "Tonnes" } else { "kg" }.into(),
                age_label: age_label(age, &kind),
                progress: (age as f64 / target * 100.0).clamp(0.0, 100.0),
                started,
            })
        },
    )?;

    // Orders of the last 7 days; cancelled and deleted ones count, as on the web.
    let orders = if view_finance {
        rows(
            conn,
            r#"SELECT o.order_date, o."totalAmount", c.name, o.status FROM orders o
               LEFT JOIN customers c ON c.id = o."customerId"
               WHERE o."farmId" = ?1 AND o.order_date >= ?2 ORDER BY o.order_date, o.rowid"#,
            [farm, &week_start],
            |r| {
                Ok(RecentOrder {
                    order_date: r.get(0)?,
                    total_amount: num(r, 1)?,
                    customer_name: r.get(2)?,
                    status: r.get(3)?,
                })
            },
        )?
    } else {
        Vec::new()
    };

    let owner = ctx.role == Role::Owner;
    let executive = if owner {
        let revenue: Vec<f64> = days
            .iter()
            .map(|d| {
                let day = orders.iter().filter(|o| time::day_key(&o.order_date) == d);
                sum(day.map(|o| o.total_amount))
            })
            .collect();
        let earned = sum(revenue.iter().copied());
        let before_start = time::day_start(&time::add_days(now, -13).unwrap_or_default());
        let earned_before = money(
            conn,
            r#"SELECT "totalAmount" FROM orders
               WHERE "farmId" = ?1 AND order_date >= ?2 AND order_date < ?3"#,
            [farm, &before_start, &week_start],
        )?;
        let spent = money(
            conn,
            r#"SELECT amount FROM expenses WHERE "farmId" = ?1 AND is_deleted = 0 AND expense_date >= ?2"#,
            [farm, &week_start],
        )?;
        let supplier_debt = money(
            conn,
            r#"SELECT "balanceOwed" FROM suppliers WHERE "farmId" = ?1"#,
            [farm],
        )?;
        let customer_debt = money(
            conn,
            r#"SELECT "balanceOwed" FROM customers WHERE "farmId" = ?1"#,
            [farm],
        )?;
        let top_supplier = rows(
            conn,
            r#"SELECT name, "balanceOwed" FROM suppliers WHERE "farmId" = ?1 ORDER BY rowid"#,
            [farm],
            |r| Ok((r.get::<_, String>(0)?, num(r, 1)?)),
        )?
        .into_iter()
        .filter(|s| s.1 > 0.0)
        .fold(None::<(String, f64)>, |top, s| match top {
            Some(t) if t.1 >= s.1 => Some(t),
            _ => Some(s),
        });
        let ratios = flock_ratios(conn, farm)?;
        let target = revenue_target(&revenue);
        Some(ExecutiveView {
            total_profit: earned - spent,
            // Revenue against the 7 days before these.
            profit_trend: fixed(profit_trend(earned, earned_before), 1),
            global_fcr: fixed(
                global_fcr(&ratios.iter().map(|r| r.1).collect::<Vec<_>>()),
                2,
            ),
            total_debt: supplier_debt + customer_debt,
            supplier_debt,
            customer_debt,
            active_livestock: total_birds,
            priorities: priorities(
                top_supplier.as_ref().map(|s| (s.0.as_str(), s.1)),
                &shortfalls(&items, &used),
                &ratios,
            ),
            revenue: days
                .iter()
                .zip(&revenue)
                .map(|(date, revenue)| RevenuePoint {
                    date: date.clone(),
                    revenue: *revenue,
                    target,
                })
                .collect(),
        })
    } else {
        None
    };

    let month = time::add_days(now, -30).unwrap_or_default();
    let summary = if view_finance {
        Some(MonthSummary {
            revenue: money(
                conn,
                r#"SELECT "totalAmount" FROM orders WHERE "farmId" = ?1 AND order_date >= ?2"#,
                [farm, &month],
            )?,
            expenses: money(
                conn,
                r#"SELECT amount FROM expenses WHERE "farmId" = ?1 AND expense_date >= ?2"#,
                [farm, &month],
            )?,
            eggs: count(
                conn,
                r#"SELECT SUM("eggsCollected") FROM egg_production WHERE "farmId" = ?1 AND "logDate" >= ?2"#,
                [farm, &month],
            )?,
        })
    } else {
        None
    };
    let tier: String = conn.query_row(
        r#"SELECT "subscriptionTier" FROM farms WHERE id = ?1"#,
        [farm],
        |r| r.get(0),
    )?;

    let mut recent_orders = orders;
    recent_orders.sort_by(|a, b| b.order_date.cmp(&a.order_date));
    recent_orders.truncate(5);

    Ok(DashboardView {
        total_birds,
        mortality_rate: if initial > 0 {
            fixed(overall_dead as f64 / initial as f64 * 100.0, 2)
        } else {
            0.0
        },
        overall_dead,
        today_dead,
        egg_stock,
        today_eggs,
        feed_week,
        egg_week,
        alerts: alerts(conn, farm, now, today_eggs, layers)?,
        low_feed_items: items
            .iter()
            .filter(|i| i.low)
            .map(|i| LowStockItem {
                name: i.name.clone(),
                stock_level: i.stock,
            })
            .collect(),
        active_units,
        summary,
        executive,
        recent_orders,
        is_premium: tier == "PREMIUM",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_read_like_the_web() {
        assert_eq!(age_label(12, "POULTRY_LAYER"), "Day 12");
        assert_eq!(age_label(12, "PIG"), "12 Days");
        assert_eq!(age_label(65, "CATTLE"), "2 Mon, 5 Days");
    }

    #[test]
    fn feed_runs_short_by_use_before_reorder_level() {
        let item = |id: &str, stock: f64, threshold: f64| FeedItem {
            id: id.into(),
            name: id.into(),
            stock,
            unit: "bags".into(),
            low: false,
            threshold,
        };
        let items = [
            item("steady", 100.0, 500.0),
            item("fast", 10.0, 1.0),
            item("unused", 5.0, 20.0),
            item("empty", 0.0, 20.0),
        ];
        let used = HashMap::from([("steady".to_string(), 70.0), ("fast".to_string(), 70.0)]);
        let list = shortfalls(&items, &used);
        let names: Vec<_> = list
            .iter()
            .map(|s| (s.name.as_str(), s.hours_of_reserve))
            .collect();
        assert_eq!(names, [("unused", 0.0), ("fast", 24.0)]);
    }
}
