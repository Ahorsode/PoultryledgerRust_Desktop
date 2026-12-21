//! Egg collections (Prisma `EggProduction`, table `egg_production`). Mirrors
//! `createEggProduction`, `updateEggProduction` and `deleteEggProduction`
//! (`egg-actions.ts`) and the checks in `EggForm`.

use serde::{Deserialize, Serialize};

use crate::access::{Action, AuthContext, Module};
use crate::{time, DomainError};

pub const UNAUTHORIZED: &str = "Unauthorized: Missing Egg Production Permission";
pub const CREATE_FAILED: &str = "Failed to create log";
pub const UPDATE_FAILED: &str = "Failed to update log";
pub const DELETE_FAILED: &str = "Failed to delete log";
pub const REASON_REQUIRED: &str = "A valid reason is required for deletion";
pub const SIZES_OVER_TOTAL: &str =
    "The sizes add up to more than the good eggs. Lower one of them.";

/// The category a collection gets when none is chosen; made on first use.
pub const UNSORTED_CATEGORY: &str = "Unsorted";
pub const UNSORTED_DESCRIPTION: &str = "Default category for daily collections";

/// `farm_settings.eggsPerCrate` default.
pub const DEFAULT_EGGS_PER_CRATE: i64 = 30;

/// The fields `EggForm` sends, shared by create and update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EggCounts {
    /// Good eggs, as typed. Stored `eggsCollected` is good + unusable.
    pub eggs_collected: i64,
    pub unusable_count: i64,
    pub quality_grade: Option<String>,
    pub is_sorted: bool,
    pub small_count: i64,
    pub medium_count: i64,
    pub large_count: i64,
    /// `YYYY-MM-DD` from the date input.
    pub log_date: String,
}

/// `egg_production.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EggCreateArgs {
    pub id: String,
    pub batch_id: String,
    #[serde(flatten)]
    pub counts: EggCounts,
    /// Id for the "Unsorted" category if this farm has none yet.
    pub new_category_id: String,
    /// Id for the "Eggs (Unsorted)" stock item if this farm has none yet.
    pub new_inventory_id: String,
    pub at: String,
}

/// `egg_production.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EggUpdateArgs {
    pub id: String,
    #[serde(flatten)]
    pub counts: EggCounts,
    pub at: String,
}

/// `egg_production.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EggDeleteArgs {
    pub id: String,
    pub reason: String,
    pub delete_log_id: String,
    pub at: String,
}

pub fn authorize(ctx: &AuthContext) -> Result<(), DomainError> {
    if ctx.can(Module::Eggs, Action::Edit) {
        Ok(())
    } else {
        Err(DomainError::unauthorized(UNAUTHORIZED))
    }
}

impl EggCounts {
    /// What `EggForm` refuses before it calls the action: the save button is
    /// disabled while the sizes add up to more than the good eggs.
    pub fn validate_form(&self) -> Result<(), DomainError> {
        if self.is_sorted
            && self.small_count + self.medium_count + self.large_count > self.eggs_collected
        {
            return Err(DomainError::invalid("sizes", SIZES_OVER_TOTAL));
        }
        Ok(())
    }

    /// Good eggs, never below zero (`Math.max(0, …)`).
    pub fn good(&self) -> i64 {
        self.eggs_collected.max(0)
    }

    pub fn unusable(&self) -> i64 {
        self.unusable_count.max(0)
    }

    /// Stored `eggsCollected`: every egg laid.
    pub fn total_laid(&self) -> i64 {
        self.good() + self.unusable()
    }

    /// `new Date(logDate)`: UTC midnight of the chosen day.
    pub fn log_date_stamp(&self, failed: &str) -> Result<String, DomainError> {
        time::date_input_to_timestamp(&self.log_date).ok_or_else(|| DomainError::failed(failed))
    }
}

impl EggDeleteArgs {
    pub fn validate(mut self) -> Result<Self, DomainError> {
        if self.reason.trim().chars().count() < 5 {
            return Err(DomainError::invalid("reason", REASON_REQUIRED));
        }
        self.reason = self.reason.trim().to_owned();
        Ok(self)
    }
}

/// Stock item name for a category's good eggs.
pub fn inventory_item_name(category: Option<&str>) -> String {
    format!("Eggs ({})", category.unwrap_or(UNSORTED_CATEGORY))
}

/// `formatCratesAndEggs`: "3 crates / 4 eggs", "1 crate", "0 crates".
pub fn format_crates_and_eggs(eggs: i64, eggs_per_crate: i64) -> String {
    let epc = if eggs_per_crate > 0 {
        eggs_per_crate
    } else {
        DEFAULT_EGGS_PER_CRATE
    };
    let total = eggs.max(0);
    let crates = total / epc;
    let remainder = total % epc;
    let crate_label = if crates == 1 { "crate" } else { "crates" };
    if remainder == 0 {
        format!("{crates} {crate_label}")
    } else {
        format!("{crates} {crate_label} / {remainder} eggs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts() -> EggCounts {
        EggCounts {
            eggs_collected: 300,
            unusable_count: 5,
            quality_grade: Some("MEDIUM".into()),
            is_sorted: false,
            small_count: 0,
            medium_count: 0,
            large_count: 0,
            log_date: "2026-12-21".into(),
        }
    }

    #[test]
    fn total_laid_adds_unusable_on_top_of_good_eggs() {
        let c = counts();
        assert_eq!((c.good(), c.unusable(), c.total_laid()), (300, 5, 305));
        let c = EggCounts {
            eggs_collected: -4,
            unusable_count: -1,
            ..counts()
        };
        assert_eq!(c.total_laid(), 0);
    }

    #[test]
    fn sorted_sizes_may_not_exceed_good_eggs() {
        let mut c = counts();
        c.is_sorted = true;
        c.small_count = 100;
        c.medium_count = 100;
        c.large_count = 100;
        assert!(c.validate_form().is_ok());
        c.large_count = 101;
        assert_eq!(
            c.validate_form().unwrap_err(),
            DomainError::invalid("sizes", SIZES_OVER_TOTAL)
        );
        c.is_sorted = false;
        assert!(c.validate_form().is_ok());
    }

    #[test]
    fn delete_needs_a_reason() {
        let a = EggDeleteArgs {
            id: "e".into(),
            reason: " bad ".into(),
            delete_log_id: "d".into(),
            at: "2026-12-21T00:00:00.000Z".into(),
        };
        assert!(a.clone().validate().is_err());
        let ok = EggDeleteArgs {
            reason: "  typo entry ".into(),
            ..a
        }
        .validate()
        .unwrap();
        assert_eq!(ok.reason, "typo entry");
    }

    #[test]
    fn crates_and_eggs_read_like_the_web() {
        assert_eq!(format_crates_and_eggs(0, 30), "0 crates");
        assert_eq!(format_crates_and_eggs(12, 30), "0 crates / 12 eggs");
        assert_eq!(format_crates_and_eggs(30, 30), "1 crate");
        assert_eq!(format_crates_and_eggs(94, 30), "3 crates / 4 eggs");
        assert_eq!(format_crates_and_eggs(60, 0), "2 crates");
        assert_eq!(inventory_item_name(None), "Eggs (Unsorted)");
    }
}
