//! The stock screen's rules, from `inventory-actions.ts`: what
//! `createInventoryItem` logs as an expense and adds to a supplier's
//! balance, `updateInventoryItem` and `deleteInventoryItem`. The arguments
//! for creating an item are `feed::InventoryCreateArgs`, which the feed
//! screen also uses.

use serde::{Deserialize, Serialize};

use crate::money::{Money, Quantity};
use crate::DomainError;

pub const ITEM_UPDATE_FAILED: &str = "Failed to update item";
pub const ITEM_DELETE_FAILED: &str = "Failed to delete item";
pub const ITEM_NOT_FOUND: &str = "Item not found";
pub const SUPPLIER_NOT_FOUND: &str = "Selected supplier was not found";
pub const REASON_REQUIRED: &str = "A valid reason is required for deletion";

/// `HEALTH_INVENTORY_CATEGORIES`.
pub const HEALTH_INVENTORY_CATEGORIES: [&str; 8] = [
    "MEDICINE",
    "MEDICATION",
    "MEDICATIONS",
    "VETERINARY",
    "HEALTH",
    "VACCINE",
    "VACCINATION",
    "VACCINES",
];

pub fn is_health_category(category: Option<&str>) -> bool {
    let upper = category.unwrap_or_default().to_uppercase();
    HEALTH_INVENTORY_CATEGORIES.contains(&upper.as_str())
}

/// `normalizeHealthInventoryInput`: health stock used once always holds 1.
pub fn normalized_stock(
    category: Option<&str>,
    usage_type: Option<&str>,
    stock: Quantity,
) -> Quantity {
    if is_health_category(category) && usage_type == Some("ONE_TIME") {
        Money(1.into())
    } else {
        stock
    }
}

/// The expense category of a purchase. Like the web this compares the
/// category exactly, so a vaccine is filed under "OTHER".
pub fn purchase_expense_category(category: Option<&str>) -> &'static str {
    match category {
        Some("FEED") => "FEED",
        Some("MEDICINE") => "MEDICATION",
        _ => "OTHER",
    }
}

/// `Inventory Purchase: {name} ({stock} {unit})`.
pub fn purchase_description(name: &str, stock: Quantity, unit: &str) -> String {
    format!("Inventory Purchase: {name} ({} {unit})", stock.to_db_text())
}

/// What a new item costs, what is logged as paid now, and what is added to
/// the supplier's balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurchaseMoney {
    pub paid_now: Money,
    pub debt: Money,
}

/// `createInventoryItem`'s sums. "full" logs the whole cost; anything else
/// logs what was paid. A balance is only owed with a supplier on "installments"
/// or "none".
pub fn purchase_money(
    stock: Quantity,
    cost_per_unit: Option<Money>,
    payment_plan: Option<&str>,
    amount_paid: Option<Money>,
    has_supplier: bool,
) -> PurchaseMoney {
    let total = Money(stock.0 * cost_per_unit.unwrap_or(Money::ZERO).0);
    let paid = amount_paid.unwrap_or(Money::ZERO);
    let paid_now = if payment_plan == Some("full") {
        total
    } else {
        paid
    };
    let owes = has_supplier && matches!(payment_plan, Some("installments") | Some("none"));
    let debt = if owes {
        Money(total.0 - paid.0)
    } else {
        Money::ZERO
    };
    PurchaseMoney {
        paid_now,
        debt: if debt.0 > Money::ZERO.0 {
            debt
        } else {
            Money::ZERO
        },
    }
}

/// `inventory.update`: the fields the stock form sends. As on the web, a cost
/// or supplier left empty keeps the one saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryUpdateArgs {
    pub id: String,
    pub item_name: String,
    pub stock_level: Quantity,
    pub unit: String,
    pub category: Option<String>,
    pub cost_per_unit: Option<Money>,
    pub supplier_id: Option<String>,
    pub usage_type: Option<String>,
    /// For the health stock cost expense, when one is written.
    pub expense_id: String,
    pub at: String,
}

/// `inventory.delete`: soft delete with a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryDeleteArgs {
    pub id: String,
    pub reason: String,
    pub delete_log_id: String,
    pub at: String,
}

impl InventoryDeleteArgs {
    pub fn validate(mut self) -> Result<Self, DomainError> {
        if self.reason.trim().chars().count() < 5 {
            return Err(DomainError::invalid("reason", REASON_REQUIRED));
        }
        self.reason = self.reason.trim().to_owned();
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(s: &str) -> Money {
        Money::from_db_text(s).unwrap()
    }

    #[test]
    fn one_time_health_stock_holds_one() {
        assert_eq!(
            normalized_stock(Some("vaccine"), Some("ONE_TIME"), m("40")),
            m("1")
        );
        assert_eq!(
            normalized_stock(Some("VACCINE"), Some("QUANTITY"), m("40")),
            m("40")
        );
        assert_eq!(
            normalized_stock(Some("FEED"), Some("ONE_TIME"), m("40")),
            m("40")
        );
    }

    #[test]
    fn purchases_log_what_was_paid_and_owe_the_rest() {
        let full = purchase_money(m("10"), Some(m("25.5")), Some("full"), None, true);
        assert_eq!(
            full,
            PurchaseMoney {
                paid_now: m("255"),
                debt: Money::ZERO
            }
        );
        let part = purchase_money(
            m("10"),
            Some(m("25")),
            Some("installments"),
            Some(m("100")),
            true,
        );
        assert_eq!(
            part,
            PurchaseMoney {
                paid_now: m("100"),
                debt: m("150")
            }
        );
        let none = purchase_money(m("10"), Some(m("25")), Some("none"), None, true);
        assert_eq!(
            none,
            PurchaseMoney {
                paid_now: Money::ZERO,
                debt: m("250")
            }
        );
        let no_supplier = purchase_money(m("10"), Some(m("25")), Some("none"), None, false);
        assert_eq!(no_supplier.debt, Money::ZERO);
        let feed_screen = purchase_money(m("10"), None, None, None, false);
        assert_eq!(
            feed_screen,
            PurchaseMoney {
                paid_now: Money::ZERO,
                debt: Money::ZERO
            }
        );
        let overpaid = purchase_money(
            m("2"),
            Some(m("5")),
            Some("installments"),
            Some(m("50")),
            true,
        );
        assert_eq!(overpaid.debt, Money::ZERO);
    }

    #[test]
    fn purchase_text_and_category_follow_the_web() {
        assert_eq!(
            purchase_description("Layer mash", m("2.50"), "bags"),
            "Inventory Purchase: Layer mash (2.5 bags)"
        );
        assert_eq!(purchase_expense_category(Some("MEDICINE")), "MEDICATION");
        assert_eq!(purchase_expense_category(Some("VACCINE")), "OTHER");
        assert_eq!(purchase_expense_category(Some("feed")), "OTHER");
        assert!(is_health_category(Some("Vaccines")));
    }

    #[test]
    fn deleting_needs_a_reason() {
        let args = |reason: &str| InventoryDeleteArgs {
            id: "i".into(),
            reason: reason.into(),
            delete_log_id: "d".into(),
            at: "t".into(),
        };
        assert_eq!(
            args(" oops ").validate().unwrap_err().to_string(),
            REASON_REQUIRED
        );
        assert_eq!(
            args("  wrong item ").validate().unwrap().reason,
            "wrong item"
        );
    }
}
