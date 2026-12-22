//! What the settings, trash, audit log, profile, team and inbox pages read,
//! and the farm's data export.

use pl_domain::access::{Action, AuthContext, Module};
use pl_domain::alerts::{
    farm_alerts, AlertInput, DailyLogs, FarmAlert, FeedStock, HealthTask, HEALTH_LOOKAHEAD_DAYS,
};
use pl_domain::feed::{is_feed_category, is_low_stock, DEFAULT_REORDER_LEVEL};
use pl_domain::livestock::breed_display_name;
use pl_domain::money::Quantity;
use pl_domain::{time, Role};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::apply_sales::sales_settings;
use crate::batch_finance::{num, rows};
use crate::views::{egg_settings, EggSettingsView, PersonView};
use crate::Result;

// ---------------------------------------------------------------- settings

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FeedLevelSetting {
    pub id: String,
    pub item_name: String,
    pub stock_level: String,
    pub unit: String,
    pub reorder_level: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub farm_name: String,
    pub location: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub capacity: i64,
    pub country: Option<String>,
    pub is_farm_owner: bool,
    pub egg_reminder_time: String,
    pub feed_reminder_time: String,
    pub eggs: EggSettingsView,
    pub allow_batch_override: bool,
    pub allow_worker_discounts: bool,
    /// "flat", "percent" or "item".
    #[cfg_attr(feature = "ts", ts(type = "\"flat\" | \"percent\" | \"item\""))]
    pub default_discount_type: String,
    /// Live feed items, by name.
    pub feed: Vec<FeedLevelSetting>,
}

fn quantity(text: Option<String>) -> Option<Quantity> {
    text.and_then(|t| Quantity::from_db_text(&t).ok())
}

/// The daily reminder times: `(eggs, feed)`; None without a settings row.
fn reminder_times(conn: &Connection, farm: &str) -> Result<(Option<String>, Option<String>)> {
    Ok(conn
        .query_row(
            r#"SELECT "eggRecordReminderTime", "feedRecordReminderTime" FROM farm_settings WHERE "farmId" = ?1"#,
            [farm],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or_default())
}

pub fn settings(conn: &Connection, ctx: &AuthContext) -> Result<SettingsView> {
    let farm = ctx.farm_id.as_str();
    let (farm_name, location, capacity, country) = conn.query_row(
        "SELECT name, location, capacity, country FROM farms WHERE id = ?1",
        [farm],
        |r| {
            Ok((
                r.get(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get(2)?,
                r.get(3)?,
            ))
        },
    )?;
    let (eggs_at, feed_at) = reminder_times(conn, farm)?;
    let time = |t: Option<String>| {
        t.filter(|t| !t.is_empty())
            .unwrap_or_else(|| "18:00".into())
    };
    let sales = sales_settings(conn, farm)?;
    let feed = rows(
        conn,
        r#"SELECT id, "itemName", "stockLevel", unit, category, "reorderLevel" FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 0 ORDER BY "itemName", rowid"#,
        [farm],
        |r| {
            let category: Option<String> = r.get(4)?;
            if !is_feed_category(category.as_deref()) {
                return Ok(None);
            }
            Ok(Some(FeedLevelSetting {
                id: r.get(0)?,
                item_name: r.get(1)?,
                stock_level: quantity(r.get(2)?).unwrap_or(Quantity::ZERO).to_db_text(),
                unit: r.get(3)?,
                reorder_level: quantity(r.get(5)?)
                    .map_or_else(|| DEFAULT_REORDER_LEVEL.to_string(), Quantity::to_db_text),
            }))
        },
    )?;
    Ok(SettingsView {
        farm_name,
        location: location.unwrap_or_default(),
        capacity,
        country,
        is_farm_owner: ctx.is_farm_owner,
        egg_reminder_time: time(eggs_at),
        feed_reminder_time: time(feed_at),
        eggs: egg_settings(conn, farm)?,
        allow_batch_override: sales.allow_batch_override,
        allow_worker_discounts: sales.allow_worker_discounts,
        default_discount_type: sales.discount_type.as_str().into(),
        feed: feed.into_iter().flatten().collect(),
    })
}

// ---------------------------------------------------------------- trash

/// What kind of record, which decides how it is restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum TrashKind {
    Batches,
    EggProduction,
    FeedingLogs,
    Mortality,
    Expenses,
    Orders,
    Inventory,
}

/// A deleted record. The amounts are filled in where the kind has them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    pub kind: TrashKind,
    pub id: String,
    /// Flock, customer, item or description.
    pub title: Option<String>,
    /// "1000 birds", "FEED": what the list shows under the title, but for the date.
    pub details: Vec<String>,
    pub date: Option<String>,
    /// A flock's or order's status, or DEAD / SICK.
    pub status: Option<String>,
    pub amount: Option<f64>,
}

fn trash_item(kind: TrashKind, r: &Row<'_>) -> rusqlite::Result<TrashItem> {
    Ok(TrashItem {
        kind,
        id: r.get(0)?,
        title: r.get::<_, Option<String>>(1)?.filter(|t| !t.is_empty()),
        details: Vec::new(),
        date: r.get(2)?,
        status: r.get(3)?,
        amount: None,
    })
}

/// `getTrashItems`, in the order of the page's tabs. Each query starts with
/// id, title, date and status.
pub fn trash(conn: &Connection, farm: &str) -> Result<Vec<TrashItem>> {
    let mut out = rows(
        conn,
        r#"SELECT id, "batchName", "arrivalDate", status, "breedType", "initialCount" FROM batches
           WHERE "farmId" = ?1 AND is_deleted = 1 ORDER BY "updatedAt" DESC, rowid DESC"#,
        [farm],
        |r| {
            let mut t = trash_item(TrashKind::Batches, r)?;
            t.details = vec![
                breed_display_name(&r.get::<_, String>(4)?),
                format!("{} birds", r.get::<_, i64>(5)?),
            ];
            Ok(t)
        },
    )?;
    out.extend(rows(
        conn,
        r#"SELECT e.id, b."batchName", e."logDate", NULL, e."eggsCollected", e."unusableCount"
           FROM egg_production e LEFT JOIN batches b ON b.id = e."batchId"
           WHERE e."farmId" = ?1 AND e.is_deleted = 1 ORDER BY e."logDate" DESC, e.rowid DESC"#,
        [farm],
        |r| {
            let mut t = trash_item(TrashKind::EggProduction, r)?;
            t.details = vec![
                format!("{} collected", r.get::<_, i64>(4)?),
                format!("{} unusable", r.get::<_, i64>(5)?),
            ];
            Ok(t)
        },
    )?);
    out.extend(rows(
        conn,
        r#"SELECT l.id, b."batchName", l.log_date, NULL, l.amount_consumed
           FROM daily_feeding_logs l LEFT JOIN batches b ON b.id = l.batch_id
           WHERE l."farmId" = ?1 AND l.is_deleted = 1 ORDER BY l.log_date DESC, l.rowid DESC"#,
        [farm],
        |r| {
            let mut t = trash_item(TrashKind::FeedingLogs, r)?;
            let fed = quantity(r.get(4)?).unwrap_or(Quantity::ZERO);
            t.details = vec![format!("{} bags fed", fed.to_db_text())];
            Ok(t)
        },
    )?);
    out.extend(rows(
        conn,
        r#"SELECT m.id, b."batchName", m."logDate", m.type, m.count, m.reason
           FROM mortality m LEFT JOIN batches b ON b.id = m."batchId"
           WHERE m."farmId" = ?1 AND m.is_deleted = 1 ORDER BY m."logDate" DESC, m.rowid DESC"#,
        [farm],
        |r| {
            let mut t = trash_item(TrashKind::Mortality, r)?;
            let kind = t.status.clone().unwrap_or_default().to_lowercase();
            let reason: Option<String> = r.get(5)?;
            t.details = vec![
                format!("{} {kind}", r.get::<_, i64>(4)?),
                reason
                    .filter(|r| !r.is_empty())
                    .unwrap_or_else(|| "No reason".into()),
            ];
            Ok(t)
        },
    )?);
    out.extend(rows(
        conn,
        r#"SELECT id, description, expense_date, NULL, category, amount FROM expenses
           WHERE "farmId" = ?1 AND is_deleted = 1 ORDER BY expense_date DESC, rowid DESC"#,
        [farm],
        |r| {
            let mut t = trash_item(TrashKind::Expenses, r)?;
            t.details = vec![r.get(4)?];
            t.amount = Some(num(r, 5)?);
            Ok(t)
        },
    )?);
    out.extend(rows(
        conn,
        r#"SELECT o.id, c.name, o.order_date, o.status, o."totalAmount",
                  (SELECT count(*) FROM order_items i WHERE i."orderId" = o.id)
           FROM orders o LEFT JOIN customers c ON c.id = o."customerId"
           WHERE o."farmId" = ?1 AND o.is_deleted = 1 ORDER BY o.order_date DESC, o.rowid DESC"#,
        [farm],
        |r| {
            let mut t = trash_item(TrashKind::Orders, r)?;
            t.details = vec![format!("{} item(s)", r.get::<_, i64>(5)?)];
            t.amount = Some(num(r, 4)?);
            Ok(t)
        },
    )?);
    out.extend(rows(
        conn,
        r#"SELECT id, "itemName", NULL, NULL, "stockLevel", unit, category FROM inventory
           WHERE "farmId" = ?1 AND is_deleted = 1 ORDER BY "updatedAt" DESC, rowid DESC"#,
        [farm],
        |r| {
            let mut t = trash_item(TrashKind::Inventory, r)?;
            let stock = quantity(r.get(4)?).unwrap_or(Quantity::ZERO);
            let category: Option<String> = r.get(6)?;
            t.details = vec![
                format!("{} {}", stock.to_db_text(), r.get::<_, String>(5)?),
                category
                    .filter(|c| !c.is_empty())
                    .unwrap_or_else(|| "General".into()),
            ];
            Ok(t)
        },
    )?);
    Ok(out)
}

// ---------------------------------------------------------------- audit log

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EditLogView {
    pub id: String,
    pub created_at: String,
    pub user: Option<PersonView>,
    pub table_name: String,
    pub attribute_name: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DeletedField {
    pub name: String,
    /// None when it was empty.
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DeleteLogView {
    pub id: String,
    pub deleted_at: String,
    pub user: Option<PersonView>,
    pub table_name: String,
    pub reason: Option<String>,
    /// The record as it was.
    pub fields: Vec<DeletedField>,
    /// Set when the record is still in the trash and can be restored.
    pub restore: Option<TrashKind>,
    pub record_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AuditView {
    pub edits: Vec<EditLogView>,
    pub deletions: Vec<DeleteLogView>,
}

fn person(r: &Row<'_>, at: usize) -> rusqlite::Result<Option<PersonView>> {
    let role: Option<String> = r.get(at + 2)?;
    Ok(match role {
        Some(role) => Some(PersonView::new(r.get(at)?, r.get(at + 1)?, role)),
        None => None,
    })
}

/// The deleted record's fields. The app keeps it as JSON; database triggers
/// wrote older ones as a header line and a value line split by `|`.
fn deleted_fields(data: &str) -> Vec<DeletedField> {
    let empty = |v: String| Some(v).filter(|v| !v.is_empty() && v != "NULL");
    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(data) {
        return map
            .into_iter()
            .map(|(name, value)| DeletedField {
                name,
                value: match value {
                    Value::Null => None,
                    Value::String(s) => empty(s),
                    other => Some(other.to_string()),
                },
            })
            .collect();
    }
    let mut lines = data.lines();
    let (names, values) = (lines.next().unwrap_or(""), lines.next().unwrap_or(""));
    let mut values = values.split('|');
    names
        .split('|')
        .map(|name| DeletedField {
            name: name.trim().trim_matches('"').into(),
            value: empty(
                values
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('\'')
                    .replace("''", "'"),
            ),
        })
        .collect()
}

/// The 100 newest edits and deletions; only for owners and managers.
pub fn audit(conn: &Connection, farm: &str) -> Result<AuditView> {
    let edits = rows(
        conn,
        "SELECT a.id, a.created_at, a.table_name, a.attribute_name, a.old_value, a.new_value,
                u.firstname, u.surname, u.role
         FROM audit_logs a LEFT JOIN users u ON u.id = a.user_id
         WHERE a.farm_id = ?1 ORDER BY a.created_at DESC, a.rowid DESC LIMIT 100",
        [farm],
        |r| {
            Ok(EditLogView {
                id: r.get(0)?,
                created_at: r.get(1)?,
                table_name: r.get(2)?,
                attribute_name: r.get(3)?,
                old_value: r.get(4)?,
                new_value: r.get(5)?,
                user: person(r, 6)?,
            })
        },
    )?;
    let mut deletions = rows(
        conn,
        "SELECT d.id, d.deleted_at, d.table_name, d.reason, d.deleted_data_csv,
                u.firstname, u.surname, u.role
         FROM delete_logs d LEFT JOIN users u ON u.id = d.user_id
         WHERE d.farm_id = ?1 ORDER BY d.deleted_at DESC, d.rowid DESC LIMIT 100",
        [farm],
        |r| {
            let fields = deleted_fields(&r.get::<_, String>(4)?);
            Ok(DeleteLogView {
                id: r.get(0)?,
                deleted_at: r.get(1)?,
                table_name: r.get(2)?,
                reason: r.get(3)?,
                record_id: fields
                    .iter()
                    .find(|f| f.name == "id")
                    .and_then(|f| f.value.clone()),
                fields,
                restore: None,
                user: person(r, 5)?,
            })
        },
    )?;
    // The same record deleted twice with the same data shows once.
    let mut seen = Vec::<(String, Vec<DeletedField>)>::new();
    deletions.retain(|d| {
        let key = (d.table_name.clone(), d.fields.clone());
        let new = !seen.contains(&key);
        if new {
            seen.push(key);
        }
        new
    });
    let trashed = trash(conn, farm)?;
    for d in &mut deletions {
        let kind = match d.table_name.as_str() {
            "livestock" | "batches" => TrashKind::Batches,
            "egg_production" => TrashKind::EggProduction,
            "feeding_logs" | "daily_feeding_logs" => TrashKind::FeedingLogs,
            "expenses" => TrashKind::Expenses,
            "inventory" => TrashKind::Inventory,
            _ => continue,
        };
        let in_trash = |t: &TrashItem| t.kind == kind && Some(&t.id) == d.record_id.as_ref();
        d.restore = trashed.iter().any(in_trash).then_some(kind);
    }
    Ok(AuditView { edits, deletions })
}

// ---------------------------------------------------------------- profile and team

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    pub firstname: String,
    pub middle_name: String,
    pub surname: String,
    pub email: Option<String>,
    pub role: String,
    pub member_since: String,
    pub farm_name: String,
    pub farm_location: Option<String>,
    pub is_farm_owner: bool,
}

pub fn profile(conn: &Connection, ctx: &AuthContext) -> Result<ProfileView> {
    let text = |t: Option<String>| t.unwrap_or_default();
    Ok(conn.query_row(
        "SELECT u.firstname, u.middle_name, u.surname, u.email, u.created_at, f.name, f.location
         FROM users u, farms f WHERE u.id = ?1 AND f.id = ?2",
        [&ctx.user_id, &ctx.farm_id],
        |r| {
            Ok(ProfileView {
                firstname: text(r.get(0)?),
                middle_name: text(r.get(1)?),
                surname: text(r.get(2)?),
                email: r.get(3)?,
                role: ctx.role.to_string(),
                member_since: r.get(4)?,
                farm_name: r.get(5)?,
                farm_location: r.get::<_, Option<String>>(6)?.filter(|l| !l.is_empty()),
                is_farm_owner: ctx.is_farm_owner,
            })
        },
    )?)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TeamMemberView {
    pub user_id: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub role: String,
    pub paused: bool,
}

/// The owner, then the members this computer knows.
pub fn team(conn: &Connection, farm: &str) -> Result<Vec<TeamMemberView>> {
    rows(
        conn,
        r#"SELECT u.id, trim(COALESCE(u.firstname, '') || ' ' || COALESCE(u.surname, '')), u.email,
                  u.phone_number, 'OWNER', 0, 0 AS place
           FROM farms f JOIN users u ON u.id = f."userId" WHERE f.id = ?1
           UNION ALL
           SELECT u.id, trim(COALESCE(u.firstname, '') || ' ' || COALESCE(u.surname, '')), u.email,
                  u.phone_number, m.role, m.access_paused_at IS NOT NULL, m.rowid
           FROM farm_members m JOIN users u ON u.id = m."userId" JOIN farms f ON f.id = m."farmId"
           WHERE m."farmId" = ?1 AND m."userId" <> f."userId"
           ORDER BY place"#,
        [farm],
        |r| {
            Ok(TeamMemberView {
                user_id: r.get(0)?,
                name: r.get(1)?,
                email: r.get(2)?,
                phone: r.get(3)?,
                role: r.get(4)?,
                paused: r.get(5)?,
            })
        },
    )
}

// ---------------------------------------------------------------- alerts

/// Today's logs against the reminder times (`daily-reminders`).
pub fn daily_logs(conn: &Connection, farm: &str, now: &str) -> Result<DailyLogs> {
    let today = time::day_start(now);
    let (egg_time, feed_time) = reminder_times(conn, farm)?;
    let count = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> Result<i64> {
        Ok(conn.query_row(sql, args, |r| r.get(0))?)
    };
    Ok(DailyLogs {
        egg_time,
        feed_time,
        eggs_logged: count(
            r#"SELECT COALESCE(SUM("eggsCollected"), 0) FROM egg_production WHERE "farmId" = ?1 AND "logDate" >= ?2"#,
            params![farm, today],
        )? > 0,
        feed_logged: count(
            r#"SELECT count(*) FROM daily_feeding_logs WHERE "farmId" = ?1 AND log_date >= ?2 AND is_deleted = 0"#,
            params![farm, today],
        )? > 0,
        layer_flocks: count(
            r#"SELECT count(*) FROM batches WHERE "farmId" = ?1 AND status = 'active' AND type = 'POULTRY_LAYER'"#,
            params![farm],
        )?,
    })
}

fn health_tasks(conn: &Connection, farm: &str, now: &str, sql: &str) -> Result<Vec<HealthTask>> {
    let due_by = time::add_days(&time::day_start(now), HEALTH_LOOKAHEAD_DAYS + 1);
    rows(conn, sql, params![farm, due_by], |r| {
        let (batch, local, id): (Option<String>, Option<i64>, String) =
            (r.get(3)?, r.get(4)?, r.get(5)?);
        Ok(HealthTask {
            id: r.get(0)?,
            name: r.get(1)?,
            scheduled_date: r.get(2)?,
            batch_name: match (batch.filter(|b| !b.is_empty()), local) {
                (Some(name), _) => name,
                (None, Some(n)) => format!("Batch {n}"),
                (None, None) => id,
            },
        })
    })
}

/// The inbox's notifications.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct InboxView {
    pub alerts: Vec<FarmAlert>,
}

/// `getFarmAlerts`: only what this person may act on.
pub fn alerts(conn: &Connection, ctx: &AuthContext, now: &str) -> Result<InboxView> {
    let farm = ctx.farm_id.as_str();
    let mut input = AlertInput {
        can_log_eggs: ctx.can(Module::Eggs, Action::Edit),
        can_log_feed: ctx.can(Module::Feeding, Action::Edit),
        logs: daily_logs(conn, farm, now)?,
        ..Default::default()
    };
    if ctx.can(Module::Health, Action::View) {
        input.vaccinations = health_tasks(
            conn,
            farm,
            now,
            r#"SELECT s.id, s."vaccineName", s."scheduledDate", b."batchName", b.local_batch_id, s."batchId"
               FROM vaccination_schedules s LEFT JOIN batches b ON b.id = s."batchId"
               WHERE s."farmId" = ?1 AND s.status = 'PENDING' AND s."scheduledDate" < ?2
               ORDER BY s."scheduledDate", s.rowid LIMIT 20"#,
        )?;
        input.medications = health_tasks(
            conn,
            farm,
            now,
            r#"SELECT s.id, s."medicationName", s."scheduledDate", b."batchName", b.local_batch_id, s."batchId"
               FROM medication_schedules s LEFT JOIN batches b ON b.id = s."batchId"
               WHERE s."farmId" = ?1 AND s.status = 'PENDING' AND s."scheduledDate" < ?2
               ORDER BY s."scheduledDate", s.rowid LIMIT 20"#,
        )?;
    }
    if ctx.can(Module::Inventory, Action::View) {
        input.feed = rows(
            conn,
            r#"SELECT id, "itemName", "stockLevel", unit, category, "reorderLevel" FROM inventory
               WHERE "farmId" = ?1 AND is_deleted = 0 ORDER BY rowid"#,
            [farm],
            |r| {
                let category: Option<String> = r.get(4)?;
                let stock = quantity(r.get(2)?).unwrap_or(Quantity::ZERO);
                Ok(is_feed_category(category.as_deref()).then_some(FeedStock {
                    id: r.get(0)?,
                    item_name: r.get(1)?,
                    stock: num(r, 2)?,
                    unit: r.get(3)?,
                    is_low: is_low_stock(stock, quantity(r.get(5)?)),
                }))
            },
        )?
        .into_iter()
        .flatten()
        .collect();
    }
    Ok(InboxView {
        alerts: farm_alerts(&input, now),
    })
}

/// The daily reminders to pop up now: due, for things this person logs, and
/// not shown yet today. Marks them as shown, so each appears once a day.
pub fn take_due_reminders(
    conn: &Connection,
    ctx: &AuthContext,
    now: &str,
) -> Result<Vec<(String, String)>> {
    let logs = daily_logs(conn, &ctx.farm_id, now)?;
    let due = [
        (
            "reminder_shown:eggs",
            "Eggs not logged today",
            ctx.can(Module::Eggs, Action::Edit)
                .then(|| logs.egg_reminder(now))
                .flatten(),
        ),
        (
            "reminder_shown:feed",
            "Feeding not logged today",
            ctx.can(Module::Feeding, Action::Edit)
                .then(|| logs.feed_reminder(now))
                .flatten(),
        ),
    ];
    let mut out = Vec::new();
    for (key, title, message) in due {
        let Some(message) = message else { continue };
        let changed = conn.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value WHERE value <> excluded.value",
            [key, time::day_key(now)],
        )?;
        if changed > 0 {
            out.push((title.to_owned(), message));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- export

/// The farm's tables and the column that ties their rows to a farm. Nothing
/// here holds a password or key; the sync queue is left out.
const EXPORT_TABLES: [(&str, &str); 27] = [
    ("farm_settings", "farmId"),
    ("sales_settings", "farm_id"),
    ("farm_members", "farmId"),
    ("user_permissions", "farm_id"),
    ("houses", "farmId"),
    ("batches", "farmId"),
    ("egg_categories", "farmId"),
    ("egg_production", "farmId"),
    ("daily_feeding_logs", "farmId"),
    ("feed_formulations", "farmId"),
    ("inventory", "farmId"),
    ("mortality", "farmId"),
    ("isolation_rooms", "farmId"),
    ("medication_schedules", "farmId"),
    ("vaccination_schedules", "farmId"),
    ("weight_records", "farmId"),
    ("customers", "farmId"),
    ("suppliers", "farmId"),
    ("orders", "farmId"),
    ("order_item_batch_allocations", "farm_id"),
    ("expenses", "farmId"),
    ("expense_allocations", "farm_id"),
    ("financial_transactions", "farm_id"),
    ("audit_logs", "farm_id"),
    ("delete_logs", "farm_id"),
    ("feed_formulation_ingredients", ""),
    ("order_items", ""),
];

fn json_rows(conn: &Connection, sql: &str, id: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().map(String::from).collect();
    let list = stmt
        .query_map([id], |r| {
            let mut row = Map::new();
            for (i, name) in names.iter().enumerate() {
                use rusqlite::types::ValueRef;
                let value = match r.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(n) => json!(n),
                    ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    ValueRef::Blob(_) => Value::Null,
                };
                row.insert(name.clone(), value);
            }
            Ok(Value::Object(row))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(list)
}

/// `/api/account/export`: the person's account, and every farm record for the
/// farm's owner. Table and column names are the database's.
pub fn export(conn: &Connection, ctx: &AuthContext, now: &str) -> Result<Value> {
    let user = json_rows(
        conn,
        "SELECT id, firstname, middle_name, surname, name, email, phone_number, role, created_at, updated_at
         FROM users WHERE id = ?1",
        &ctx.user_id,
    )?;
    let farm = if ctx.is_farm_owner {
        let mut farm = Map::new();
        farm.insert(
            "farm".into(),
            json!(json_rows(conn, "SELECT * FROM farms WHERE id = ?1", &ctx.farm_id)?.first()),
        );
        for (table, column) in EXPORT_TABLES {
            let sql = match table {
                "feed_formulation_ingredients" => r#"SELECT i.* FROM feed_formulation_ingredients i
                       JOIN feed_formulations f ON f.id = i."formulationId" WHERE f."farmId" = ?1"#
                    .to_owned(),
                "order_items" => r#"SELECT i.* FROM order_items i
                       JOIN orders o ON o.id = i."orderId" WHERE o."farmId" = ?1"#
                    .to_owned(),
                _ => format!(r#"SELECT * FROM {table} WHERE "{column}" = ?1 ORDER BY rowid"#),
            };
            farm.insert(table.into(), json!(json_rows(conn, &sql, &ctx.farm_id)?));
        }
        Value::Object(farm)
    } else {
        Value::Null
    };
    Ok(json!({
        "exportedAt": now,
        "service": "Poultry Ledger",
        "account": { "user": user.first() },
        "farm": farm,
    }))
}

/// Owners and managers: the audit log and trash pages.
pub fn can_open_audit(ctx: &AuthContext) -> bool {
    matches!(ctx.role, Role::Owner | Role::Manager)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleted_records_read_from_json_and_from_the_old_two_line_form() {
        let field = |name: &str, value: Option<&str>| DeletedField {
            name: name.into(),
            value: value.map(Into::into),
        };
        assert_eq!(
            deleted_fields(r#"{"id":"b1","count":5,"note":null,"tag":""}"#),
            [
                field("count", Some("5")),
                field("id", Some("b1")),
                field("note", None),
                field("tag", None)
            ]
        );
        assert_eq!(
            deleted_fields("\"id\"|note|house_id\n'b1'|'Ama''s'|NULL"),
            [
                field("id", Some("b1")),
                field("note", Some("Ama's")),
                field("house_id", None)
            ]
        );
    }
}
