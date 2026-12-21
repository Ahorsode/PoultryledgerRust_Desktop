//! Read models the screens show. Labels are worked out here, from the same
//! rules as the web, so the UI only renders.

use pl_domain::flock::head_count;
use pl_domain::livestock::{breed_display_name, format_livestock_type, status_label};
use rusqlite::{params, Connection, Row};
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
    fn new(first: Option<String>, last: Option<String>, role: String) -> Self {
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

const FLOCK_SELECT: &str = r#"
    SELECT b.id, b."batchName", b."houseId", h.name, b.type, b."breedType", b.status,
           b."arrivalDate", b."growthTargetOverride", b."initialCount", b."currentCount",
           b."isolationCount", u.firstname, u.surname, u.role
    FROM batches b
    LEFT JOIN houses h ON h.id = b."houseId"
    LEFT JOIN users u ON u.id = b."userId"
"#;

fn flock_row(r: &Row<'_>) -> rusqlite::Result<FlockView> {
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
