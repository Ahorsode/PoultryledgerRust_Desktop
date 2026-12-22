//! The reports page's farm figures (`generateComprehensiveFarmReport`).
//!
//! Money comes from the ledger only, as on the web. Days are UTC.

use std::collections::BTreeMap;

use pl_domain::performance::{fixed, sum as total};
use pl_domain::time;
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::batch_finance::{num, rows};
use crate::Result;

/// Weight per bird the web assumes for its average FCR, whatever was weighed.
const ASSUMED_WEIGHT: f64 = 1.8;
/// The average FCR the web shows when no flock has been fed.
const FCR_WITHOUT_FEED: f64 = 1.65;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ReportKpis {
    pub total_revenue: f64,
    pub total_expense: f64,
    pub net_income: f64,
    pub total_feed_consumed: f64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_eggs_collected: i64,
    /// Deaths and sick birds together, as on the web.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_mortality: i64,
    pub mortality_rate: f64,
    pub average_fcr: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CategoryTotal {
    pub category: String,
    pub amount: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct MoneyDay {
    pub date: String,
    pub revenue: f64,
    pub expense: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ReportTransaction {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub category: String,
    pub amount: f64,
    pub payment_status: String,
    pub payment_method: String,
    pub transaction_date: String,
    pub reference_num: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ReportFlock {
    pub id: String,
    pub batch_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub initial_count: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current_count: i64,
    pub status: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub mortality_count: i64,
    pub feed_consumed: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: String,
    pub action_type: Option<String>,
    pub description: Option<String>,
    pub created_at: String,
    pub user_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FarmReportView {
    pub start_date: String,
    pub end_date: String,
    pub kpis: ReportKpis,
    /// The 15 newest ledger entries, which is what the PDF lists.
    pub financials: Vec<ReportTransaction>,
    pub revenue_by_category: Vec<CategoryTotal>,
    pub expense_by_category: Vec<CategoryTotal>,
    pub daily_trends: Vec<MoneyDay>,
    pub batches: Vec<ReportFlock>,
    /// The 30 newest audit notes.
    pub audit_timeline: Vec<AuditEntry>,
}

fn add(list: &mut Vec<CategoryTotal>, category: &str, amount: f64) {
    match list.iter_mut().find(|c| c.category == category) {
        Some(c) => c.amount += amount,
        None => list.push(CategoryTotal {
            category: category.into(),
            amount,
        }),
    }
}

/// `start` and `end` are timestamps; the whole of `end`'s day is included.
pub fn farm_report(
    conn: &Connection,
    farm_id: &str,
    start: &str,
    end: &str,
) -> Result<FarmReportView> {
    let end = format!("{}T23:59:59.999Z", time::day_key(end));
    let range = params![farm_id, start, end];

    let transactions = rows(
        conn,
        "SELECT id, type, category, amount, payment_status, payment_method, transaction_date, reference_num
         FROM financial_transactions
         WHERE farm_id = ?1 AND transaction_date >= ?2 AND transaction_date <= ?3
           AND is_deleted = 0 AND deleted_at IS NULL
         ORDER BY transaction_date DESC, rowid DESC",
        range,
        |r| {
            Ok(ReportTransaction {
                id: r.get(0)?,
                kind: r.get(1)?,
                category: r.get(2)?,
                amount: num(r, 3)?,
                payment_status: r.get(4)?,
                payment_method: r.get(5)?,
                transaction_date: r.get(6)?,
                reference_num: r.get(7)?,
            })
        },
    )?;
    let mut trends: BTreeMap<String, (f64, f64)> = time::days_between(start, &end)
        .into_iter()
        .map(|d| (d, (0.0, 0.0)))
        .collect();
    let (mut revenue, mut expense) = (Vec::new(), Vec::new());
    let (mut total_revenue, mut total_expense) = (0.0, 0.0);
    for t in &transactions {
        let day = trends.get_mut(time::day_key(&t.transaction_date));
        if t.kind == "REVENUE" {
            total_revenue += t.amount;
            add(&mut revenue, &t.category, t.amount);
            if let Some(day) = day {
                day.0 += t.amount;
            }
        } else {
            total_expense += t.amount;
            add(&mut expense, &t.category, t.amount);
            if let Some(day) = day {
                day.1 += t.amount;
            }
        }
    }

    let total_feed_consumed = total(rows(
        conn,
        r#"SELECT amount_consumed FROM daily_feeding_logs
           WHERE "farmId" = ?1 AND log_date >= ?2 AND log_date <= ?3 AND is_deleted = 0
           ORDER BY log_date, rowid"#,
        range,
        |r| num(r, 0),
    )?);
    let sum = |sql: &str| -> Result<i64> { Ok(conn.query_row(sql, range, |r| r.get(0))?) };
    let total_eggs_collected = sum(
        r#"SELECT COALESCE(SUM("eggsCollected"), 0) FROM egg_production
           WHERE "farmId" = ?1 AND "logDate" >= ?2 AND "logDate" <= ?3 AND is_deleted = 0"#,
    )?;
    let total_mortality = sum(r#"SELECT COALESCE(SUM(count), 0) FROM mortality
           WHERE "farmId" = ?1 AND "logDate" >= ?2 AND "logDate" <= ?3 AND is_deleted = 0"#)?;

    let mut batches = rows(
        conn,
        r#"SELECT b.id, b."batchName", b.local_batch_id, b."initialCount", b."currentCount", b.status,
                  (SELECT COALESCE(SUM(m.count), 0) FROM mortality m
                   WHERE m."batchId" = b.id AND m.is_deleted = 0)
           FROM batches b WHERE b."farmId" = ?1 AND b.is_deleted = 0 ORDER BY b.rowid"#,
        [farm_id],
        |r| {
            let id: String = r.get(0)?;
            let name: String = r.get(1)?;
            let local: Option<i64> = r.get(2)?;
            Ok(ReportFlock {
                batch_name: match (name.is_empty(), local.filter(|n| *n != 0)) {
                    (false, _) => name,
                    (true, Some(n)) => format!("Batch {n}"),
                    (true, None) => format!("Batch {}", id.chars().take(5).collect::<String>()),
                },
                id,
                initial_count: r.get(3)?,
                current_count: r.get(4)?,
                status: r.get(5)?,
                mortality_count: r.get(6)?,
                feed_consumed: 0.0,
            })
        },
    )?;
    for b in &mut batches {
        b.feed_consumed = total(rows(
            conn,
            "SELECT amount_consumed FROM daily_feeding_logs
             WHERE batch_id = ?1 AND is_deleted = 0 ORDER BY rowid",
            [&b.id],
            |r| num(r, 0),
        )?);
    }
    let active = batches.iter().filter(|b| b.status == "active");
    let (initial, current) = active.fold((0, 0), |(i, c), b| {
        (i + b.initial_count, c + b.current_count)
    });
    let ratios: Vec<f64> = batches
        .iter()
        .filter(|b| b.feed_consumed > 0.0 && b.current_count > 0)
        .map(|b| b.feed_consumed / (b.current_count as f64 * ASSUMED_WEIGHT))
        .collect();

    let audit_timeline = rows(
        conn,
        "SELECT a.id, a.action_type, a.description, a.created_at, u.id,
                trim(COALESCE(u.firstname, '') || ' ' || COALESCE(u.surname, ''))
         FROM audit_logs a LEFT JOIN users u ON u.id = a.user_id
         WHERE a.farm_id = ?1 AND a.created_at >= ?2 AND a.created_at <= ?3
         ORDER BY a.created_at DESC, a.rowid DESC LIMIT 30",
        range,
        |r| {
            let user: Option<String> = r.get(4)?;
            Ok(AuditEntry {
                id: r.get(0)?,
                action_type: r.get(1)?,
                description: r.get(2)?,
                created_at: r.get(3)?,
                user_name: match user {
                    Some(_) => r.get(5)?,
                    None => "System".into(),
                },
            })
        },
    )?;

    Ok(FarmReportView {
        start_date: start.into(),
        end_date: end.clone(),
        kpis: ReportKpis {
            total_revenue,
            total_expense,
            net_income: total_revenue - total_expense,
            total_feed_consumed,
            total_eggs_collected,
            total_mortality,
            mortality_rate: if initial > 0 {
                fixed((initial - current) as f64 / initial as f64 * 100.0, 2)
            } else {
                0.0
            },
            average_fcr: if ratios.is_empty() {
                FCR_WITHOUT_FEED
            } else {
                fixed(ratios.iter().sum::<f64>() / ratios.len() as f64, 2)
            },
        },
        financials: transactions.into_iter().take(15).collect(),
        revenue_by_category: revenue,
        expense_by_category: expense,
        daily_trends: trends
            .into_iter()
            .map(|(date, (revenue, expense))| MoneyDay {
                date,
                revenue,
                expense,
            })
            .collect(),
        batches,
        audit_timeline,
    })
}
