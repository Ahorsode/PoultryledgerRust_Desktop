//! The Finance hub (`financial-transaction-actions.ts`, `expense-actions.ts`,
//! `lib/finance/ledger-allocation.ts`) and the costs it asks for
//! (`updateBatchFinancials`, `setHealthItemCost`).
//!
//! Money is worked out with decimals where the web uses JavaScript numbers and
//! `Math.round(x * 100) / 100`; both give the same cents for the values a form
//! can send.

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::money::Money;
use crate::DomainError;

pub const LEDGER_UNAUTHORIZED: &str = "Unauthorized: Missing Edit Finance Permission";
pub const EXPENSE_UNAUTHORIZED: &str = "Unauthorized: You do not have permission to log expenses";
pub const BATCH_COST_UNAUTHORIZED: &str = "Unauthorized: Finance edit required";
pub const HEALTH_COST_UNAUTHORIZED: &str = "Unauthorized: missing finance edit permission";
pub const AMOUNT_POSITIVE: &str = "Amount must be a positive number";
pub const CHOOSE_LEDGER_MODE: &str = "Choose percentage or amount allocation before submitting.";
pub const CHOOSE_EXPENSE_MODE: &str = "Choose an allocation method before submitting.";
pub const PERCENT_TOTAL: &str = "Allocation percentages must equal exactly 100%.";
pub const AMOUNT_TOTAL: &str = "Allocated amounts must match the base expense amount.";
pub const REVENUE_TOTAL: &str = "Allocated amounts must use the full revenue amount.";
pub const DUPLICATE_BATCH: &str = "Each batch can only appear once in an allocation.";
pub const INACTIVE_BATCH: &str = "One or more selected batches are no longer active.";
pub const SUPPLIER_NOT_FOUND: &str = "Selected supplier was not found";
pub const EXPENSE_FAILED: &str = "Failed to create expense";
pub const ALLOCATED_EXPENSE_FAILED: &str = "Failed to create allocated expense";
pub const TRANSACTION_FAILED: &str = "Failed to create transaction";
pub const SETTLE_FAILED: &str = "Failed to settle transaction";
pub const DELETE_FAILED: &str = "Failed to delete transaction";
pub const NOT_FOUND: &str = "Transaction not found";
pub const REASON_REQUIRED: &str = "A valid reason (minimum 5 characters) is required for deletion";
pub const BATCH_COST_FAILED: &str = "Failed to update financials";
pub const VALID_COST: &str = "Enter a valid cost";
pub const ITEM_NOT_FOUND: &str = "Item not found";

/// The `ExpenseCategory` enum.
pub const EXPENSE_CATEGORIES: [&str; 9] = [
    "FEED",
    "MEDICATION",
    "EQUIPMENT",
    "UTILITIES",
    "SALARY",
    "MAINTENANCE",
    "OTHER",
    "LIVESTOCK_PURCHASE",
    "TRANSPORT",
];

/// `normalizeCategory`: LABOR is SALARY; anything unknown is OTHER.
pub fn normalize_expense_category(category: &str) -> &'static str {
    let mapped = if category == "LABOR" {
        "SALARY"
    } else {
        category
    };
    EXPENSE_CATEGORIES
        .iter()
        .find(|c| **c == mapped)
        .copied()
        .unwrap_or("OTHER")
}

/// `mapLedgerCategoryToExpense`: the hub's labels to the expense enum.
pub fn ledger_category_to_expense(category: &str) -> &'static str {
    match category {
        "Feed Purchases" => "FEED",
        "Flock Vaccines & Medication" => "MEDICATION",
        "Day-Old Chicks Purchase" => "LIVESTOCK_PURCHASE",
        "Labor & Salaries" => "SALARY",
        "Utilities" => "UTILITIES",
        "Transport" => "TRANSPORT",
        "Equipment & Maintenance" | "Infrastructure & Setup" => "EQUIPMENT",
        _ => "OTHER",
    }
}

/// `EXPENSE_CATEGORY_LABELS`: how an expense reads in the hub's ledger.
pub fn expense_category_label(category: &str) -> String {
    match category {
        "FEED" => "Feed Purchases",
        "MEDICATION" => "Flock Vaccines & Medication",
        "EQUIPMENT" | "MAINTENANCE" => "Equipment & Maintenance",
        "UTILITIES" => "Utilities",
        "SALARY" => "Labor & Salaries",
        "OTHER" => "Other OpEx",
        "LIVESTOCK_PURCHASE" => "Day-Old Chicks Purchase",
        "TRANSPORT" => "Transport",
        "" => "Other OpEx",
        other => return other.to_string(),
    }
    .to_string()
}

/// `Math.round(x * 100) / 100` for the positive amounts a form sends.
pub fn round_money(v: Decimal) -> Decimal {
    v.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

fn cents(v: Decimal) -> Decimal {
    round_money(v)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AllocationMode {
    Percentage,
    Amount,
}

/// One row of "Split across flocks".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationInput {
    pub batch_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percentage: Option<Money>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<Money>,
}

/// An `expense_allocations` row before it gets its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedAllocation {
    pub batch_id: String,
    pub allocated_amount: Money,
    pub allocation_percentage: Option<Money>,
}

/// `prepareAllocations` in `expense-actions.ts`.
pub fn prepare_allocations(
    total: Money,
    mode: Option<AllocationMode>,
    inputs: &[AllocationInput],
) -> Result<Vec<PreparedAllocation>, DomainError> {
    let rows: Vec<(&str, Decimal, Decimal)> = inputs
        .iter()
        .filter(|a| !a.batch_id.is_empty())
        .map(|a| {
            (
                a.batch_id.as_str(),
                a.percentage.map_or(Decimal::ZERO, |m| m.0),
                a.amount.map_or(Decimal::ZERO, |m| m.0),
            )
        })
        .collect();
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let Some(mode) = mode else {
        return Err(DomainError::failed(CHOOSE_EXPENSE_MODE));
    };
    let total = total.0;
    match mode {
        AllocationMode::Percentage => {
            let percent_total: Decimal = rows.iter().map(|r| r.1).sum();
            if (percent_total - Decimal::ONE_HUNDRED).abs() > Decimal::new(1, 4) {
                return Err(DomainError::failed(PERCENT_TOTAL));
            }
            let mut allocated = Decimal::ZERO;
            let last = rows.len() - 1;
            Ok(rows
                .iter()
                .enumerate()
                .map(|(i, (batch, pct, _))| {
                    let amount = if i == last {
                        round_money(total - allocated)
                    } else {
                        round_money(total * pct / Decimal::ONE_HUNDRED)
                    };
                    allocated += cents(amount);
                    PreparedAllocation {
                        batch_id: batch.to_string(),
                        allocated_amount: Money(amount),
                        allocation_percentage: Some(Money(*pct)),
                    }
                })
                .collect())
        }
        AllocationMode::Amount => {
            let sum: Decimal = rows.iter().map(|r| cents(r.2)).sum();
            if sum != cents(total) {
                return Err(DomainError::failed(AMOUNT_TOTAL));
            }
            Ok(rows
                .iter()
                .map(|(batch, _, amount)| PreparedAllocation {
                    batch_id: batch.to_string(),
                    allocated_amount: Money(round_money(*amount)),
                    allocation_percentage: (total > Decimal::ZERO).then(|| {
                        Money(
                            (amount / total * Decimal::ONE_HUNDRED)
                                .round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero),
                        )
                    }),
                })
                .collect())
        }
    }
}

/// `resolveAllocationAmounts`: each flock's share in money.
pub fn resolve_allocation_amounts(
    total: Money,
    mode: AllocationMode,
    inputs: &[AllocationInput],
) -> Vec<(String, Decimal)> {
    match mode {
        AllocationMode::Amount => inputs
            .iter()
            .map(|r| {
                (
                    r.batch_id.clone(),
                    round_money(r.amount.map_or(Decimal::ZERO, |m| m.0)),
                )
            })
            .collect(),
        AllocationMode::Percentage => {
            let mut allocated = Decimal::ZERO;
            let last = inputs.len().saturating_sub(1);
            inputs
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let amount = if i == last {
                        round_money(total.0 - allocated)
                    } else {
                        round_money(
                            total.0 * r.percentage.map_or(Decimal::ZERO, |m| m.0)
                                / Decimal::ONE_HUNDRED,
                        )
                    };
                    allocated += amount;
                    (r.batch_id.clone(), amount)
                })
                .collect()
        }
    }
}

/// `encodeLedgerAllocation`: `[LEDGER_ALLOC:{"allocations":[…]})`, numbers as
/// JavaScript prints them.
pub fn encode_ledger_allocation(rows: &[(String, Decimal)]) -> String {
    let items: Vec<String> = rows
        .iter()
        .map(|(batch, amount)| {
            format!(
                r#"{{"batchId":{},"amount":{}}}"#,
                serde_json::to_string(batch).expect("a string serializes"),
                amount.normalize()
            )
        })
        .collect();
    format!(r#"[LEDGER_ALLOC:{{"allocations":[{}]}})"#, items.join(","))
}

const LEDGER_ALLOC_PREFIX: &str = "[LEDGER_ALLOC:";

/// `parseLedgerAllocation` with `stripLedgerAllocation`: the text before the tag
/// and each flock's amount. None when there is no readable tag.
pub fn parse_ledger_allocation(description: &str) -> Option<(String, Vec<(String, f64)>)> {
    let start = description.find(LEDGER_ALLOC_PREFIX)?;
    let json = &description[start + LEDGER_ALLOC_PREFIX.len()..];
    let end = json.find("})")?;
    let parsed: serde_json::Value = serde_json::from_str(&json[..=end]).ok()?;
    let rows = parsed
        .get("allocations")?
        .as_array()?
        .iter()
        .filter_map(|row| {
            let amount = row.get("amount");
            Some((
                row.get("batchId")?.as_str()?.to_string(),
                amount
                    .and_then(|a| a.as_f64().or_else(|| a.as_str()?.trim().parse().ok()))
                    .unwrap_or(0.0),
            ))
        })
        .collect();
    // The web also means to drop a trailing " |", but trims first, so it stays.
    Some((description[..start].trim().to_string(), rows))
}

/// `formatMoneyCode`: "GHS 1,200.00". The web groups digits in the currency's
/// home style; this always uses commas and a point.
pub fn format_money_code(amount: Money, currency: &str) -> String {
    let v = amount
        .0
        .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    let negative = v.is_sign_negative() && !v.is_zero();
    let text = format!("{:.2}", v.abs());
    let (whole, frac) = text.split_once('.').unwrap_or((&text, "00"));
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!(
        "{currency} {}{grouped}.{frac}",
        if negative { "-" } else { "" }
    )
}

/// `parseFinancialLogDate`: a `datetime-local` value ("2026-12-22T09:30"), read
/// in UTC as the web's server does, or any RFC 3339 time. Empty means "now".
pub fn parse_log_date(value: Option<&str>) -> Result<Option<String>, InvalidLogDate> {
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if let Some(t) = crate::time::normalize(v) {
        return Ok(Some(t));
    }
    let padded = match v.len() {
        16 => format!("{v}:00.000Z"),
        19 => format!("{v}.000Z"),
        _ => format!("{v}Z"),
    };
    crate::time::normalize(&padded)
        .map(Some)
        .ok_or(InvalidLogDate)
}

/// `parseFinancialLogDate`'s error; the actions turn it into their own failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidLogDate;

impl std::fmt::Display for InvalidLogDate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Please choose a valid financial log date.")
    }
}

impl std::error::Error for InvalidLogDate {}

/// The payment status the hub offers.
pub fn is_payment_status(s: &str) -> bool {
    matches!(s, "PAID" | "UNPAID" | "PARTIALLY_PAID")
}

// ---------------------------------------------------------------- mutations

/// `expense.create` (`createExpense`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseCreateArgs {
    pub id: String,
    pub amount: Money,
    /// As sent; normalised to the enum when applied.
    pub category: String,
    pub description: Option<String>,
    pub reference: Option<String>,
    /// As sent (`datetime-local` or RFC 3339); empty means the time of saving.
    pub expense_date: Option<String>,
    pub supplier_id: Option<String>,
    pub allocation_mode: Option<AllocationMode>,
    pub allocations: Vec<AllocationInput>,
    /// One id per allocation row, in order.
    pub allocation_ids: Vec<String>,
    pub at: String,
}

impl ExpenseCreateArgs {
    /// `[Ref: …] description`, as `createExpense` stores it.
    pub fn stored_description(&self) -> Option<String> {
        match self.reference.as_deref().filter(|r| !r.is_empty()) {
            Some(r) => Some(
                format!("[Ref: {r}] {}", self.description.as_deref().unwrap_or(""))
                    .trim()
                    .to_string(),
            )
            .filter(|d| !d.is_empty()),
            None => self.description.clone().filter(|d| !d.is_empty()),
        }
    }
}

/// `financial_transaction.create` (`createFinancialTransaction` without an
/// expense split: plain entries, and money in split across flocks).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerCreateArgs {
    pub id: String,
    /// REVENUE or EXPENSE.
    #[serde(rename = "type")]
    pub kind: String,
    pub category: String,
    pub amount: Money,
    pub payment_status: String,
    pub payment_method: String,
    pub reference_num: Option<String>,
    pub transaction_date: Option<String>,
    pub description: Option<String>,
    pub allocation_mode: Option<AllocationMode>,
    pub allocations: Vec<AllocationInput>,
    /// For the audit note's amount.
    pub currency: String,
    pub audit_id: String,
    pub at: String,
}

impl LedgerCreateArgs {
    /// The checks before the insert, and the stored description (with the
    /// encoded split for money in).
    pub fn prepared_description(&self) -> Result<Option<String>, DomainError> {
        if self.amount.0 <= Decimal::ZERO {
            return Err(DomainError::failed(AMOUNT_POSITIVE));
        }
        if self.allocations.is_empty() {
            return Ok(self.description.clone().filter(|d| !d.is_empty()));
        }
        let Some(mode) = self.allocation_mode else {
            return Err(DomainError::failed(CHOOSE_LEDGER_MODE));
        };
        if self.kind != "REVENUE" {
            // An expense split is stored as an expense (`expense.create`).
            return Err(DomainError::failed(TRANSACTION_FAILED));
        }
        let resolved = resolve_allocation_amounts(self.amount, mode, &self.allocations);
        let total: Decimal = resolved.iter().map(|r| r.1).sum();
        if cents(total) != cents(self.amount.0) {
            return Err(DomainError::failed(REVENUE_TOTAL));
        }
        let base = self.description.as_deref().map(str::trim).unwrap_or("");
        let encoded = encode_ledger_allocation(&resolved);
        let text = format!("{base}{}{encoded}", if base.is_empty() { "" } else { " " });
        Ok(Some(text.trim().to_string()).filter(|d| !d.is_empty()))
    }
}

/// `financial_transaction.settle` (`settleTransaction`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerSettleArgs {
    pub id: String,
    pub reference_num: Option<String>,
    pub currency: String,
    pub audit_id: String,
    pub at: String,
}

impl LedgerSettleArgs {
    /// `Fully settled on 12/22/2026 (ref: …)`: the server's `toLocaleDateString()`.
    pub fn settled_suffix(&self) -> String {
        let day = time_date(&self.at);
        match self.reference_num.as_deref().filter(|r| !r.is_empty()) {
            Some(r) => format!("Fully settled on {day} (ref: {r})"),
            None => format!("Fully settled on {day}"),
        }
    }
}

fn time_date(at: &str) -> String {
    // "2026-12-22T…" → "12/22/2026" (en-US, no leading zeros).
    let parts: Vec<&str> = at.get(..10).unwrap_or("").split('-').collect();
    match parts.as_slice() {
        [y, m, d] => format!(
            "{}/{}/{y}",
            m.trim_start_matches('0'),
            d.trim_start_matches('0')
        ),
        _ => at.to_string(),
    }
}

/// `financial_transaction.delete` (`deleteFinancialTransaction`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerDeleteArgs {
    pub id: String,
    pub reason: String,
    pub delete_log_id: String,
    pub audit_id: String,
    pub at: String,
}

impl LedgerDeleteArgs {
    pub fn validate(self) -> Result<Self, DomainError> {
        if self.reason.trim().chars().count() < 5 {
            return Err(DomainError::failed(REASON_REQUIRED));
        }
        Ok(self)
    }
}

/// One "Other costs" line on the flock cost prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherCost {
    pub label: String,
    pub amount: Money,
}

/// `batch.financials` (`updateBatchFinancials`): what a flock cost to buy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFinancialsArgs {
    pub id: String,
    pub actual_cost: Money,
    pub carriage_inward: Money,
    pub other_expenses: Vec<OtherCost>,
    /// Ids for the expenses it logs: up to two plus one per other cost.
    pub expense_ids: Vec<String>,
    pub at: String,
}

impl BatchFinancialsArgs {
    /// `initialCostOther`: the list as JSON, numbers as JavaScript prints them.
    pub fn other_json(&self) -> String {
        let items: Vec<String> = self
            .other_expenses
            .iter()
            .map(|o| {
                format!(
                    r#"{{"label":{},"amount":{}}}"#,
                    serde_json::to_string(&o.label).expect("a string serializes"),
                    o.amount.0.normalize()
                )
            })
            .collect();
        format!("[{}]", items.join(","))
    }

    /// The expenses it logs, before the batch name is known: (category, amount, label).
    /// Lines of zero are left out, as on the web.
    pub fn expense_lines(&self) -> Vec<(&'static str, Money, Option<&str>)> {
        let mut lines = vec![
            ("EQUIPMENT", self.actual_cost, None),
            ("MAINTENANCE", self.carriage_inward, None),
        ];
        lines.extend(
            self.other_expenses
                .iter()
                .map(|o| ("OTHER", o.amount, Some(o.label.as_str()))),
        );
        lines.retain(|l| l.1 .0 > Decimal::ZERO);
        lines
    }
}

/// `health_item.cost` (`setHealthItemCost`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthItemCostArgs {
    pub inventory_id: String,
    pub cost_per_unit: Money,
    /// Used when the purchase expense is new.
    pub expense_id: String,
    pub at: String,
}

/// `health_stock_expense.repair` (`repairMissingHealthStockExpenses`): the priced
/// health stock items that still have no purchase expense.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthExpenseRepairArgs {
    /// (inventory id, id for its new expense).
    pub items: Vec<(String, String)>,
    pub at: String,
}

pub const HEALTH_STOCK_COST_PREFIX: &str = "Health stock cost:";

/// `healthStockCostDescription`.
pub fn health_stock_cost_description(item_name: &str, qty: Decimal, unit: &str) -> String {
    format!(
        "{HEALTH_STOCK_COST_PREFIX} {item_name} ({} {unit})",
        qty.normalize()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(s: &str) -> Money {
        Money::from_db_text(s).unwrap()
    }

    fn alloc(batch: &str, pct: Option<&str>, amount: Option<&str>) -> AllocationInput {
        AllocationInput {
            batch_id: batch.into(),
            percentage: pct.map(m),
            amount: amount.map(m),
        }
    }

    #[test]
    fn categories_map_like_the_web() {
        assert_eq!(normalize_expense_category("LABOR"), "SALARY");
        assert_eq!(normalize_expense_category("Nonsense"), "OTHER");
        assert_eq!(
            ledger_category_to_expense("Infrastructure & Setup"),
            "EQUIPMENT"
        );
        assert_eq!(ledger_category_to_expense("Other CapEx"), "OTHER");
        assert_eq!(
            expense_category_label("MAINTENANCE"),
            "Equipment & Maintenance"
        );
        assert_eq!(expense_category_label("ODD"), "ODD");
    }

    #[test]
    fn percentage_splits_give_the_last_flock_the_remainder() {
        let rows = prepare_allocations(
            m("100"),
            Some(AllocationMode::Percentage),
            &[
                alloc("a", Some("33.33"), None),
                alloc("b", Some("33.33"), None),
                alloc("c", Some("33.34"), None),
            ],
        )
        .unwrap();
        let amounts: Vec<String> = rows
            .iter()
            .map(|r| r.allocated_amount.to_db_text())
            .collect();
        assert_eq!(amounts, ["33.33", "33.33", "33.34"]);
        let err = prepare_allocations(
            m("100"),
            Some(AllocationMode::Percentage),
            &[alloc("a", Some("50"), None)],
        )
        .unwrap_err();
        assert_eq!(err.to_string(), PERCENT_TOTAL);
    }

    #[test]
    fn amount_splits_must_add_up_and_record_their_share() {
        let rows = prepare_allocations(
            m("90"),
            Some(AllocationMode::Amount),
            &[alloc("a", None, Some("30")), alloc("b", None, Some("60"))],
        )
        .unwrap();
        assert_eq!(
            rows[0].allocation_percentage.unwrap().to_db_text(),
            "33.3333"
        );
        let err = prepare_allocations(
            m("90"),
            Some(AllocationMode::Amount),
            &[alloc("a", None, Some("30"))],
        )
        .unwrap_err();
        assert_eq!(err.to_string(), AMOUNT_TOTAL);
        let err = prepare_allocations(m("90"), None, &[alloc("a", None, Some("90"))]).unwrap_err();
        assert_eq!(err.to_string(), CHOOSE_EXPENSE_MODE);
        assert!(prepare_allocations(m("90"), None, &[]).unwrap().is_empty());
    }

    #[test]
    fn money_in_splits_are_written_into_the_description() {
        let a = LedgerCreateArgs {
            id: "t".into(),
            kind: "REVENUE".into(),
            category: "Broiler Sales".into(),
            amount: m("100"),
            payment_status: "PAID".into(),
            payment_method: "Cash".into(),
            reference_num: None,
            transaction_date: None,
            description: Some("March".into()),
            allocation_mode: Some(AllocationMode::Percentage),
            allocations: vec![alloc("a", Some("50"), None), alloc("b", Some("50"), None)],
            currency: "GHS".into(),
            audit_id: "x".into(),
            at: "2026-12-22T09:00:00.000Z".into(),
        };
        assert_eq!(
            a.prepared_description().unwrap().unwrap(),
            r#"March [LEDGER_ALLOC:{"allocations":[{"batchId":"a","amount":50},{"batchId":"b","amount":50}]})"#
        );
        let b = LedgerCreateArgs {
            amount: m("0"),
            ..a.clone()
        };
        assert_eq!(
            b.prepared_description().unwrap_err().to_string(),
            AMOUNT_POSITIVE
        );
        let c = LedgerCreateArgs {
            allocation_mode: None,
            ..a
        };
        assert_eq!(
            c.prepared_description().unwrap_err().to_string(),
            CHOOSE_LEDGER_MODE
        );
    }

    #[test]
    fn helpers_print_like_the_web() {
        assert_eq!(format_money_code(m("1234567.5"), "GHS"), "GHS 1,234,567.50");
        assert_eq!(format_money_code(m("12"), "USD"), "USD 12.00");
        assert_eq!(
            parse_log_date(Some("2026-12-22T09:30")),
            Ok(Some("2026-12-22T09:30:00.000Z".into()))
        );
        assert_eq!(parse_log_date(Some("")), Ok(None));
        assert!(parse_log_date(Some("nope")).is_err());
        let s = LedgerSettleArgs {
            id: "t".into(),
            reference_num: Some("MM1".into()),
            currency: "GHS".into(),
            audit_id: "a".into(),
            at: "2026-02-05T10:00:00.000Z".into(),
        };
        assert_eq!(s.settled_suffix(), "Fully settled on 2/5/2026 (ref: MM1)");
        assert_eq!(
            health_stock_cost_description("Gumboro", Decimal::new(250, 1), "doses"),
            "Health stock cost: Gumboro (25 doses)"
        );
    }

    #[test]
    fn flock_costs_log_only_the_lines_above_zero() {
        let a = BatchFinancialsArgs {
            id: "b".into(),
            actual_cost: m("0.001"),
            carriage_inward: m("0"),
            other_expenses: vec![OtherCost {
                label: "Loading".into(),
                amount: m("20"),
            }],
            expense_ids: vec![],
            at: String::new(),
        };
        let lines = a.expense_lines();
        assert_eq!(
            lines.iter().map(|l| l.0).collect::<Vec<_>>(),
            ["EQUIPMENT", "OTHER"]
        );
        assert_eq!(a.other_json(), r#"[{"label":"Loading","amount":20}]"#);
    }
}
