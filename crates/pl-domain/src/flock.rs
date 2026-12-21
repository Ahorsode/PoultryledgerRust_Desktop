//! Flocks (Prisma `Livestock`, table `batches`). Mirrors `createBatch`,
//! `updateBatch`, `deleteBatch` and `restoreBatch` (`batch-actions.ts`) and
//! the checks in `RegisterBatchForm` / `FlockForm`.

use serde::{Deserialize, Serialize};

use crate::access::{Action, AuthContext, Module};
use crate::livestock::{normalize_breed_value, LivestockType};
use crate::{time, DomainError};

pub const UNAUTHORIZED: &str = "Unauthorized: Missing Edit Batches Permission";
pub const CREATE_FAILED: &str = "Failed to create batch";
pub const NOT_FOUND: &str = "Batch not found";
pub const DELETE_FAILED: &str = "Failed to delete batch";
pub const RESTORE_FAILED: &str = "Failed to restore batch";
pub const REASON_REQUIRED: &str = "A valid reason is required for deletion";

/// `flock.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlockCreateArgs {
    pub id: String,
    pub house_id: String,
    pub batch_name: String,
    #[serde(rename = "type")]
    pub kind: LivestockType,
    pub breed_type: String,
    pub initial_count: i64,
    /// `YYYY-MM-DD` from the date input.
    pub arrival_date: String,
    pub at: String,
}

/// `flock.update`: the fields the web's edit form sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlockUpdateArgs {
    pub id: String,
    pub house_id: String,
    pub batch_name: String,
    #[serde(rename = "type")]
    pub kind: LivestockType,
    pub breed_type: String,
    pub growth_target_override: String,
    pub initial_count: i64,
    pub arrival_date: String,
    pub status: String,
    pub at: String,
}

/// `flock.delete` (soft delete with a reason; writes a `delete_logs` row).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlockDeleteArgs {
    pub id: String,
    pub reason: String,
    pub delete_log_id: String,
    pub at: String,
}

/// `flock.restore` (from the trash).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlockRestoreArgs {
    pub id: String,
    pub at: String,
}

/// The growth targets offered in the edit form ("" = default from breed).
pub const GROWTH_TARGET_OPTIONS: [(&str, &str); 6] = [
    ("Default (from breed)", ""),
    ("Ross 308 (meat)", "Ross 308"),
    ("Cobb 500 (meat)", "Cobb 500"),
    ("ISA Brown (eggs)", "ISA Brown"),
    ("Lohmann (eggs)", "Lohmann"),
    ("Ankole (cattle)", "Ankole"),
];

/// The edit form's status choices.
pub const STATUS_OPTIONS: [(&str, &str); 2] = [("Active", "active"), ("Completed", "completed")];

pub fn authorize(ctx: &AuthContext) -> Result<(), DomainError> {
    if ctx.can(Module::Batches, Action::Edit) {
        Ok(())
    } else {
        Err(DomainError::unauthorized(UNAUTHORIZED))
    }
}

impl FlockCreateArgs {
    /// `RegisterBatchForm`'s zod schema, then the action's normalisation.
    pub fn validate(mut self) -> Result<Self, DomainError> {
        if self.batch_name.chars().count() < 2 {
            return Err(DomainError::invalid("batchName", "Unit Name is required"));
        }
        if self.breed_type.is_empty() {
            return Err(DomainError::invalid("breed", "Breed is required"));
        }
        if self.initial_count < 1 {
            return Err(DomainError::invalid(
                "initialQuantity",
                "Quantity must be at least 1",
            ));
        }
        if self.arrival_date.is_empty() {
            return Err(DomainError::invalid(
                "hatchDate",
                "Arrival date is required",
            ));
        }
        if self.house_id.is_empty() {
            return Err(DomainError::invalid(
                "houseId",
                "House selection is required",
            ));
        }
        time::date_input_to_timestamp(&self.arrival_date)
            .ok_or_else(|| DomainError::invalid("hatchDate", "Arrival date is required"))?;
        self.breed_type = normalize_breed_value(&self.breed_type);
        Ok(self)
    }

    /// `batchName || \`Unit ${new Date().getTime()}\``.
    pub fn effective_name(&self) -> String {
        if self.batch_name.is_empty() {
            format!("Unit {}", time::epoch_millis(&self.at).unwrap_or_default())
        } else {
            self.batch_name.clone()
        }
    }
}

impl FlockUpdateArgs {
    /// The edit form validates nothing beyond the date; the action trusts it.
    pub fn validate(mut self) -> Result<Self, DomainError> {
        time::date_input_to_timestamp(&self.arrival_date)
            .ok_or_else(|| DomainError::invalid("arrivalDate", "Arrival date is required"))?;
        self.breed_type = normalize_breed_value(&self.breed_type);
        Ok(self)
    }
}

impl FlockDeleteArgs {
    pub fn validate(mut self) -> Result<Self, DomainError> {
        if self.reason.trim().chars().count() < 5 {
            return Err(DomainError::invalid("reason", REASON_REQUIRED));
        }
        self.reason = self.reason.trim().to_owned();
        Ok(self)
    }
}

/// When the starting head count changes, the current count moves by the same
/// amount (`updateBatch`).
pub fn synced_current_count(old_initial: i64, old_current: i64, new_initial: i64) -> i64 {
    if new_initial == old_initial {
        old_current
    } else {
        old_current + (new_initial - old_initial)
    }
}

/// `HeadCount` on the flocks screen: alive, isolated, dead and the starting total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadCount {
    pub alive: i64,
    pub isolated: i64,
    pub dead: i64,
    pub start: i64,
}

pub fn head_count(current: i64, initial: i64, isolated: i64) -> HeadCount {
    let alive = current.max(0);
    let iso = isolated.max(0);
    let start = initial.max(0).max(alive + iso);
    let dead = (start - (alive + iso)).max(0);
    HeadCount {
        alive,
        isolated: iso,
        dead,
        start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create() -> FlockCreateArgs {
        FlockCreateArgs {
            id: "b1".into(),
            house_id: "h1".into(),
            batch_name: "Broilers March".into(),
            kind: LivestockType::PoultryBroiler,
            breed_type: "Ross 308".into(),
            initial_count: 1000,
            arrival_date: "2026-03-01".into(),
            at: "2026-03-01T08:00:00.000Z".into(),
        }
    }

    #[test]
    fn create_validation_matches_the_form() {
        let ok = create().validate().unwrap();
        assert_eq!(ok.breed_type, "ross_308");

        let err = |f: fn(&mut FlockCreateArgs)| {
            let mut a = create();
            f(&mut a);
            a.validate().unwrap_err().to_string()
        };
        assert_eq!(err(|a| a.batch_name = "B".into()), "Unit Name is required");
        assert_eq!(err(|a| a.breed_type.clear()), "Breed is required");
        assert_eq!(err(|a| a.initial_count = 0), "Quantity must be at least 1");
        assert_eq!(err(|a| a.arrival_date.clear()), "Arrival date is required");
        assert_eq!(err(|a| a.house_id.clear()), "House selection is required");
    }

    #[test]
    fn default_name_uses_epoch_millis() {
        let mut a = create();
        a.batch_name.clear();
        a.at = "1970-01-01T00:00:02.000Z".into();
        assert_eq!(a.effective_name(), "Unit 2000");
    }

    #[test]
    fn delete_needs_a_five_character_reason() {
        let base = FlockDeleteArgs {
            id: "b".into(),
            reason: "  oops ".into(),
            delete_log_id: "d".into(),
            at: "t".into(),
        };
        assert_eq!(
            base.clone().validate().unwrap_err().to_string(),
            REASON_REQUIRED
        );
        let ok = FlockDeleteArgs {
            reason: "  entered twice ".into(),
            ..base
        }
        .validate()
        .unwrap();
        assert_eq!(ok.reason, "entered twice");
    }

    #[test]
    fn initial_count_change_moves_current_count() {
        assert_eq!(synced_current_count(1000, 950, 1000), 950);
        assert_eq!(synced_current_count(1000, 950, 1100), 1050);
        assert_eq!(synced_current_count(1000, 950, 900), 850);
    }

    #[test]
    fn head_count_matches_the_web_bar() {
        assert_eq!(
            head_count(900, 1000, 20),
            HeadCount {
                alive: 900,
                isolated: 20,
                dead: 80,
                start: 1000
            }
        );
        // More alive than the starting count: start grows, nobody is dead.
        assert_eq!(
            head_count(1100, 1000, 0),
            HeadCount {
                alive: 1100,
                isolated: 0,
                dead: 0,
                start: 1100
            }
        );
        assert_eq!(
            head_count(-5, 10, -1),
            HeadCount {
                alive: 0,
                isolated: 0,
                dead: 10,
                start: 10
            }
        );
    }
}
