//! Read models the screens show. Labels are worked out here, from the same
//! rules as the web, so the UI only renders.

use pl_domain::flock::head_count;
use pl_domain::livestock::{breed_display_name, format_livestock_type, status_label};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::Result;

/// One house card (`getHouses`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HouseView {
    pub id: String,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub capacity: i64,
    pub current_temperature: Option<String>,
    pub current_humidity: Option<String>,
}

/// One unit in the Livestock register (`getAllBatches`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FlockView {
    pub id: String,
    pub batch_name: String,
    pub house_id: String,
    pub house_name: Option<String>,
    /// `LivestockType` value, e.g. `POULTRY_BROILER`.
    #[serde(rename = "type")]
    pub kind: String,
    pub type_label: String,
    pub breed_type: String,
    pub breed_label: String,
    pub status: String,
    pub status_label: String,
    pub is_active: bool,
    /// UTC timestamp of arrival.
    pub arrival_date: String,
    pub growth_target_override: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub initial_count: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current_count: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub isolation_count: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub alive: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub dead: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub start: i64,
    pub recorded_by: Option<PersonView>,
}

/// `WorkerStamp`: who entered a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PersonView {
    pub initials: String,
    pub full_name: String,
    pub role: String,
}

impl PersonView {
    pub(crate) fn new(first: Option<String>, last: Option<String>, role: String) -> Self {
        let f = first.unwrap_or_default();
        let l = last.unwrap_or_default();
        let initials: String = f
            .chars()
            .take(1)
            .chain(l.chars().take(1))
            .collect::<String>()
            .to_uppercase();
        let full = format!("{f} {l}").trim().to_owned();
        Self {
            initials: if initials.is_empty() {
                "?".into()
            } else {
                initials
            },
            full_name: if full.is_empty() {
                "System".into()
            } else {
                full
            },
            role,
        }
    }
}

/// The farm's houses. The web query has no ORDER BY; creation order is the
/// closest stable match.
pub fn houses(conn: &Connection, farm_id: &str) -> Result<Vec<HouseView>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, name, capacity, "currentTemperature", "currentHumidity"
           FROM houses WHERE "farmId" = ?1 ORDER BY "createdAt", rowid"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok(HouseView {
            id: r.get(0)?,
            name: r.get(1)?,
            capacity: r.get(2)?,
            current_temperature: r.get(3)?,
            current_humidity: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

pub(crate) const FLOCK_SELECT: &str = r#"
    SELECT b.id, b."batchName", b."houseId", h.name, b.type, b."breedType", b.status,
           b."arrivalDate", b."growthTargetOverride", b."initialCount", b."currentCount",
           b."isolationCount", u.firstname, u.surname, u.role
    FROM batches b
    LEFT JOIN houses h ON h.id = b."houseId"
    LEFT JOIN users u ON u.id = b."userId"
"#;

pub(crate) fn flock_row(r: &Row<'_>) -> rusqlite::Result<FlockView> {
    let kind: String = r.get(4)?;
    let breed: String = r.get(5)?;
    let status: String = r.get(6)?;
    let initial: i64 = r.get(9)?;
    let current: i64 = r.get(10)?;
    let isolated: i64 = r.get(11)?;
    let hc = head_count(current, initial, isolated);
    let role: Option<String> = r.get(14)?;
    Ok(FlockView {
        id: r.get(0)?,
        batch_name: r.get(1)?,
        house_id: r.get(2)?,
        house_name: r.get(3)?,
        type_label: format_livestock_type(&kind),
        kind,
        breed_label: breed_display_name(&breed),
        breed_type: breed,
        status_label: status_label(&status),
        is_active: status.to_lowercase() == "active",
        status,
        arrival_date: r.get(7)?,
        growth_target_override: r.get(8)?,
        initial_count: initial,
        current_count: current,
        isolation_count: isolated,
        alive: hc.alive,
        dead: hc.dead,
        start: hc.start,
        recorded_by: role
            .map(|role| PersonView::new(r.get(12).ok().flatten(), r.get(13).ok().flatten(), role)),
    })
}

/// Units not deleted, newest arrival first (`getAllBatches`).
pub fn flocks(conn: &Connection, farm_id: &str) -> Result<Vec<FlockView>> {
    let sql = format!(
        r#"{FLOCK_SELECT} WHERE b."farmId" = ?1 AND b.is_deleted = 0 ORDER BY b."arrivalDate" DESC, b.rowid DESC"#
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![farm_id], flock_row)?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// A unit's current and isolated head counts, for form checks.
pub fn counts(conn: &Connection, farm_id: &str, batch_id: &str) -> Result<Option<(i64, i64)>> {
    Ok(conn
        .query_row(
            r#"SELECT "currentCount", "isolationCount" FROM batches WHERE id = ?1 AND "farmId" = ?2"#,
            params![batch_id, farm_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// One isolation room (`getIsolationRooms`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct IsolationRoomView {
    pub id: String,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub capacity: i64,
}

pub fn isolation_rooms(conn: &Connection, farm_id: &str) -> Result<Vec<IsolationRoomView>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, name, capacity FROM isolation_rooms
           WHERE "farmId" = ?1 ORDER BY "createdAt", rowid"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok(IsolationRoomView {
            id: r.get(0)?,
            name: r.get(1)?,
            capacity: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// One row of the historical mortality record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MortalityLogView {
    pub id: String,
    pub batch_id: String,
    pub batch_name: String,
    pub type_label: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub count: i64,
    pub log_date: String,
    pub category: Option<String>,
    pub sub_category: Option<String>,
    pub reason: Option<String>,
}

/// The 50 latest deaths, newest first (`getAllMortalityLogs`). Like the web
/// query it does not filter deleted rows: nothing deletes them yet.
pub fn mortality_logs(conn: &Connection, farm_id: &str) -> Result<Vec<MortalityLogView>> {
    let mut stmt = conn.prepare(
        r#"SELECT m.id, m."batchId", b."batchName", b.type, m.count, m."logDate",
                  m.category, m.sub_category, m.reason
           FROM mortality m JOIN batches b ON b.id = m."batchId"
           WHERE m."farmId" = ?1 AND m.type = 'DEAD'
           ORDER BY m."logDate" DESC, m.rowid DESC LIMIT 50"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok(MortalityLogView {
            id: r.get(0)?,
            batch_id: r.get(1)?,
            batch_name: r.get(2)?,
            type_label: format_livestock_type(&r.get::<_, String>(3)?),
            count: r.get(4)?,
            log_date: r.get(5)?,
            category: r.get(6)?,
            sub_category: r.get(7)?,
            reason: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// How the farm counts eggs (`farm_settings`; the web's defaults without a row).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EggSettingsView {
    #[cfg_attr(feature = "ts", ts(type = "\"crate\" | \"individual\""))]
    pub default_egg_unit: String,
    pub allow_egg_unit_change: bool,
    #[cfg_attr(feature = "ts", ts(type = "\"sorted\" | \"unsorted\""))]
    pub default_egg_sort_mode: String,
    pub allow_egg_sort_mode_change: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub eggs_per_crate: i64,
}

pub fn egg_settings(conn: &Connection, farm_id: &str) -> Result<EggSettingsView> {
    let row = conn
        .query_row(
            r#"SELECT "eggsPerCrate", default_egg_unit, allow_egg_unit_change,
                      default_egg_sort_mode, allow_egg_sort_mode_change
               FROM farm_settings WHERE "farmId" = ?1"#,
            [farm_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()?;
    let (epc, unit, unit_change, sort, sort_change) = row.unwrap_or((
        pl_domain::eggs::DEFAULT_EGGS_PER_CRATE,
        String::new(),
        false,
        String::new(),
        false,
    ));
    Ok(EggSettingsView {
        default_egg_unit: if unit == "individual" {
            "individual"
        } else {
            "crate"
        }
        .into(),
        allow_egg_unit_change: unit_change,
        default_egg_sort_mode: if sort == "sorted" {
            "sorted"
        } else {
            "unsorted"
        }
        .into(),
        allow_egg_sort_mode_change: sort_change,
        eggs_per_crate: epc,
    })
}

/// One egg collection in "Egg stock and history".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EggLogView {
    pub id: String,
    pub batch_id: String,
    pub batch_name: Option<String>,
    pub log_date: String,
    /// Every egg laid: good + unusable.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub eggs_collected: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub eggs_remaining: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub unusable_count: i64,
    pub crates_collected: Option<String>,
    pub quality_grade: Option<String>,
    pub is_sorted: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub small_count: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub medium_count: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub large_count: i64,
}

/// The 50 latest collections, newest first (`getAllEggProduction`). Unlike
/// the web query, deleted ones are left out (see PROGRESS.md).
pub fn egg_logs(conn: &Connection, farm_id: &str) -> Result<Vec<EggLogView>> {
    let mut stmt = conn.prepare(
        r#"SELECT e.id, e."batchId", b."batchName", e."logDate", e."eggsCollected",
                  e."eggsRemaining", e."unusableCount", e."cratesCollected", e."qualityGrade",
                  e."isSorted", e."smallCount", e."mediumCount", e."largeCount"
           FROM egg_production e LEFT JOIN batches b ON b.id = e."batchId"
           WHERE e."farmId" = ?1 AND e.is_deleted = 0
           ORDER BY e."logDate" DESC, e.rowid DESC LIMIT 50"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok(EggLogView {
            id: r.get(0)?,
            batch_id: r.get(1)?,
            batch_name: r.get(2)?,
            log_date: r.get(3)?,
            eggs_collected: r.get(4)?,
            eggs_remaining: r.get(5)?,
            unusable_count: r.get(6)?,
            crates_collected: r.get(7)?,
            quality_grade: r.get(8)?,
            is_sorted: r.get(9)?,
            small_count: r.get(10)?,
            medium_count: r.get(11)?,
            large_count: r.get(12)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// A stock item with stock left (`loadFeedDynamicData`'s inventory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StockItemView {
    pub id: String,
    pub item_name: String,
    /// Exact decimal as text, e.g. "12.5".
    pub stock_level: String,
    pub unit: String,
    pub category: Option<String>,
    pub egg_category_id: Option<String>,
    /// `isFeedCategory(category)`.
    pub is_feed: bool,
    /// `isLowStock(item)`.
    pub is_low_stock: bool,
}

/// Items not deleted with stock above zero, by name (the feed page's inventory).
pub fn stock_items(conn: &Connection, farm_id: &str) -> Result<Vec<StockItemView>> {
    use pl_domain::feed::{is_feed_category, is_low_stock};
    use pl_domain::money::Quantity;
    let mut stmt = conn.prepare(
        r#"SELECT id, "itemName", "stockLevel", unit, category, "eggCategoryId", "reorderLevel"
           FROM inventory WHERE "farmId" = ?1 AND is_deleted = 0
           ORDER BY "itemName" ASC, rowid ASC"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        let level: String = r.get(2)?;
        let reorder: Option<String> = r.get(6)?;
        let category: Option<String> = r.get(4)?;
        let stock = Quantity::from_db_text(&level).unwrap_or(Quantity::ZERO);
        let reorder = reorder.and_then(|t| Quantity::from_db_text(&t).ok());
        Ok(StockItemView {
            id: r.get(0)?,
            item_name: r.get(1)?,
            stock_level: stock.to_db_text(),
            unit: r.get(3)?,
            is_feed: is_feed_category(category.as_deref()),
            category,
            egg_category_id: r.get(5)?,
            is_low_stock: is_low_stock(stock, reorder),
        })
    })?;
    let items: Vec<StockItemView> = rows.collect::<std::result::Result<_, _>>()?;
    Ok(items
        .into_iter()
        .filter(|i| Quantity::from_db_text(&i.stock_level).is_ok_and(|q| q > Quantity::ZERO))
        .collect())
}

/// One ingredient line of a feed mix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct IngredientView {
    pub id: String,
    pub item_name: String,
    pub quantity: String,
}

/// A feed mix (`FeedFormulation` with its ingredients).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FormulationView {
    pub id: String,
    pub name: String,
    /// `FeedType` value, e.g. `STARTER`.
    #[serde(rename = "type")]
    pub kind: String,
    pub stock_level: String,
    pub ingredients: Vec<IngredientView>,
}

pub fn formulations(conn: &Connection, farm_id: &str) -> Result<Vec<FormulationView>> {
    use pl_domain::money::Quantity;
    let norm = |t: String| {
        Quantity::from_db_text(&t)
            .map(|q| q.to_db_text())
            .unwrap_or(t)
    };
    let mut stmt = conn.prepare(
        r#"SELECT id, name, type, "stockLevel" FROM feed_formulations
           WHERE "farmId" = ?1 ORDER BY rowid"#,
    )?;
    let mut list: Vec<FormulationView> = stmt
        .query_map([farm_id], |r| {
            Ok(FormulationView {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                stock_level: norm(r.get(3)?),
                ingredients: Vec::new(),
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut ing = conn.prepare(
        r#"SELECT f.id, i."itemName", f.quantity FROM feed_formulation_ingredients f
           JOIN inventory i ON i.id = f."inventoryId"
           WHERE f."formulationId" = ?1 ORDER BY f.rowid"#,
    )?;
    for f in &mut list {
        f.ingredients = ing
            .query_map([&f.id], |r| {
                Ok(IngredientView {
                    id: r.get(0)?,
                    item_name: r.get(1)?,
                    quantity: norm(r.get(2)?),
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
    }
    Ok(list)
}

/// One row of "Feeding history".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FeedingLogView {
    pub id: String,
    pub batch_id: Option<String>,
    pub batch_name: Option<String>,
    pub breed_label: Option<String>,
    pub feed_type_id: Option<String>,
    pub formulation_id: Option<String>,
    /// Stock item name, else the mix name, else "Feed".
    pub feed_label: String,
    pub amount_consumed: String,
    pub log_date: String,
    /// "Firstname Surname", or "—".
    pub logged_by: String,
}

/// The 100 latest feedings not deleted, newest first.
pub fn feeding_logs(conn: &Connection, farm_id: &str) -> Result<Vec<FeedingLogView>> {
    use pl_domain::money::Quantity;
    let mut stmt = conn.prepare(
        r#"SELECT l.id, l.batch_id, b."batchName", b."breedType", l.feed_type_id, l.formulation_id,
                  i."itemName", f.name, l.amount_consumed, l.log_date, u.firstname, u.surname
           FROM daily_feeding_logs l
           LEFT JOIN batches b ON b.id = l.batch_id
           LEFT JOIN inventory i ON i.id = l.feed_type_id
           LEFT JOIN feed_formulations f ON f.id = l.formulation_id
           LEFT JOIN users u ON u.id = l.user_id
           WHERE l."farmId" = ?1 AND l.is_deleted = 0
           ORDER BY l.log_date DESC, l.id DESC LIMIT 100"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        let item: Option<String> = r.get(6)?;
        let mix: Option<String> = r.get(7)?;
        let amount: String = r.get(8)?;
        let first: Option<String> = r.get(10)?;
        let last: Option<String> = r.get(11)?;
        let by = [first, last]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let breed: Option<String> = r.get(3)?;
        Ok(FeedingLogView {
            id: r.get(0)?,
            batch_id: r.get(1)?,
            batch_name: r.get(2)?,
            breed_label: breed
                .filter(|b| !b.is_empty())
                .map(|b| breed_display_name(&b)),
            feed_type_id: r.get(4)?,
            formulation_id: r.get(5)?,
            feed_label: item
                .filter(|s| !s.is_empty())
                .or(mix.filter(|s| !s.is_empty()))
                .unwrap_or_else(|| "Feed".into()),
            amount_consumed: Quantity::from_db_text(&amount)
                .map(|q| q.to_db_text())
                .unwrap_or(amount),
            log_date: r.get(9)?,
            logged_by: if by.is_empty() { "—".into() } else { by },
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// One card of "Feed conversion (FCR)".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FeedEfficiencyView {
    pub id: String,
    pub name: String,
    pub total_feed: String,
    pub fcr: String,
    /// Latest average weight in kg, "0" without one.
    pub current_weight: String,
}

/// Every active flock (the web does not skip deleted ones here), with all its
/// feed logged and its last two weighings.
pub fn feed_efficiency(conn: &Connection, farm_id: &str) -> Result<Vec<FeedEfficiencyView>> {
    use pl_domain::feed::fcr;
    use pl_domain::money::Quantity;
    let q = |t: String| Quantity::from_db_text(&t).unwrap_or(Quantity::ZERO);
    let mut stmt = conn.prepare(
        r#"SELECT id, "batchName", "currentCount" FROM batches
           WHERE "farmId" = ?1 AND status = 'active' ORDER BY rowid"#,
    )?;
    let flocks: Vec<(String, Option<String>, i64)> = stmt
        .query_map([farm_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut feed =
        conn.prepare("SELECT amount_consumed FROM daily_feeding_logs WHERE batch_id = ?1")?;
    let mut weights = conn.prepare(
        r#"SELECT "averageWeight" FROM weight_records WHERE "batchId" = ?1
           ORDER BY "logDate" DESC, rowid DESC LIMIT 2"#,
    )?;
    let mut out = Vec::with_capacity(flocks.len());
    for (id, name, count) in flocks {
        let total = feed
            .query_map([&id], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?
            .into_iter()
            .fold(Quantity::ZERO, |sum, t| sum + q(t));
        let w: Vec<Quantity> = weights
            .query_map([&id], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?
            .into_iter()
            .map(q)
            .collect();
        out.push(FeedEfficiencyView {
            name: name
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("Batch {id}")),
            total_feed: total.to_db_text(),
            fcr: fcr(total, &w, count),
            current_weight: w.first().copied().unwrap_or(Quantity::ZERO).to_db_text(),
            id,
        });
    }
    Ok(out)
}

/// A vaccine or medicine that can be scheduled (`HealthInventoryOption`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HealthItemView {
    pub id: String,
    pub item_name: String,
    pub stock_level: String,
    pub unit: String,
    pub usage_type: Option<String>,
}

/// `getHealthInventory`: health stock with stock left, minus used one-time items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HealthInventoryView {
    pub vaccine: Vec<HealthItemView>,
    pub medicine: Vec<HealthItemView>,
}

pub fn health_inventory(conn: &Connection, farm_id: &str) -> Result<HealthInventoryView> {
    use pl_domain::health::is_vaccine_category;
    use pl_domain::money::Quantity;
    let mut out = HealthInventoryView {
        vaccine: Vec::new(),
        medicine: Vec::new(),
    };
    for item in crate::health::health_items(conn, farm_id)? {
        if item.stock <= Quantity::ZERO || crate::health::is_used_up(conn, farm_id, &item)? {
            continue;
        }
        let shelf = if is_vaccine_category(item.category.as_deref()) {
            &mut out.vaccine
        } else {
            &mut out.medicine
        };
        shelf.push(HealthItemView {
            id: item.id,
            item_name: item.item_name,
            stock_level: item.stock.to_db_text(),
            unit: item.unit,
            usage_type: item.usage_type,
        });
    }
    Ok(out)
}

/// The name of a health item already in stock under this name, case ignored.
pub fn health_item_name(conn: &Connection, farm_id: &str, name: &str) -> Result<Option<String>> {
    Ok(crate::health::find_item(conn, farm_id, name.trim())?.map(|i| i.item_name))
}

/// One vaccination or medication schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ScheduleView {
    pub id: String,
    pub name: String,
    pub scheduled_date: String,
    pub status: String,
    pub notes: Option<String>,
    pub quantity: Option<String>,
    pub usage_type: Option<String>,
    pub unit: Option<String>,
    pub batch_id: String,
    pub batch_name: Option<String>,
}

/// `getHealthSchedules`: every schedule, earliest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HealthSchedulesView {
    pub vaccinations: Vec<ScheduleView>,
    pub medications: Vec<ScheduleView>,
}

pub fn health_schedules(conn: &Connection, farm_id: &str) -> Result<HealthSchedulesView> {
    use pl_domain::health::ScheduleKind;
    use pl_domain::money::Quantity;
    let read = |kind: ScheduleKind| -> Result<Vec<ScheduleView>> {
        let sql = format!(
            r#"SELECT s.id, s.{}, s."scheduledDate", s.status, s.notes, s.quantity, s."usageType",
                      s.unit, s."batchId", b."batchName"
               FROM {} s LEFT JOIN batches b ON b.id = s."batchId"
               WHERE s."farmId" = ?1 ORDER BY s."scheduledDate" ASC, s.rowid ASC"#,
            kind.name_column(),
            kind.table()
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([farm_id], |r| {
            let quantity: Option<String> = r.get(5)?;
            Ok(ScheduleView {
                id: r.get(0)?,
                name: r.get(1)?,
                scheduled_date: r.get(2)?,
                status: r.get(3)?,
                notes: r.get(4)?,
                quantity: quantity.map(|t| {
                    Quantity::from_db_text(&t)
                        .map(|q| q.to_db_text())
                        .unwrap_or(t)
                }),
                usage_type: r.get(6)?,
                unit: r.get(7)?,
                batch_id: r.get(8)?,
                batch_name: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    };
    Ok(HealthSchedulesView {
        vaccinations: read(ScheduleKind::Vaccination)?,
        medications: read(ScheduleKind::Medication)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_stamp_matches_the_web() {
        let p = PersonView::new(Some("ama".into()), Some("Owusu".into()), "WORKER".into());
        assert_eq!(
            (p.initials.as_str(), p.full_name.as_str()),
            ("AO", "ama Owusu")
        );
        let p = PersonView::new(None, None, "OWNER".into());
        assert_eq!((p.initials.as_str(), p.full_name.as_str()), ("?", "System"));
    }
}
