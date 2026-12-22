//! Ports of `lib/analytics/batch-performance.ts`, `lib/analytics/executive-metrics.ts`
//! and `lib/reminders/farm-reminders.ts`: feed conversion, mortality, the
//! weekly trend, the dashboard's priorities and the daily reminders.
//!
//! Figures are `f64`, rounded at the same steps as the web's. Weeks and days
//! are UTC, as on the web's server.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::batch_finance::js_round;
use crate::time;

/// JavaScript's `toFixed`: exact halves go away from zero.
pub fn to_fixed(v: f64, decimals: usize) -> String {
    let exact = format!("{:.1074}", v.abs());
    let point = exact.find('.').unwrap_or(exact.len());
    let rest = &exact[point + 1 + decimals..];
    let is_half = rest.starts_with('5') && rest[1..].bytes().all(|b| b == b'0');
    if !is_half {
        return format!("{v:.decimals$}");
    }
    let factor = 10f64.powi(decimals as i32);
    let up = ((v.abs() * factor).floor() + 1.0) / factor;
    format!("{:.decimals$}", up.copysign(v))
}

/// `Number(x.toFixed(d))`.
pub fn fixed(v: f64, decimals: usize) -> f64 {
    to_fixed(v, decimals).parse().unwrap_or(0.0)
}

/// Adds up as JavaScript's `reduce(…, 0)` does. Rust's `sum()` of no floats is
/// -0.0, which the screen would show as "-0".
pub fn sum(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(0.0, |total, v| total + v)
}

/// `roundMetric`.
fn round_metric(v: f64, decimals: i32) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    let factor = 10f64.powi(decimals);
    js_round(v * factor) / factor
}

fn is_layer(kind: &str) -> bool {
    kind.to_uppercase().contains("LAYER")
}

/// `calculateFeedConversionRatio`: feed per egg for layers, per kg gained for the rest.
pub fn feed_conversion(kind: &str, feed: f64, eggs: f64, gain: f64) -> f64 {
    let output = if is_layer(kind) { eggs } else { gain };
    if output <= 0.0 {
        return 0.0;
    }
    round_metric(feed / output, 2)
}

/// `calculateMortalityRatePercentage`.
pub fn mortality_rate(dead: i64, initial: i64) -> f64 {
    if initial <= 0 {
        return 0.0;
    }
    round_metric(dead as f64 / initial as f64 * 100.0, 2)
}

/// `calculateBatchBiomassGain`: kg the living birds put on.
pub fn biomass_gain(first_weight: f64, latest_weight: f64, birds: i64) -> f64 {
    round_metric((latest_weight - first_weight).max(0.0) * birds as f64, 3)
}

/// The first and latest average weight, oldest record first. A latest weight
/// of 0 counts as missing.
pub fn weight_span(weights: &[(String, f64)]) -> (f64, f64) {
    let first = weights.first().map_or(0.0, |w| w.1);
    let latest = weights.last().map_or(0.0, |w| w.1);
    (first, if latest == 0.0 { first } else { latest })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WeeklyFcrPoint {
    /// The week's Monday.
    pub week: String,
    pub label: String,
    pub feed: f64,
    /// Eggs for layers, kg gained for the rest.
    pub output: f64,
    pub fcr: f64,
}

/// `buildWeeklyFcrTrend`. Every list is `(timestamp, amount)`, weights oldest first.
pub fn weekly_fcr(
    kind: &str,
    feedings: &[(String, f64)],
    eggs: &[(String, f64)],
    weights: &[(String, f64)],
    birds: i64,
) -> Vec<WeeklyFcrPoint> {
    let mut weeks = BTreeMap::<String, (f64, f64)>::new();
    for (date, amount) in feedings {
        if let Some(week) = time::week_key(date) {
            weeks.entry(week).or_default().0 += amount;
        }
    }
    for (date, count) in eggs {
        if let Some(week) = time::week_key(date) {
            weeks.entry(week).or_default().1 += count;
        }
    }
    weeks
        .into_iter()
        .map(|(week, (feed, eggs))| {
            let feed = round_metric(feed, 2);
            let output = if is_layer(kind) {
                eggs
            } else {
                let start = format!("{week}T00:00:00.000Z");
                let end = time::add_days(&start, 7).unwrap_or_default();
                let latest = |before: &str| {
                    weights
                        .iter()
                        .rev()
                        .find(|w| w.0.as_str() < before)
                        .map_or(0.0, |w| w.1)
                };
                let before = latest(&start);
                let during = latest(&end);
                biomass_gain(before, if during == 0.0 { before } else { during }, birds)
            };
            WeeklyFcrPoint {
                label: day_label(&week),
                fcr: feed_conversion(kind, feed, output, output),
                week,
                feed,
                output,
            }
        })
        .collect()
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "Dec 21" for the UTC day `2026-12-21`.
pub fn day_label(key: &str) -> String {
    let month: usize = key.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    let day: u32 = key.get(8..10).and_then(|d| d.parse().ok()).unwrap_or(1);
    format!("{} {day}", MONTHS[month.clamp(1, 12) - 1])
}

// ---------------------------------------------------------------- dashboard

/// `getFcrTarget`.
pub fn fcr_target(kind: &str) -> f64 {
    let kind = kind.to_uppercase();
    if kind.contains("LAYER") {
        1.7
    } else if kind.contains("BROILER") {
        1.8
    } else {
        2.0
    }
}

/// `computeProfitTrend`: percent change in revenue.
pub fn profit_trend(current: f64, previous: f64) -> f64 {
    if previous <= 0.0 {
        return if current > 0.0 { 100.0 } else { 0.0 };
    }
    (current - previous) / previous * 100.0
}

/// `computeGlobalFcr`: the mean over flocks that have one.
pub fn global_fcr(ratios: &[f64]) -> f64 {
    let valid: Vec<f64> = ratios.iter().copied().filter(|f| *f > 0.0).collect();
    if valid.is_empty() {
        return 0.0;
    }
    valid.iter().sum::<f64>() / valid.len() as f64
}

/// The "cycle average" line of `buildRevenueVelocitySeries`: the mean over days with sales.
pub fn revenue_target(days: &[f64]) -> f64 {
    global_fcr(days)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum PriorityKind {
    Finance,
    Stock,
    Performance,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Priority {
    pub title: String,
    pub detail: String,
    #[serde(rename = "type")]
    pub kind: PriorityKind,
}

/// A feed item running out.
#[derive(Debug, Clone, PartialEq)]
pub struct FeedShortfall {
    pub name: String,
    pub stock_level: f64,
    pub unit: String,
    /// 0 when nothing was fed from it in the last 7 days.
    pub hours_of_reserve: f64,
}

/// `(name, fcr, target)` of a flock.
pub type FlockFcr = (String, f64, f64);

/// `buildStrategicPriorities`. `shortfalls` has the most urgent first.
pub fn priorities(
    top_supplier: Option<(&str, f64)>,
    shortfalls: &[FeedShortfall],
    flocks: &[FlockFcr],
) -> Vec<Priority> {
    let mut out = Vec::new();
    if let Some((name, owed)) = top_supplier.filter(|s| s.1 > 0.0) {
        out.push(Priority {
            title: "Supplier Payment Due".into(),
            detail: format!("Debt to {name} — {} outstanding", to_fixed(owed, 2)),
            kind: PriorityKind::Finance,
        });
    }
    if let Some(feed) = shortfalls.first() {
        let reserve = if feed.hours_of_reserve > 0.0 {
            js_round(feed.hours_of_reserve).max(1.0)
        } else {
            48.0
        };
        out.push(Priority {
            title: "Inventory Shortfall".into(),
            detail: format!(
                "{} below {reserve}-hour reserve ({} {} left)",
                feed.name,
                to_fixed(feed.stock_level, 0),
                feed.unit
            ),
            kind: PriorityKind::Stock,
        });
    }
    // The first of the worst, as a stable sort would leave it.
    let worst =
        flocks
            .iter()
            .filter(|(_, fcr, target)| fcr > target)
            .fold(None::<&FlockFcr>, |top, f| match top {
                Some(t) if t.1 >= f.1 => Some(t),
                _ => Some(f),
            });
    if let Some((name, fcr, target)) = worst {
        out.push(Priority {
            title: "Batch Optimization".into(),
            detail: format!(
                "{name} FCR {} (Target {})",
                to_fixed(*fcr, 2),
                to_fixed(*target, 2)
            ),
            kind: PriorityKind::Performance,
        });
    }
    out
}

// ---------------------------------------------------------------- reminders

/// `isPastReminderTime`: `time` is "18:00"; anything unreadable never fires.
pub fn is_past_reminder(time: &str, now: &str) -> bool {
    let minutes = |t: &str| -> Option<u32> {
        let (h, m) = t.trim().split_once(':')?;
        if h.is_empty() || h.len() > 2 {
            return None;
        }
        let (h, m): (u32, u32) = (h.parse().ok()?, m.get(..2)?.parse().ok()?);
        (h <= 23 && m <= 59).then_some(h * 60 + m)
    };
    match (minutes(time), now.get(11..16).and_then(minutes)) {
        (Some(at), Some(now)) => now >= at,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(day: &str, v: f64) -> (String, f64) {
        (format!("{day}T08:00:00.000Z"), v)
    }

    #[test]
    fn to_fixed_rounds_halves_up_like_javascript() {
        assert_eq!(to_fixed(0.125, 2), "0.13");
        assert_eq!(to_fixed(2.5, 0), "3");
        assert_eq!(to_fixed(-2.5, 0), "-3");
        // Not a half in binary: 1.005 is a little less.
        assert_eq!(to_fixed(1.005, 2), "1.00");
        assert_eq!(to_fixed(1234.5, 2), "1234.50");
        assert_eq!(fixed(33.336, 2), 33.34);
    }

    #[test]
    fn an_empty_sum_is_plain_zero() {
        assert!(sum([]).is_sign_positive());
        assert_eq!(sum([1.5, 2.0]), 3.5);
    }

    #[test]
    fn feed_conversion_is_per_egg_for_layers_and_per_kg_for_the_rest() {
        assert_eq!(feed_conversion("POULTRY_LAYER", 100.0, 60.0, 5.0), 1.67);
        assert_eq!(feed_conversion("POULTRY_BROILER", 100.0, 60.0, 40.0), 2.5);
        assert_eq!(feed_conversion("POULTRY_BROILER", 100.0, 60.0, 0.0), 0.0);
        assert_eq!(mortality_rate(10, 300), 3.33);
        assert_eq!(mortality_rate(10, 0), 0.0);
        assert_eq!(biomass_gain(0.5, 1.2345, 100), 73.45);
        assert_eq!(biomass_gain(2.0, 1.0, 100), 0.0);
    }

    #[test]
    fn weekly_trend_weighs_against_the_week_before() {
        let feed = [
            on("2026-12-15", 50.0),
            on("2026-12-20", 30.0),
            on("2026-12-22", 90.0),
        ];
        let weights = [
            on("2026-12-14", 0.5),
            on("2026-12-20", 0.9),
            on("2026-12-23", 1.5),
        ];
        let trend = weekly_fcr("POULTRY_BROILER", &feed, &[], &weights, 100);
        // The first week has no weight before it, so all of it counts as gain.
        assert_eq!(trend.len(), 2);
        assert_eq!((trend[0].label.as_str(), trend[0].feed), ("Dec 14", 80.0));
        assert_eq!((trend[0].output, trend[0].fcr), (90.0, 0.89));
        assert_eq!(
            (trend[1].week.as_str(), trend[1].output),
            ("2026-12-21", 60.0)
        );
        assert_eq!(trend[1].fcr, 1.5);

        let eggs = [on("2026-12-22", 45.0)];
        let trend = weekly_fcr("POULTRY_LAYER", &feed, &eggs, &[], 100);
        assert_eq!((trend[0].output, trend[0].fcr), (0.0, 0.0));
        assert_eq!((trend[1].output, trend[1].fcr), (45.0, 2.0));
    }

    #[test]
    fn priorities_name_the_most_urgent_of_each_kind() {
        let feed = |name: &str, hours| FeedShortfall {
            name: name.into(),
            stock_level: 12.5,
            unit: "bags".into(),
            hours_of_reserve: hours,
        };
        let flocks = [
            ("Layers".to_string(), 1.9, 1.7),
            ("Broilers".to_string(), 2.4, 1.8),
        ];
        let list = priorities(Some(("Agro Ltd", 1234.5)), &[feed("Mash", 20.4)], &flocks);
        let details: Vec<&str> = list.iter().map(|p| p.detail.as_str()).collect();
        assert_eq!(
            details,
            [
                "Debt to Agro Ltd — 1234.50 outstanding",
                "Mash below 20-hour reserve (13 bags left)",
                "Broilers FCR 2.40 (Target 1.80)",
            ]
        );
        let list = priorities(Some(("Agro Ltd", 0.0)), &[feed("Mash", 0.0)], &[]);
        assert_eq!(list.len(), 1);
        assert!(list[0].detail.starts_with("Mash below 48-hour reserve"));
    }

    #[test]
    fn trends_and_averages_ignore_empty_periods() {
        assert_eq!(profit_trend(50.0, 0.0), 100.0);
        assert_eq!(profit_trend(0.0, 0.0), 0.0);
        assert_eq!(profit_trend(150.0, 100.0), 50.0);
        assert_eq!(global_fcr(&[0.0, 1.5, 2.5]), 2.0);
        assert_eq!(global_fcr(&[0.0]), 0.0);
    }

    #[test]
    fn reminders_start_at_their_time() {
        let at = |t: &str| format!("2026-12-22T{t}:30.000Z");
        assert!(!is_past_reminder("18:00", &at("17:59")));
        assert!(is_past_reminder("18:00", &at("18:00")));
        assert!(is_past_reminder("7:05", &at("07:05")));
        assert!(!is_past_reminder("25:00", &at("23:59")));
        assert!(!is_past_reminder("soon", &at("23:59")));
    }
}
