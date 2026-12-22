//! Feed: stock items added from the feed screen (`createInventoryItem`),
//! feed mixes (`createFeedFormulation`) and feeding logs
//! (`createFeedingLog`, `updateFeedingLog`, `deleteFeedingLog`), from
//! `feed-actions.ts` / `inventory-actions.ts`, plus the checks in `FeedForm`
//! and `FeedFormulationForm`.

use serde::{Deserialize, Serialize};

use crate::access::{Action, AuthContext, Module};
use crate::money::Quantity;
use crate::{time, DomainError};

// createInventoryItem
pub const ITEM_UNAUTHORIZED: &str = "Unauthorized: Missing Edit Inventory Permission";
pub const ITEM_CREATE_FAILED: &str = "Failed to create item";

// createFeedingLog / updateFeedingLog / deleteFeedingLog
pub const BATCH_REQUIRED: &str = "Batch is required";
pub const SOURCE_REQUIRED: &str = "Select a feed source before saving";
pub const AMOUNT_POSITIVE: &str = "Amount consumed must be greater than zero";
pub const BATCH_NOT_FOUND: &str = "Selected batch was not found";
pub const ITEM_NOT_FOUND: &str = "Selected feed inventory item was not found";
pub const FORMULATION_NOT_FOUND: &str = "Selected feed formulation was not found";
pub const LOG_CREATE_FAILED: &str = "Failed to create feeding log";
pub const LOG_UPDATE_FAILED: &str = "Failed to update feeding log";
pub const LOG_DELETE_FAILED: &str = "Failed to delete feeding log";
pub const REASON_REQUIRED: &str = "A valid reason is required for deletion";

// createFeedFormulation
pub const NAME_REQUIRED: &str = "Formulation name is required";
pub const INGREDIENTS_REQUIRED: &str = "Add at least one ingredient";
pub const INGREDIENT_SOURCE_REQUIRED: &str = "Each ingredient must have an inventory source";
pub const INGREDIENT_BAGS_REQUIRED: &str = "Each ingredient must use at least one bag";
pub const INGREDIENT_NOT_FOUND: &str = "Ingredient inventory item not found";
pub const FORMULATION_CREATE_FAILED: &str = "Failed to create formulation";

// FeedForm (before the action is called)
pub const FORM_CHOOSE_FLOCK: &str = "Choose the flock that was fed.";
pub const FORM_ENTER_BAGS: &str = "Enter how many bags were used. It must be more than zero.";
pub const FORM_CHOOSE_FEED: &str = "Choose the feed that was used.";

// FeedFormulationForm (before the action is called)
pub const FORM_MIX_NAME: &str = "Give this feed mix a name";
pub const FORM_MIX_BAGS: &str = "Enter how many bags of each ingredient go into the mix";
pub const FORM_MIX_DUPLICATE: &str = "Each ingredient can only be used once";

/// `FEED_CATEGORIES` / `isFeedCategory`.
pub fn is_feed_category(category: Option<&str>) -> bool {
    matches!(
        category.map(|c| c.trim().to_uppercase()).as_deref(),
        Some("FEED" | "FEEDS" | "FEED_RAW" | "FEED_FINISHED")
    )
}

/// `DEFAULT_REORDER_LEVEL`.
pub const DEFAULT_REORDER_LEVEL: i64 = 500;

/// `isLowStock`: below the item's reorder level (500 when unset).
pub fn is_low_stock(stock: Quantity, reorder_level: Option<Quantity>) -> bool {
    let threshold = reorder_level
        .map(|l| l.max(Quantity::ZERO))
        .unwrap_or(crate::Money(DEFAULT_REORDER_LEVEL.into()));
    stock < threshold
}

/// `enum FeedType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FeedType {
    PreStarter,
    Starter,
    Grower,
    Finisher,
    Breeder,
    Custom,
}

impl FeedType {
    pub const ALL: [FeedType; 6] = [
        FeedType::PreStarter,
        FeedType::Starter,
        FeedType::Grower,
        FeedType::Finisher,
        FeedType::Breeder,
        FeedType::Custom,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FeedType::PreStarter => "PRE_STARTER",
            FeedType::Starter => "STARTER",
            FeedType::Grower => "GROWER",
            FeedType::Finisher => "FINISHER",
            FeedType::Breeder => "BREEDER",
            FeedType::Custom => "CUSTOM",
        }
    }

    /// `FEED_TYPE_LABELS` in `FeedFormulationForm`.
    pub fn label(self) -> &'static str {
        match self {
            FeedType::PreStarter => "Pre-starter",
            FeedType::Starter => "Starter",
            FeedType::Grower => "Grower",
            FeedType::Finisher => "Finisher",
            FeedType::Breeder => "Breeder",
            FeedType::Custom => "Custom",
        }
    }
}

// ---------------------------------------------------------------- stock items

/// `inventory.create`, from the stock screen and the feed screen's "Add inventory item" form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InventoryCreateArgs {
    pub id: String,
    pub item_name: String,
    pub stock_level: Quantity,
    pub unit: String,
    pub category: Option<String>,
    pub at: String,
    // The stock screen's form also sends these (`inventory.rs`); the feed
    // screen's does not.
    #[serde(default)]
    pub cost_per_unit: Option<Quantity>,
    #[serde(default)]
    pub supplier_id: Option<String>,
    #[serde(default)]
    pub usage_type: Option<String>,
    /// "full", "installments" or "none".
    #[serde(default)]
    pub payment_plan: Option<String>,
    #[serde(default)]
    pub amount_paid: Option<Quantity>,
    /// For the purchase expense, when one is logged.
    #[serde(default)]
    pub expense_id: Option<String>,
}

pub fn authorize_inventory(ctx: &AuthContext) -> Result<(), DomainError> {
    if ctx.can(Module::Inventory, Action::Edit) {
        Ok(())
    } else {
        Err(DomainError::unauthorized(ITEM_UNAUTHORIZED))
    }
}

// ---------------------------------------------------------------- feeding logs

/// `feeding.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedingCreateArgs {
    pub id: String,
    pub batch_id: String,
    pub feed_type_id: Option<String>,
    pub formulation_id: Option<String>,
    pub amount_consumed: Quantity,
    /// `YYYY-MM-DD`.
    pub log_date: String,
    pub at: String,
}

/// `feeding.update`: the web changes the amount and the stock item only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedingUpdateArgs {
    pub id: String,
    pub feed_type_id: Option<String>,
    pub amount_consumed: Quantity,
    pub at: String,
}

/// `feeding.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedingDeleteArgs {
    pub id: String,
    pub reason: String,
    pub delete_log_id: String,
    pub at: String,
}

fn blank(s: &Option<String>) -> bool {
    s.as_deref().is_none_or(|s| s.is_empty())
}

/// What `FeedForm` checks before it calls the action.
pub fn validate_feeding_form(
    batch_id: &str,
    feed_type_id: &Option<String>,
    formulation_id: &Option<String>,
    amount: Quantity,
) -> Result<(), DomainError> {
    if batch_id.is_empty() {
        return Err(DomainError::invalid("batchId", FORM_CHOOSE_FLOCK));
    }
    if amount <= Quantity::ZERO {
        return Err(DomainError::invalid("amountConsumed", FORM_ENTER_BAGS));
    }
    if blank(feed_type_id) && blank(formulation_id) {
        return Err(DomainError::invalid("feedSource", FORM_CHOOSE_FEED));
    }
    Ok(())
}

impl FeedingCreateArgs {
    /// The checks `createFeedingLog` makes before it touches the database.
    pub fn validate(mut self) -> Result<(Self, String), DomainError> {
        if self.feed_type_id.as_deref() == Some("") {
            self.feed_type_id = None;
        }
        if self.formulation_id.as_deref() == Some("") {
            self.formulation_id = None;
        }
        if self.batch_id.is_empty() {
            return Err(DomainError::failed(BATCH_REQUIRED));
        }
        if self.feed_type_id.is_none() && self.formulation_id.is_none() {
            return Err(DomainError::failed(SOURCE_REQUIRED));
        }
        if self.amount_consumed <= Quantity::ZERO {
            return Err(DomainError::failed(AMOUNT_POSITIVE));
        }
        let log_date = time::date_input_to_timestamp(&self.log_date)
            .ok_or_else(|| DomainError::failed(LOG_CREATE_FAILED))?;
        Ok((self, log_date))
    }
}

impl FeedingDeleteArgs {
    pub fn validate(mut self) -> Result<Self, DomainError> {
        if self.reason.trim().chars().count() < 5 {
            return Err(DomainError::invalid("reason", REASON_REQUIRED));
        }
        self.reason = self.reason.trim().to_owned();
        Ok(self)
    }
}

/// `Insufficient stock for {name} ({stock} bags available)`.
pub fn insufficient_feed(name: &str, stock: Quantity) -> String {
    format!(
        "Insufficient stock for {name} ({} bags available)",
        stock.to_db_text()
    )
}

// ---------------------------------------------------------------- feed mixes

/// One ingredient of a feed mix: an inventory item and how many bags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngredientArgs {
    /// Row id for `feed_formulation_ingredients`.
    pub id: String,
    pub inventory_id: String,
    pub quantity: Quantity,
}

/// `feed_formulation.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormulationCreateArgs {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: FeedType,
    /// The web form always sends `POULTRY_BROILER`.
    pub target_livestock: Option<String>,
    pub ingredients: Vec<IngredientArgs>,
    pub at: String,
}

impl FormulationCreateArgs {
    /// What `FeedFormulationForm` checks before it calls the action.
    pub fn validate_form(&self) -> Result<(), DomainError> {
        if self.name.trim().is_empty() {
            return Err(DomainError::invalid("name", FORM_MIX_NAME));
        }
        if self.ingredients.is_empty() {
            return Err(DomainError::invalid("ingredients", INGREDIENTS_REQUIRED));
        }
        if self
            .ingredients
            .iter()
            .any(|i| i.quantity <= Quantity::ZERO)
        {
            return Err(DomainError::invalid("ingredients", FORM_MIX_BAGS));
        }
        let mut ids: Vec<&str> = self
            .ingredients
            .iter()
            .map(|i| i.inventory_id.as_str())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != self.ingredients.len() {
            return Err(DomainError::invalid("ingredients", FORM_MIX_DUPLICATE));
        }
        Ok(())
    }

    /// The checks `createFeedFormulation` makes before it touches the database.
    pub fn validate(mut self) -> Result<Self, DomainError> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() {
            return Err(DomainError::failed(NAME_REQUIRED));
        }
        if self.ingredients.is_empty() {
            return Err(DomainError::failed(INGREDIENTS_REQUIRED));
        }
        if self.ingredients.iter().any(|i| i.inventory_id.is_empty()) {
            return Err(DomainError::failed(INGREDIENT_SOURCE_REQUIRED));
        }
        if self
            .ingredients
            .iter()
            .any(|i| i.quantity <= Quantity::ZERO)
        {
            return Err(DomainError::failed(INGREDIENT_BAGS_REQUIRED));
        }
        Ok(self)
    }

    /// The mix's stock: every bag that went in.
    pub fn total_bags(&self) -> Quantity {
        self.ingredients
            .iter()
            .fold(Quantity::ZERO, |sum, i| sum + i.quantity)
    }
}

/// `Insufficient stock for {name} ({stock} available)` (no "bags" here, as on the web).
pub fn insufficient_ingredient(name: &str, stock: Quantity) -> String {
    format!(
        "Insufficient stock for {name} ({} available)",
        stock.to_db_text()
    )
}

/// Feed conversion for one active flock (`loadFeedDynamicData`'s efficiency):
/// all feed logged / (gain between the last two weighings × head count).
pub fn fcr(total_feed: Quantity, weights: &[Quantity], current_count: i64) -> String {
    let gain = match weights {
        [latest, previous, ..] => *latest - *previous,
        _ => Quantity::ZERO,
    };
    let value = if gain > Quantity::ZERO && current_count != 0 {
        total_feed.0 / (gain.0 * rust_decimal::Decimal::from(current_count))
    } else {
        rust_decimal::Decimal::ZERO
    };
    format!(
        "{:.2}",
        value.round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(s: &str) -> Quantity {
        Quantity::from_db_text(s).unwrap()
    }

    #[test]
    fn feed_categories_match_the_web() {
        assert!(is_feed_category(Some("FEED")));
        assert!(is_feed_category(Some(" feed ")));
        assert!(is_feed_category(Some("FEED_RAW")));
        assert!(!is_feed_category(Some("MEDICINE")));
        assert!(!is_feed_category(None));
    }

    #[test]
    fn low_stock_defaults_to_500() {
        assert!(is_low_stock(q("499"), None));
        assert!(!is_low_stock(q("500"), None));
        assert!(is_low_stock(q("4"), Some(q("5"))));
        assert!(!is_low_stock(q("0"), Some(q("-3"))));
    }

    #[test]
    fn feeding_form_and_server_checks() {
        let none = None;
        let inv = Some("i1".to_owned());
        assert_eq!(
            validate_feeding_form("", &inv, &none, q("1"))
                .unwrap_err()
                .to_string(),
            FORM_CHOOSE_FLOCK
        );
        assert_eq!(
            validate_feeding_form("b", &inv, &none, q("0"))
                .unwrap_err()
                .to_string(),
            FORM_ENTER_BAGS
        );
        assert_eq!(
            validate_feeding_form("b", &Some(String::new()), &none, q("1"))
                .unwrap_err()
                .to_string(),
            FORM_CHOOSE_FEED
        );
        let args = FeedingCreateArgs {
            id: "f".into(),
            batch_id: "b".into(),
            feed_type_id: Some(String::new()),
            formulation_id: Some("m".into()),
            amount_consumed: q("0.25"),
            log_date: "2026-12-21".into(),
            at: "2026-12-21T09:00:00.000Z".into(),
        };
        let (a, date) = args.clone().validate().unwrap();
        assert_eq!(a.feed_type_id, None);
        assert_eq!(date, "2026-12-21T00:00:00.000Z");
        let err = FeedingCreateArgs {
            formulation_id: None,
            ..args
        }
        .validate()
        .unwrap_err();
        assert_eq!(err.to_string(), SOURCE_REQUIRED);
    }

    #[test]
    fn stock_messages_read_like_the_web() {
        assert_eq!(
            insufficient_feed("Layer mash", q("2.50")),
            "Insufficient stock for Layer mash (2.5 bags available)"
        );
        assert_eq!(
            insufficient_ingredient("Maize", q("3")),
            "Insufficient stock for Maize (3 available)"
        );
    }

    #[test]
    fn mix_checks() {
        let ing = |id: &str, n: &str| IngredientArgs {
            id: format!("r-{id}"),
            inventory_id: id.into(),
            quantity: q(n),
        };
        let mix = FormulationCreateArgs {
            id: "m".into(),
            name: "  Starter mix ".into(),
            kind: FeedType::Starter,
            target_livestock: Some("POULTRY_BROILER".into()),
            ingredients: vec![ing("a", "2"), ing("b", "1.5")],
            at: "2026-12-21T09:00:00.000Z".into(),
        };
        assert!(mix.validate_form().is_ok());
        assert_eq!(mix.total_bags().to_db_text(), "3.5");
        assert_eq!(mix.clone().validate().unwrap().name, "Starter mix");

        let dup = FormulationCreateArgs {
            ingredients: vec![ing("a", "1"), ing("a", "2")],
            ..mix.clone()
        };
        assert_eq!(
            dup.validate_form().unwrap_err().to_string(),
            FORM_MIX_DUPLICATE
        );
        let zero = FormulationCreateArgs {
            ingredients: vec![ing("a", "0")],
            ..mix.clone()
        };
        assert_eq!(zero.validate_form().unwrap_err().to_string(), FORM_MIX_BAGS);
        assert_eq!(
            zero.validate().unwrap_err().to_string(),
            INGREDIENT_BAGS_REQUIRED
        );
        let unnamed = FormulationCreateArgs {
            name: " ".into(),
            ..mix
        };
        assert_eq!(
            unnamed.clone().validate_form().unwrap_err().to_string(),
            FORM_MIX_NAME
        );
        assert_eq!(unnamed.validate().unwrap_err().to_string(), NAME_REQUIRED);
    }

    #[test]
    fn fcr_uses_the_last_two_weighings() {
        assert_eq!(fcr(q("100"), &[q("1.5"), q("1.0")], 100), "2.00");
        assert_eq!(fcr(q("10"), &[q("1.2")], 100), "0.00");
        assert_eq!(fcr(q("10"), &[q("1.0"), q("1.2")], 100), "0.00");
        assert_eq!(fcr(q("7"), &[q("1.3"), q("1.0")], 9), "2.59");
    }
}
