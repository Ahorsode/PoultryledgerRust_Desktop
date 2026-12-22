//! Deaths, sick birds and isolation rooms (Prisma `HealthMortality`, table
//! `mortality`, and `IsolationRoom`). Mirrors `logHealthEvent`,
//! `returnFromIsolation`, `logMortalityInIsolation` (`batch-actions.ts`) and
//! `createIsolationRoom` (`dashboard-actions.ts`).

use serde::{Deserialize, Serialize};

use crate::access::{Action, AuthContext, Module};
use crate::DomainError;

pub const UNAUTHORIZED: &str = "Unauthorized";
pub const LOG_FAILED: &str = "Failed to log health event";
pub const RETURN_FAILED: &str = "Failed to return from isolation";
pub const ISOLATION_DEATH_FAILED: &str = "Failed to log mortality";
pub const BATCH_NOT_FOUND: &str = "Batch not found";
pub const NOT_ENOUGH_TO_RETURN: &str = "Not enough birds in isolation to return";
pub const NOT_ENOUGH_ISOLATED: &str = "Not enough birds in isolation";
pub const ROOM_FAILED: &str = "Failed to create isolation room";

pub const UNKNOWN_CATEGORY: &str = "Unknown";
pub const UNKNOWN_CAUSE: &str = "Unknown cause yet";

/// `HealthEventType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HealthEventType {
    Sick,
    Dead,
}

impl HealthEventType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sick => "SICK",
            Self::Dead => "DEAD",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "SICK" => Some(Self::Sick),
            "DEAD" => Some(Self::Dead),
            _ => None,
        }
    }
}

/// `MORTALITY_REASONS` from `FlockForm.tsx`: cause, then what exactly.
pub const MORTALITY_REASONS: [(&str, &[&str]); 14] = [
    (
        "Disease",
        &[
            "Newcastle disease",
            "Avian influenza",
            "Gumboro",
            "Marek\u{2019}s disease",
            "Salmonellosis",
            "Fowl cholera",
            "Colibacillosis",
            "Coccidiosis",
            "Worm infestation",
        ],
    ),
    (
        "Environmental",
        &[
            "Heat stress",
            "Cold stress",
            "Poor ventilation",
            "High ammonia",
            "Overcrowding",
        ],
    ),
    (
        "Nutrition",
        &[
            "Malnutrition",
            "Vitamin deficiency",
            "Moldy feed",
            "Poor-quality feed",
        ],
    ),
    (
        "Water Issues",
        &["Dirty water", "Dehydration", "Water system failure"],
    ),
    ("Parasites", &["Mites", "Lice", "Ticks", "Worms"]),
    (
        "Management Error",
        &[
            "Poor vaccination",
            "Mixing age groups",
            "Rough handling",
            "Poor biosecurity",
        ],
    ),
    (
        "Toxicity",
        &["Aflatoxin", "Chemical poisoning", "Drug overdose"],
    ),
    ("Predators", &["Dog attack", "Snake attack", "Bird attack"]),
    (
        "Stress",
        &["Transport stress", "Noise stress", "Environmental change"],
    ),
    (
        "Brooding",
        &["Wrong temperature", "Weak chicks", "Poor brooding care"],
    ),
    ("Genetic", &["Weak breed", "Birth defect"]),
    (
        "Injury/Accident",
        &["Cannibalism", "Trampling", "Equipment injury"],
    ),
    (UNKNOWN_CATEGORY, &[UNKNOWN_CAUSE]),
    ("Other", &["Other"]),
];

/// `health_event.log`: birds that died, or sick birds moved to isolation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthEventArgs {
    pub id: String,
    pub batch_id: String,
    #[serde(rename = "type")]
    pub kind: HealthEventType,
    pub count: i64,
    pub isolation_room_id: Option<String>,
    pub category: String,
    pub sub_category: String,
    pub reason: String,
    /// When the event happened, if not now (the flock page's quick log sends a date).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_date: Option<String>,
    pub at: String,
}

impl HealthEventArgs {
    /// The stored `logDate`: the given day (UTC midnight) or now.
    pub fn log_date_stamp(&self) -> String {
        self.log_date
            .as_deref()
            .and_then(|d| {
                crate::time::normalize(d).or_else(|| crate::time::date_input_to_timestamp(d))
            })
            .unwrap_or_else(|| self.at.clone())
    }
}

/// `isolation.return`: recovered birds go back to their house.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IsolationReturnArgs {
    pub batch_id: String,
    pub count: i64,
    pub at: String,
}

/// `isolation.death`: birds that died while isolated. The quarantine list sends
/// only a count; the mortality forms also send the cause, notes and date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IsolationDeathArgs {
    pub id: String,
    pub batch_id: String,
    pub count: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_date: Option<String>,
    pub at: String,
}

/// `isolation_room.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IsolationRoomArgs {
    pub id: String,
    pub name: String,
    pub capacity: i64,
    pub at: String,
}

pub fn authorize(ctx: &AuthContext) -> Result<(), DomainError> {
    if ctx.can(Module::Mortality, Action::Edit) {
        Ok(())
    } else {
        Err(DomainError::unauthorized(UNAUTHORIZED))
    }
}

/// Rooms may also be added by people who can edit flocks.
pub fn authorize_room(ctx: &AuthContext) -> Result<(), DomainError> {
    if ctx.can(Module::Batches, Action::Edit) || ctx.can(Module::Mortality, Action::Edit) {
        Ok(())
    } else {
        Err(DomainError::unauthorized(UNAUTHORIZED))
    }
}

impl HealthEventArgs {
    /// What `LivestockForm` checks before it calls the action. Kept apart from
    /// `normalize`, because replaying a queued change must not re-check the
    /// head count: the server action does not.
    pub fn validate_form(&self, current_count: i64) -> Result<(), DomainError> {
        if self.count < 1 {
            return Err(DomainError::invalid("count", "Enter how many birds"));
        }
        if self.count > current_count {
            return Err(DomainError::invalid(
                "count",
                format!(
                    "Only {} are left in this flock. Enter a smaller number.",
                    crate::livestock::group_thousands(current_count)
                ),
            ));
        }
        if self.category.is_empty() {
            return Err(DomainError::invalid("category", "Select a cause"));
        }
        if self.category != UNKNOWN_CATEGORY && self.sub_category.is_empty() {
            return Err(DomainError::invalid("subCategory", "Select one"));
        }
        Ok(())
    }

    /// What the mortality form sends: "Unknown" always has the unknown cause.
    /// The flock page's quick log sends what was typed, so it skips this.
    pub fn with_form_defaults(mut self) -> Self {
        if self.category == UNKNOWN_CATEGORY {
            self.sub_category = UNKNOWN_CAUSE.into();
        }
        self
    }

    /// What `logHealthEvent` stores.
    pub fn normalize(mut self) -> Self {
        // Only sick birds have a room; "" is the form's "No room".
        if self.kind == HealthEventType::Dead {
            self.isolation_room_id = None;
        }
        self.isolation_room_id = self.isolation_room_id.filter(|r| !r.is_empty());
        self
    }
}

impl IsolationRoomArgs {
    pub fn validate(self) -> Result<Self, DomainError> {
        if self.name.trim().is_empty() {
            return Err(DomainError::invalid(
                "name",
                "Enter a name for the new room",
            ));
        }
        if self.capacity < 0 {
            return Err(DomainError::invalid(
                "capacity",
                "Enter how many birds the room can hold. It cannot be less than zero.",
            ));
        }
        Ok(self)
    }
}

/// `InfirmaryManagement`'s check on the count typed for a row.
pub fn validate_isolation_count(count: i64, isolated: i64) -> Result<(), DomainError> {
    if count <= 0 || count > isolated {
        return Err(DomainError::invalid(
            "count",
            format!("Enter a count from 1 to {isolated}"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> HealthEventArgs {
        HealthEventArgs {
            id: "e1".into(),
            batch_id: "b1".into(),
            kind: HealthEventType::Dead,
            count: 3,
            isolation_room_id: Some("r1".into()),
            category: UNKNOWN_CATEGORY.into(),
            sub_category: String::new(),
            reason: String::new(),
            log_date: None,
            at: "2026-12-21T09:00:00.000Z".into(),
        }
    }

    #[test]
    fn form_rules() {
        assert!(event().validate_form(3).is_ok());
        assert_eq!(
            event().validate_form(2).unwrap_err().to_string(),
            "Only 2 are left in this flock. Enter a smaller number."
        );
        let mut e = event();
        e.count = 0;
        assert!(e.validate_form(10).is_err());
        let mut e = event();
        e.category = "Disease".into();
        assert!(e.validate_form(10).is_err());
        e.sub_category = "Gumboro".into();
        assert!(e.validate_form(10).is_ok());
    }

    #[test]
    fn the_form_sets_the_unknown_cause_and_the_action_drops_rooms() {
        let mut typed = event();
        typed.sub_category = "Heat stress".into();
        assert_eq!(typed.clone().normalize().sub_category, "Heat stress");
        assert_eq!(typed.with_form_defaults().sub_category, UNKNOWN_CAUSE);
        let e = event().normalize();
        assert_eq!(e.isolation_room_id, None);

        let mut e = event();
        e.kind = HealthEventType::Sick;
        assert_eq!(e.clone().normalize().isolation_room_id, Some("r1".into()));
        e.isolation_room_id = Some(String::new());
        assert_eq!(e.normalize().isolation_room_id, None);
    }

    #[test]
    fn isolation_count_bounds() {
        assert!(validate_isolation_count(1, 1).is_ok());
        for bad in [0, -1, 6] {
            assert_eq!(
                validate_isolation_count(bad, 5).unwrap_err().to_string(),
                "Enter a count from 1 to 5"
            );
        }
    }
}
