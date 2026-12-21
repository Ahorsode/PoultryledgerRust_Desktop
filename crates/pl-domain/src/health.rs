//! Vaccination and medication schedules, from `health-actions.ts`
//! (`createHealthSchedulesBulk`, `registerHealthInventoryItem`,
//! `updateHealthScheduleStatus`, `deleteHealthSchedule`) and the checks in
//! `HealthScheduleManager`.
//!
//! Stock rules: completing a schedule takes it from the health stock item of
//! the same name (case ignored). A one-time item goes to zero and cannot be
//! completed twice; a measured item loses the schedule's quantity. Moving a
//! schedule back out of "completed" puts it back.

use serde::{Deserialize, Serialize};

use crate::access::{Action, AuthContext, Module};
use crate::money::Quantity;
use crate::{time, DomainError};

pub const UNAUTHORIZED: &str = "Unauthorized: missing health edit permission";
pub const ENTRIES_REQUIRED: &str = "Add at least one vaccine or medication";
pub const BATCH_REQUIRED: &str = "A batch is required";
pub const NAME_REQUIRED: &str = "A name is required";
pub const DATE_REQUIRED: &str = "A scheduled date is required";
pub const DATE_INVALID: &str = "Invalid scheduled date";
pub const BATCH_NOT_FOUND: &str = "A selected batch was not found on this farm";
pub const SCHEDULE_NOT_FOUND: &str = "Schedule not found";
pub const ITEM_NAME_REQUIRED: &str = "Enter a name for the item";
pub const ITEM_ADD_FAILED: &str = "Failed to add item to inventory";

// HealthScheduleManager's fallbacks when an action fails without a message.
pub const SAVE_FAILED: &str = "Failed to save schedules";
pub const STATUS_FAILED: &str = "Failed to update status";
pub const DELETE_FAILED: &str = "Failed to delete schedule";

pub const VACCINE_CATEGORIES: [&str; 3] = ["VACCINE", "VACCINATION", "VACCINES"];
pub const MEDICINE_CATEGORIES: [&str; 5] = [
    "MEDICINE",
    "MEDICATION",
    "MEDICATIONS",
    "VETERINARY",
    "HEALTH",
];

pub const PENDING: &str = "PENDING";
pub const COMPLETED: &str = "COMPLETED";
pub const CANCELLED: &str = "CANCELLED";
pub const ONE_TIME: &str = "ONE_TIME";
pub const QUANTITY: &str = "QUANTITY";

/// Every category that counts as health stock. Matched exactly, as Prisma's
/// `in` filter does: a "medicine" item (lower case) is not health stock.
pub fn health_categories() -> impl Iterator<Item = &'static str> {
    VACCINE_CATEGORIES
        .iter()
        .chain(MEDICINE_CATEGORIES.iter())
        .copied()
}

pub fn is_health_category(category: Option<&str>) -> bool {
    category.is_some_and(|c| health_categories().any(|h| h == c))
}

/// Which shelf an item belongs on (the category is upper-cased first).
pub fn is_vaccine_category(category: Option<&str>) -> bool {
    let c = category.unwrap_or_default().to_uppercase();
    VACCINE_CATEGORIES.contains(&c.as_str())
}

/// `normalizeHealthUsageType`: anything but "QUANTITY" is one-time.
pub fn normalize_usage(value: Option<&str>) -> &'static str {
    if value == Some(QUANTITY) {
        QUANTITY
    } else {
        ONE_TIME
    }
}

/// Unknown statuses become "PENDING".
pub fn normalize_status(value: &str) -> &'static str {
    match value {
        COMPLETED => COMPLETED,
        CANCELLED => CANCELLED,
        _ => PENDING,
    }
}

pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// A number as JavaScript prints it in a template string.
fn js_number(q: Quantity) -> String {
    q.to_db_text()
}

pub fn entry_quantity_invalid(name: &str) -> String {
    format!("Enter a valid quantity for \"{name}\"")
}
pub fn use_quantity_invalid(name: &str) -> String {
    format!("Enter a valid quantity for \"{name}\".")
}
pub fn no_longer_in_stock(name: &str) -> String {
    format!("\"{name}\" is no longer in stock.")
}
pub fn not_enough(name: &str, stock: Quantity, unit: &str, wanted: Quantity) -> String {
    format!(
        "Not enough \"{name}\" in stock ({} {unit} available, {} requested).",
        js_number(stock),
        js_number(wanted)
    )
}
pub fn one_time_used(name: &str) -> String {
    format!("\"{name}\" is one-time use and has already been used.")
}
pub fn one_time_applied(name: &str) -> String {
    format!("\"{name}\" is one-time use and has already been applied.")
}
pub fn opening_stock_invalid(name: &str) -> String {
    format!("Enter a valid opening stock quantity for \"{name}\"")
}
pub fn item_added(name: &str) -> String {
    format!("\"{name}\" added to inventory — select it below to schedule.")
}
pub fn item_exists(name: &str) -> String {
    format!("\"{name}\" is already in inventory — select it below.")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ScheduleKind {
    Vaccination,
    Medication,
}

impl ScheduleKind {
    pub fn table(self) -> &'static str {
        match self {
            ScheduleKind::Vaccination => "vaccination_schedules",
            ScheduleKind::Medication => "medication_schedules",
        }
    }
    /// The column holding the vaccine or medicine name.
    pub fn name_column(self) -> &'static str {
        match self {
            ScheduleKind::Vaccination => "\"vaccineName\"",
            ScheduleKind::Medication => "\"medicationName\"",
        }
    }
    /// The category a new item from this form is filed under.
    pub fn new_item_category(self) -> &'static str {
        match self {
            ScheduleKind::Vaccination => "VACCINE",
            ScheduleKind::Medication => "MEDICINE",
        }
    }
}

pub fn authorize(ctx: &AuthContext) -> Result<(), DomainError> {
    if ctx.can(Module::Health, Action::Edit) {
        Ok(())
    } else {
        Err(DomainError::unauthorized(UNAUTHORIZED))
    }
}

/// One vaccine or medicine to schedule (`HealthScheduleInput`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ScheduleKind,
    pub batch_id: String,
    pub name: String,
    /// When true and no health item has this name, it is added to stock.
    pub is_new_item: bool,
    /// The stock item's id if one is added.
    pub new_inventory_id: String,
    /// `YYYY-MM-DD` as typed, or a stored timestamp once normalized.
    pub scheduled_date: String,
    pub status: String,
    pub usage_type: String,
    pub quantity: Option<Quantity>,
    pub unit: Option<String>,
    pub notes: Option<String>,
}

impl ScheduleEntry {
    /// `normalizeEntry`. Running it twice gives the same entry.
    pub fn normalize(self) -> Result<Self, DomainError> {
        let name = self.name.trim().to_string();
        if self.batch_id.is_empty() {
            return Err(DomainError::failed(BATCH_REQUIRED));
        }
        if name.is_empty() {
            return Err(DomainError::failed(NAME_REQUIRED));
        }
        let date = self.scheduled_date.trim();
        if date.is_empty() {
            return Err(DomainError::failed(DATE_REQUIRED));
        }
        let scheduled_date = time::normalize(date)
            .or_else(|| time::date_input_to_timestamp(date))
            .ok_or_else(|| DomainError::failed(DATE_INVALID))?;
        let usage_type = if self.usage_type == QUANTITY {
            QUANTITY
        } else {
            ONE_TIME
        };
        let unit = self
            .unit
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .or_else(|| (usage_type == ONE_TIME).then(|| "dose".to_string()));
        let quantity = if usage_type == ONE_TIME {
            Quantity::from_db_text("1").expect("one")
        } else {
            match self.quantity {
                Some(q) if q > Quantity::ZERO => q,
                _ => return Err(DomainError::failed(entry_quantity_invalid(&name))),
            }
        };
        Ok(Self {
            name,
            scheduled_date,
            status: normalize_status(&self.status).into(),
            usage_type: usage_type.into(),
            quantity: Some(quantity),
            unit,
            notes: self
                .notes
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            ..self
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulesCreateArgs {
    pub entries: Vec<ScheduleEntry>,
    pub at: String,
}

impl SchedulesCreateArgs {
    pub fn validate(self) -> Result<Self, DomainError> {
        if self.entries.is_empty() {
            return Err(DomainError::failed(ENTRIES_REQUIRED));
        }
        let entries = self
            .entries
            .into_iter()
            .map(ScheduleEntry::normalize)
            .collect::<Result<_, _>>()?;
        Ok(Self { entries, ..self })
    }
}

/// `registerHealthInventoryItem`: add a vaccine or medicine to stock only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRegisterArgs {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ScheduleKind,
    pub name: String,
    pub usage_type: String,
    pub quantity: Option<Quantity>,
    pub unit: Option<String>,
    pub at: String,
}

impl ItemRegisterArgs {
    pub fn validate(self) -> Result<Self, DomainError> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err(DomainError::failed(ITEM_NAME_REQUIRED));
        }
        let usage_type = if self.usage_type == QUANTITY {
            QUANTITY
        } else {
            ONE_TIME
        };
        let unit = self
            .unit
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| {
                if usage_type == ONE_TIME {
                    "dose"
                } else {
                    "unit"
                }
                .into()
            });
        let quantity = if usage_type == ONE_TIME {
            Quantity::from_db_text("1").expect("one")
        } else {
            match self.quantity {
                Some(q) if q > Quantity::ZERO => q,
                _ => return Err(DomainError::failed(opening_stock_invalid(&name))),
            }
        };
        Ok(Self {
            name,
            usage_type: usage_type.into(),
            quantity: Some(quantity),
            unit: Some(unit),
            ..self
        })
    }

    /// Opening stock once validated.
    pub fn stock_level(&self) -> Quantity {
        self.quantity.unwrap_or(Quantity::ZERO)
    }
}

/// `updateHealthScheduleStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusArgs {
    #[serde(rename = "type")]
    pub kind: ScheduleKind,
    pub id: String,
    pub status: String,
    pub at: String,
}

/// `deleteHealthSchedule`: removes the row for good.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDeleteArgs {
    #[serde(rename = "type")]
    pub kind: ScheduleKind,
    pub id: String,
    pub at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(s: &str) -> Quantity {
        Quantity::from_db_text(s).unwrap()
    }

    fn entry() -> ScheduleEntry {
        ScheduleEntry {
            id: "s1".into(),
            kind: ScheduleKind::Vaccination,
            batch_id: "b1".into(),
            name: "  Gumboro ".into(),
            is_new_item: false,
            new_inventory_id: "i1".into(),
            scheduled_date: "2026-12-21".into(),
            status: "DONE?".into(),
            usage_type: "whatever".into(),
            quantity: None,
            unit: Some(" ".into()),
            notes: Some("  ".into()),
        }
    }

    #[test]
    fn one_time_entries_are_one_dose() {
        let e = entry().normalize().unwrap();
        assert_eq!(e.name, "Gumboro");
        assert_eq!(e.scheduled_date, "2026-12-21T00:00:00.000Z");
        assert_eq!(e.status, PENDING);
        assert_eq!(e.usage_type, ONE_TIME);
        assert_eq!(e.quantity, Some(q("1")));
        assert_eq!(e.unit.as_deref(), Some("dose"));
        assert_eq!(e.notes, None);
        // Normalizing again changes nothing.
        assert_eq!(e.clone().normalize().unwrap(), e);
    }

    #[test]
    fn measured_entries_need_an_amount() {
        let e = ScheduleEntry {
            usage_type: QUANTITY.into(),
            ..entry()
        };
        assert_eq!(
            e.clone().normalize().unwrap_err().to_string(),
            "Enter a valid quantity for \"Gumboro\""
        );
        let ok = ScheduleEntry {
            quantity: Some(q("2.5")),
            ..e
        }
        .normalize()
        .unwrap();
        assert_eq!(ok.unit, None);
        assert_eq!(ok.quantity, Some(q("2.5")));
    }

    #[test]
    fn entry_messages_come_in_the_web_order() {
        let err = |e: ScheduleEntry| e.normalize().unwrap_err().to_string();
        assert_eq!(
            err(ScheduleEntry {
                batch_id: String::new(),
                name: String::new(),
                ..entry()
            }),
            BATCH_REQUIRED
        );
        assert_eq!(
            err(ScheduleEntry {
                name: " ".into(),
                ..entry()
            }),
            NAME_REQUIRED
        );
        assert_eq!(
            err(ScheduleEntry {
                scheduled_date: String::new(),
                ..entry()
            }),
            DATE_REQUIRED
        );
        assert_eq!(
            err(ScheduleEntry {
                scheduled_date: "soon".into(),
                ..entry()
            }),
            DATE_INVALID
        );
        let none = SchedulesCreateArgs {
            entries: vec![],
            at: String::new(),
        };
        assert_eq!(none.validate().unwrap_err().to_string(), ENTRIES_REQUIRED);
    }

    #[test]
    fn registering_sets_the_opening_stock() {
        let item = |usage: &str, qty: Option<&str>| ItemRegisterArgs {
            id: "i".into(),
            kind: ScheduleKind::Medication,
            name: " Florfenicol ".into(),
            usage_type: usage.into(),
            quantity: qty.map(q),
            unit: None,
            at: String::new(),
        };
        let once = item(ONE_TIME, None).validate().unwrap();
        assert_eq!(
            (once.stock_level(), once.unit.as_deref()),
            (q("1"), Some("dose"))
        );
        let measured = item(QUANTITY, Some("500")).validate().unwrap();
        assert_eq!(measured.unit.as_deref(), Some("unit"));
        assert_eq!(
            item(QUANTITY, Some("0"))
                .validate()
                .unwrap_err()
                .to_string(),
            "Enter a valid opening stock quantity for \"Florfenicol\""
        );
        assert_eq!(
            ItemRegisterArgs {
                name: "  ".into(),
                ..item(ONE_TIME, None)
            }
            .validate()
            .unwrap_err()
            .to_string(),
            ITEM_NAME_REQUIRED
        );
    }

    #[test]
    fn categories_and_messages() {
        assert!(is_health_category(Some("VACCINE")));
        assert!(!is_health_category(Some("medicine")));
        assert!(is_vaccine_category(Some("vaccines")));
        assert!(!is_vaccine_category(Some("HEALTH")));
        assert_eq!(normalize_usage(None), ONE_TIME);
        assert_eq!(normalize_status("COMPLETED"), COMPLETED);
        assert!(same_name("Gumboro", "gUMBORO"));
        assert_eq!(
            not_enough("Amoxil", q("2.50"), "ml", q("3")),
            "Not enough \"Amoxil\" in stock (2.5 ml available, 3 requested)."
        );
    }
}
