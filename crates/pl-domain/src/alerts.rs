//! Port of `lib/notifications/farm-alerts.ts` and the reminder rules of
//! `lib/reminders/farm-reminders.ts`: what on the farm needs someone to act.
//! Days are UTC, as on the web's server.

use serde::Serialize;

use crate::livestock::group_thousands;
use crate::performance::is_past_reminder;
use crate::time;

/// How far ahead a pending vaccination or medication counts as due.
pub const HEALTH_LOOKAHEAD_DAYS: i64 = 3;
pub const DEFAULT_REMINDER: &str = "18:00";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AlertKind {
    Eggs,
    Feed,
    Vaccine,
    Medication,
    LowFeed,
}

/// Most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Urgent,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FarmAlert {
    pub id: String,
    pub kind: AlertKind,
    pub title: String,
    pub message: String,
    pub severity: Severity,
}

/// What today's logs and settings say about the daily reminders.
#[derive(Debug, Clone, Default)]
pub struct DailyLogs {
    /// "18:00"; None means the default.
    pub egg_time: Option<String>,
    pub feed_time: Option<String>,
    pub eggs_logged: bool,
    pub feed_logged: bool,
    pub layer_flocks: i64,
}

impl DailyLogs {
    fn message(what: &str, time: &str) -> String {
        format!("No {what} record logged today (reminder: {time})")
    }

    /// "No egg record logged today…" once the reminder time has passed.
    pub fn egg_reminder(&self, now: &str) -> Option<String> {
        let time = self.egg_time.as_deref().unwrap_or(DEFAULT_REMINDER);
        (self.layer_flocks > 0 && !self.eggs_logged && is_past_reminder(time, now))
            .then(|| Self::message("egg", time))
    }

    pub fn feed_reminder(&self, now: &str) -> Option<String> {
        let time = self.feed_time.as_deref().unwrap_or(DEFAULT_REMINDER);
        (!self.feed_logged && is_past_reminder(time, now)).then(|| Self::message("feeding", time))
    }
}

/// A pending vaccination or medication.
#[derive(Debug, Clone)]
pub struct HealthTask {
    pub id: String,
    pub name: String,
    pub batch_name: String,
    pub scheduled_date: String,
}

#[derive(Debug, Clone)]
pub struct FeedStock {
    pub id: String,
    pub item_name: String,
    pub stock: f64,
    pub unit: String,
    pub is_low: bool,
}

/// Only what the person may act on; leave a list empty or a flag off otherwise.
#[derive(Debug, Clone, Default)]
pub struct AlertInput {
    pub can_log_eggs: bool,
    pub can_log_feed: bool,
    pub logs: DailyLogs,
    pub vaccinations: Vec<HealthTask>,
    pub medications: Vec<HealthTask>,
    pub feed: Vec<FeedStock>,
}

/// "is due tomorrow", and whether it is overdue.
fn describe_due(scheduled: &str, now: &str) -> (String, bool) {
    match time::whole_days(&time::day_start(now), &time::day_start(scheduled)) {
        -1 => ("was due yesterday".into(), true),
        d if d < 0 => (format!("was due {} days ago", -d), true),
        0 => ("is due today".into(), false),
        1 => ("is due tomorrow".into(), false),
        d => (format!("is due in {d} days"), false),
    }
}

/// `toLocaleString('en-GB')`: "1,234.5", at most three decimals.
fn grouped(v: f64) -> String {
    let text = format!("{:.3}", v.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let part = part.trim_end_matches('0');
    let whole = group_thousands(whole.parse().unwrap_or(0));
    let sign = if v < 0.0 { "-" } else { "" };
    if part.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{part}")
    }
}

/// `buildFarmAlerts`, most urgent first.
pub fn farm_alerts(input: &AlertInput, now: &str) -> Vec<FarmAlert> {
    let mut out = Vec::new();
    let mut remind = |id: &str, kind, title: &str, message: Option<String>| {
        out.extend(message.map(|message| FarmAlert {
            id: format!("reminder:{id}"),
            kind,
            title: title.into(),
            message,
            severity: Severity::Warning,
        }));
    };
    if input.can_log_eggs {
        let due = input.logs.egg_reminder(now);
        remind("eggs", AlertKind::Eggs, "Eggs not logged today", due);
    }
    if input.can_log_feed {
        let due = input.logs.feed_reminder(now);
        remind("feed", AlertKind::Feed, "Feeding not logged today", due);
    }
    for (tasks, kind, key, label) in [
        (
            &input.vaccinations,
            AlertKind::Vaccine,
            "vaccine",
            "Vaccination",
        ),
        (
            &input.medications,
            AlertKind::Medication,
            "medication",
            "Medication",
        ),
    ] {
        for task in tasks {
            let (when, overdue) = describe_due(&task.scheduled_date, now);
            out.push(FarmAlert {
                id: format!("{key}:{}", task.id),
                kind,
                title: format!("{label} {}", if overdue { "overdue" } else { "due" }),
                message: format!("{} for {} {when}.", task.name, task.batch_name),
                severity: if overdue {
                    Severity::Urgent
                } else {
                    Severity::Warning
                },
            });
        }
    }
    for item in input.feed.iter().filter(|i| i.is_low) {
        let empty = item.stock <= 0.0;
        let unit = if item.unit.is_empty() {
            "units"
        } else {
            &item.unit
        };
        out.push(FarmAlert {
            id: format!("low-feed:{}", item.id),
            kind: AlertKind::LowFeed,
            title: if empty {
                "Feed out of stock"
            } else {
                "Feed running low"
            }
            .into(),
            message: format!("{}: {} {unit} left.", item.item_name, grouped(item.stock)),
            severity: if empty {
                Severity::Urgent
            } else {
                Severity::Info
            },
        });
    }
    out.sort_by_key(|a| a.severity);
    out
}

/// The tests of `farm-alerts.test.ts`.
#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-11-07T19:00:00.000Z";

    fn all_logged() -> AlertInput {
        AlertInput {
            can_log_eggs: true,
            can_log_feed: true,
            logs: DailyLogs {
                egg_time: Some("18:00".into()),
                feed_time: Some("18:00".into()),
                eggs_logged: true,
                feed_logged: true,
                layer_flocks: 1,
            },
            ..Default::default()
        }
    }

    fn task(id: &str, name: &str, day: &str) -> HealthTask {
        HealthTask {
            id: id.into(),
            name: name.into(),
            batch_name: "Layers A".into(),
            scheduled_date: format!("{day}T00:00:00.000Z"),
        }
    }

    fn kinds(input: &AlertInput) -> Vec<AlertKind> {
        farm_alerts(input, NOW).iter().map(|a| a.kind).collect()
    }

    #[test]
    fn nothing_when_the_day_is_logged_and_nothing_is_due() {
        assert!(farm_alerts(&all_logged(), NOW).is_empty());
    }

    #[test]
    fn reminds_about_missing_logs_only_people_who_can_log_them() {
        let mut input = all_logged();
        input.logs.eggs_logged = false;
        input.logs.feed_logged = false;
        assert_eq!(kinds(&input), [AlertKind::Eggs, AlertKind::Feed]);
        input.can_log_eggs = false;
        assert_eq!(kinds(&input), [AlertKind::Feed]);
        // Not yet time, and no layers to collect from.
        input.can_log_eggs = true;
        assert!(farm_alerts(&input, "2026-11-07T17:59:00.000Z").is_empty());
        input.logs.layer_flocks = 0;
        assert_eq!(kinds(&input), [AlertKind::Feed]);
    }

    #[test]
    fn past_health_tasks_are_overdue_and_come_first() {
        let mut input = all_logged();
        input.logs.feed_logged = false;
        input.vaccinations = vec![task("v1", "Gumboro", "2026-11-09")];
        input.medications = vec![task("m1", "Amprolium", "2026-11-05")];
        let alerts = farm_alerts(&input, NOW);
        assert_eq!(alerts[0].title, "Medication overdue");
        assert_eq!(alerts[0].severity, Severity::Urgent);
        assert_eq!(
            alerts[0].message,
            "Amprolium for Layers A was due 2 days ago."
        );
        assert_eq!(alerts[2].message, "Gumboro for Layers A is due in 2 days.");
        let when = |day: &str| describe_due(&format!("{day}T23:00:00.000Z"), NOW).0;
        assert_eq!(when("2026-11-06"), "was due yesterday");
        assert_eq!(when("2026-11-07"), "is due today");
        assert_eq!(when("2026-11-08"), "is due tomorrow");
    }

    #[test]
    fn flags_feed_under_its_reorder_level() {
        let item = |id: &str, name: &str, stock, is_low| FeedStock {
            id: id.into(),
            item_name: name.into(),
            stock,
            unit: "kg".into(),
            is_low,
        };
        let mut input = all_logged();
        input.feed = vec![
            item("f1", "Layer mash", 1240.5, true),
            item("f2", "Grower", 0.0, true),
            item("f3", "Starter", 900.0, false),
        ];
        let alerts = farm_alerts(&input, NOW);
        let seen: Vec<_> = alerts
            .iter()
            .map(|a| (a.id.as_str(), a.title.as_str(), a.message.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("low-feed:f2", "Feed out of stock", "Grower: 0 kg left."),
                (
                    "low-feed:f1",
                    "Feed running low",
                    "Layer mash: 1,240.5 kg left."
                ),
            ]
        );
    }
}
