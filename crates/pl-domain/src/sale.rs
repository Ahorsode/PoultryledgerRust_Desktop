//! Sales: `createOrder`, `updateOrderStatus` (`order-actions.ts`),
//! `recordPayment` (`payment-actions.ts`) and the helpers in `src/lib/sales/`.
//! The store looks up stock and prices; every rule about them is here.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::access::AuthContext;
use crate::finance::{format_money_code, round_money};
use crate::money::{Money, Quantity};
use crate::{DomainError, Role};

pub const SALE_UNAUTHORIZED: &str = "Unauthorized: Missing sales entry permission";
pub const ITEM_REQUIRED: &str = "At least one sale item is required";
pub const QUANTITY_WHOLE: &str = "Quantity sold must be a positive whole number";
pub const STOCK_NOT_AVAILABLE: &str = "Selected inventory item is not available";
pub const BATCH_NOT_AVAILABLE: &str = "Selected livestock batch is not available";
pub const CUSTOM_NEEDS_MANAGER: &str =
    "Workers cannot record custom sale items without an approved base product";
pub const ORDER_FAILED: &str = "Failed to create order";
pub const STATUS_FAILED: &str = "Failed to update status";
pub const CASHIER_PAID: &str = "Cashiers cannot modify paid orders";
pub const PAYMENT_UNAUTHORIZED: &str = "Unauthorized: Only finance staff can record payments";
pub const PAYMENT_AMOUNT: &str = "Invalid payment amount";
pub const PAYMENT_FAILED: &str = "Failed to record payment";
pub const PAYMENT_TOO_MUCH: &str = "Payment amount exceeds customer balance";
pub const CUSTOMER_NOT_FOUND: &str = "Customer not found";
pub const ORDER_NOT_FOUND: &str = "Order not found";
/// The ledger line for an order whose items have no summary.
pub const DEFAULT_SUMMARY: &str = "Farm-gate sale";

/// `basePriceSource` of an egg item priced by its category.
pub const SOURCE_CATEGORY: &str = "egg_category.sellingPrice";
pub const SOURCE_COST: &str = "inventory.costPerUnit";
pub const SOURCE_BATCH: &str = "batch.initialCostActual / batch.initialCount";
pub const SOURCE_MANUAL: &str = "manual.manager_override";

/// `MONEY_EPSILON`: sums a pesewa apart count as equal.
fn epsilon() -> Decimal {
    Decimal::new(1, 2)
}

/// `isBalanced` / `moneyBalances`.
pub fn balances(expected: Decimal, actual: Decimal) -> bool {
    (round_money(expected) - round_money(actual)).abs() <= epsilon()
}

// ---------------------------------------------------------------- arguments

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EggUnit {
    #[default]
    Crate,
    Egg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiscountType {
    #[default]
    Flat,
    Percent,
    /// Free units on top; the amount is their money value.
    Item,
}

impl DiscountType {
    pub fn as_str(self) -> &'static str {
        match self {
            DiscountType::Flat => "flat",
            DiscountType::Percent => "percent",
            DiscountType::Item => "item",
        }
    }

    /// `sales_settings.default_discount_type`: anything but flat or percent is "item".
    pub fn from_setting(text: Option<&str>) -> Self {
        match text {
            Some("flat") => DiscountType::Flat,
            Some("percent") => DiscountType::Percent,
            _ => DiscountType::Item,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleItemArgs {
    /// The order item's id.
    pub id: String,
    pub description: String,
    /// Crates (or eggs) for eggs, birds for a flock; free units included.
    pub quantity: Quantity,
    /// Per crate (or egg), or per bird.
    pub unit_price: Money,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inventory_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub livestock_id: Option<String>,
    /// "fifo" or "batch".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub egg_allocation_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub egg_batch_id: Option<String>,
    #[serde(default)]
    pub egg_quantity_unit: EggUnit,
    #[serde(default)]
    pub line_discount_amount: Money,
    #[serde(default)]
    pub line_discount_type: DiscountType,
}

impl SaleItemArgs {
    pub fn inventory(&self) -> Option<&str> {
        self.inventory_id.as_deref().filter(|s| !s.is_empty())
    }

    pub fn livestock(&self) -> Option<&str> {
        self.livestock_id.as_deref().filter(|s| !s.is_empty())
    }

    pub fn from_one_flock(&self) -> bool {
        self.egg_allocation_mode.as_deref() == Some("batch")
    }

    /// The flock the eggs must come from, if one was picked.
    pub fn egg_batch(&self) -> Option<&str> {
        self.egg_batch_id
            .as_deref()
            .filter(|s| self.from_one_flock() && !s.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderCreateArgs {
    pub id: String,
    pub audit_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub customer_id: Option<String>,
    #[serde(default)]
    pub discount_amount: Money,
    /// Missing means the full total.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_cash_received: Option<Money>,
    /// The `datetime-local` value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_date: Option<String>,
    pub payment_method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_account_name: Option<String>,
    /// The answer to "Hand over the goods now?", when it was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub complete_now: Option<bool>,
    /// The farm's currency, stored on the order and used in messages.
    pub currency: String,
    pub items: Vec<SaleItemArgs>,
    pub at: String,
}

fn trimmed(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

impl OrderCreateArgs {
    pub fn customer(&self) -> Option<&str> {
        self.customer_id.as_deref().filter(|s| !s.is_empty())
    }

    pub fn reference(&self) -> Option<&str> {
        trimmed(&self.payment_reference)
    }

    pub fn account_name(&self) -> Option<&str> {
        trimmed(&self.payment_account_name)
    }

    /// The checks `createOrder` makes before it touches the database. Returns
    /// the payment method in its stored form.
    pub fn check(&self, ctx: &AuthContext) -> Result<PaymentMethod, DomainError> {
        if !can_record_sale(ctx) {
            return Err(DomainError::unauthorized(SALE_UNAUTHORIZED));
        }
        if self.items.is_empty() {
            return Err(DomainError::failed(ITEM_REQUIRED));
        }
        let method = PaymentMethod::normalize(&self.payment_method);
        if method == PaymentMethod::MobileMoney {
            if self.reference().is_none() {
                return Err(DomainError::invalid(
                    "paymentReference",
                    "MoMo phone number is required",
                ));
            }
            if self.account_name().is_none() {
                return Err(DomainError::invalid(
                    "paymentAccountName",
                    "MoMo account holder name is required",
                ));
            }
        }
        if method == PaymentMethod::Credit && self.customer().is_none() {
            return Err(DomainError::invalid(
                "customerId",
                "Credit sales require a saved customer",
            ));
        }
        Ok(method)
    }
}

/// `updateOrderStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderStatusArgs {
    pub id: String,
    pub status: String,
    pub at: String,
}

/// `recordPayment`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentRecordArgs {
    pub customer_id: String,
    pub amount: Money,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_id: Option<String>,
    /// The `datetime-local` value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_date: Option<String>,
    pub at: String,
}

// ---------------------------------------------------------------- who may do what

/// `hasPermission(…, 'EDIT_SALES')`, or a worker selling at fixed prices.
pub fn can_record_sale(ctx: &AuthContext) -> bool {
    can_override_price(ctx) || ctx.permissions.can_edit_sales || ctx.role == Role::Worker
}

/// `PRICE_OVERRIDE_ROLES`.
pub fn can_override_price(ctx: &AuthContext) -> bool {
    matches!(ctx.role, Role::Owner | Role::Manager)
}

/// The roles the sales page shows "Record payment" to.
pub fn sees_record_payment(ctx: &AuthContext) -> bool {
    matches!(
        ctx.role,
        Role::Owner | Role::Accountant | Role::FinanceOfficer | Role::Cashier
    )
}

/// The roles `recordPayment` accepts, which are not the same ones.
pub fn can_record_payment(ctx: &AuthContext) -> bool {
    matches!(
        ctx.role,
        Role::Accountant | Role::Owner | Role::FinanceOfficer | Role::Manager
    )
}

// ---------------------------------------------------------------- payment

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentMethod {
    Cash,
    MobileMoney,
    BankTransfer,
    Credit,
}

impl PaymentMethod {
    /// `normalizeSalePaymentMethod`: anything unknown is cash.
    pub fn normalize(text: &str) -> Self {
        let joined = text
            .trim()
            .to_uppercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("_");
        match joined.as_str() {
            "MOBILE_MONEY" => PaymentMethod::MobileMoney,
            "BANK_TRANSFER" => PaymentMethod::BankTransfer,
            "CREDIT" => PaymentMethod::Credit,
            _ => PaymentMethod::Cash,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PaymentMethod::Cash => "CASH",
            PaymentMethod::MobileMoney => "MOBILE_MONEY",
            PaymentMethod::BankTransfer => "BANK_TRANSFER",
            PaymentMethod::Credit => "CREDIT",
        }
    }
}

/// `derivePaymentStatus`: PAID, PARTIALLY_PAID or UNPAID.
pub fn payment_status(total: Decimal, received: Decimal) -> &'static str {
    let outstanding = round_money((total - received).max(Decimal::ZERO));
    if outstanding <= epsilon() {
        "PAID"
    } else if received > epsilon() {
        "PARTIALLY_PAID"
    } else {
        "UNPAID"
    }
}

/// Whether the money received covers the total.
pub fn is_paid(total: Decimal, received: Decimal) -> bool {
    received + epsilon() >= total
}

/// `Payment amount exceeds customer balance`, to the pesewa.
pub fn exceeds_balance(amount: Decimal, balance: Decimal) -> bool {
    amount - balance > epsilon()
}

// ---------------------------------------------------------------- eggs

/// `isEggInventoryCategory`.
pub fn is_egg_category(category: Option<&str>) -> bool {
    matches!(
        category.unwrap_or_default().to_uppercase().as_str(),
        "EGG" | "EGGS" | "EGG_STOCK" | "EGG_INVENTORY"
    )
}

/// `isUnsortedEggInventory`: such an item sells eggs of any size.
pub fn is_unsorted(item_name: &str, category_name: Option<&str>) -> bool {
    let name = item_name.to_lowercase();
    name.contains("unsorted")
        || name == "eggs"
        || category_name
            .unwrap_or_default()
            .to_lowercase()
            .contains("unsorted")
}

/// `allocateLineRevenueByBatch`: a line's money by eggs taken from each flock;
/// the last flock takes the rounding.
pub fn revenue_by_batch(
    line_total: Decimal,
    eggs: &[(String, i64)],
) -> Vec<(String, i64, Decimal)> {
    let total: i64 = eggs.iter().map(|(_, n)| n).sum();
    if line_total <= Decimal::ZERO || total <= 0 {
        return Vec::new();
    }
    let mut allocated = Decimal::ZERO;
    eggs.iter()
        .enumerate()
        .map(|(i, (batch, n))| {
            let share = if i + 1 == eggs.len() {
                round_money(line_total - allocated)
            } else {
                round_money(line_total * Decimal::from(*n) / Decimal::from(total))
            };
            allocated += share;
            (batch.clone(), *n, share)
        })
        .collect()
}

// ---------------------------------------------------------------- pricing

/// What the farm's records say about the thing being sold (`getAuthoritativeSaleItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseItem {
    pub description: String,
    /// Per crate for stock, per bird for a flock.
    pub unit_price: Decimal,
    pub price_source: &'static str,
    pub inventory_id: Option<String>,
    pub livestock_id: Option<String>,
    /// None: no limit (a custom item).
    pub available: Option<Decimal>,
}

/// Who is selling, and the farm's sales settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaleRules {
    pub can_override_price: bool,
    pub can_discount_lines: bool,
    /// The only discount a worker can give.
    pub worker_discount: DiscountType,
    pub eggs_per_crate: i64,
}

impl SaleRules {
    pub fn new(
        ctx: &AuthContext,
        allow_worker_discounts: bool,
        worker_discount: DiscountType,
        eggs_per_crate: i64,
    ) -> Self {
        let can_override_price = can_override_price(ctx);
        Self {
            can_override_price,
            can_discount_lines: can_override_price
                || (ctx.role == Role::Worker && allow_worker_discounts),
            worker_discount,
            eggs_per_crate,
        }
    }

    fn per_egg(&self, price: Decimal) -> Decimal {
        if self.eggs_per_crate > 0 {
            price / Decimal::from(self.eggs_per_crate)
        } else {
            price
        }
    }
}

/// One line as it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleLine {
    pub id: String,
    pub description: String,
    /// Eggs or birds.
    pub quantity: i64,
    pub unit_price: Decimal,
    pub base_unit_price: Decimal,
    pub price_source: &'static str,
    pub total: Decimal,
    pub discount: Decimal,
    pub discount_type: DiscountType,
    pub inventory_id: Option<String>,
    pub livestock_id: Option<String>,
    pub egg_allocation_mode: Option<String>,
    pub egg_batch_id: Option<String>,
}

/// The quantity in stock units: eggs for a stock item, as typed otherwise.
pub fn stock_quantity(item: &SaleItemArgs, eggs_per_crate: i64) -> Result<i64, DomainError> {
    let q = item.quantity.0;
    let q = if item.inventory().is_some() && item.egg_quantity_unit == EggUnit::Crate {
        q * Decimal::from(eggs_per_crate)
    } else {
        q
    };
    let whole = q > Decimal::ZERO && q.fract().is_zero() && q <= Decimal::from(i32::MAX);
    whole
        .then(|| q.normalize().to_string().parse().ok())
        .flatten()
        .ok_or_else(|| DomainError::failed(QUANTITY_WHOLE))
}

/// `computeLineDiscount`, and the capped giveaway of `createOrder`.
fn line_discount(subtotal: Decimal, amount: Decimal, kind: DiscountType) -> Decimal {
    let wanted = match kind {
        DiscountType::Percent => subtotal * amount / Decimal::ONE_HUNDRED,
        DiscountType::Flat | DiscountType::Item => amount,
    };
    if subtotal <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    wanted.max(Decimal::ZERO).min(subtotal)
}

/// Prices one line the way `createOrder` does.
pub fn price_line(
    item: &SaleItemArgs,
    quantity: i64,
    base: BaseItem,
    rules: &SaleRules,
) -> Result<SaleLine, DomainError> {
    let name = &base.description;
    let is_stock = base.inventory_id.is_some();
    if !rules.can_override_price && !is_stock && base.livestock_id.is_none() {
        return Err(DomainError::failed(CUSTOM_NEEDS_MANAGER));
    }
    if let Some(available) = base.available.filter(|a| Decimal::from(quantity) > *a) {
        return Err(DomainError::failed(format!(
            "Not enough stock for {name}. Available: {}",
            available.normalize()
        )));
    }
    if !rules.can_override_price && base.livestock_id.is_some() && base.unit_price <= Decimal::ZERO
    {
        return Err(DomainError::failed(format!(
            "{name} needs an owner or manager to configure its base sale price first"
        )));
    }

    let asked = item.unit_price.0;
    let enter_price = || DomainError::failed(format!("Enter a sale price for {name}"));
    let unit_price = if is_stock {
        if !rules.can_override_price && base.price_source == SOURCE_CATEGORY {
            round_money(rules.per_egg(base.unit_price))
        } else {
            let per_egg = match item.egg_quantity_unit {
                EggUnit::Crate => rules.per_egg(asked),
                EggUnit::Egg => asked,
            };
            if per_egg <= Decimal::ZERO {
                return Err(enter_price());
            }
            per_egg
        }
    } else if rules.can_override_price {
        if asked <= Decimal::ZERO {
            return Err(enter_price());
        }
        asked
    } else {
        base.unit_price
    };

    let subtotal = round_money(Decimal::from(quantity) * unit_price);
    let (kind, amount) = if !rules.can_discount_lines {
        (DiscountType::Flat, Decimal::ZERO)
    } else if !rules.can_override_price {
        (rules.worker_discount, item.line_discount_amount.0)
    } else {
        (item.line_discount_type, item.line_discount_amount.0)
    };
    let discount = line_discount(subtotal, amount, kind);
    if kind == DiscountType::Item && discount > Decimal::ZERO && discount >= subtotal {
        return Err(DomainError::failed(format!(
            "Giveaway for {name} cannot cover the entire sale — keep at least one paid unit"
        )));
    }

    let base_unit = if is_stock {
        rules.per_egg(base.unit_price)
    } else {
        base.unit_price
    };
    Ok(SaleLine {
        id: item.id.clone(),
        description: if name.is_empty() {
            "Sale Item".into()
        } else {
            name.clone()
        },
        quantity,
        unit_price: round_money(unit_price),
        base_unit_price: round_money(base_unit),
        price_source: base.price_source,
        total: round_money(subtotal - discount),
        discount: round_money(discount),
        discount_type: kind,
        inventory_id: base.inventory_id,
        livestock_id: base.livestock_id,
        egg_allocation_mode: item.egg_allocation_mode.clone().filter(|m| !m.is_empty()),
        egg_batch_id: item.egg_batch().map(str::to_owned),
    })
}

/// The order's sums and what they mean for its status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderTotals {
    pub subtotal: Decimal,
    pub discount: Decimal,
    pub total: Decimal,
    pub cash: Decimal,
    pub is_paid: bool,
    /// Added to the customer's balance.
    pub outstanding: Decimal,
    /// The goods leave now.
    pub complete: bool,
}

pub fn order_totals(
    a: &OrderCreateArgs,
    method: PaymentMethod,
    lines: &[SaleLine],
    can_override_price: bool,
) -> Result<OrderTotals, DomainError> {
    let subtotal = round_money(lines.iter().map(|l| l.total).sum());
    let discount = if can_override_price {
        round_money(a.discount_amount.0)
    } else {
        Decimal::ZERO
    };
    if discount < Decimal::ZERO || discount > subtotal {
        return Err(DomainError::failed(
            "Discount must be between 0 and the subtotal",
        ));
    }
    let total = round_money(subtotal - discount);
    let cash = round_money(a.total_cash_received.map_or(total, |c| c.0));
    if cash < Decimal::ZERO {
        return Err(DomainError::failed(
            "Total cash received cannot be negative",
        ));
    }
    let is_credit = method == PaymentMethod::Credit;
    let walk_in = a.customer().is_none();
    let amount = || format_money_code(Money(total), &a.currency);
    if walk_in && is_credit {
        return Err(DomainError::failed(
            "Walk-in customers cannot use credit sales",
        ));
    }
    if walk_in && !balances(total, cash) {
        return Err(DomainError::failed(format!(
            "Walk-in sales must be paid in full: {}",
            amount()
        )));
    }
    if !is_credit && !can_override_price && !balances(total, cash) {
        return Err(DomainError::failed(format!(
            "Cash received must match the locked sale total of {}",
            amount()
        )));
    }
    let outstanding = round_money((total - cash).max(Decimal::ZERO));
    let asks_first = is_credit || outstanding > epsilon();
    Ok(OrderTotals {
        subtotal,
        discount,
        total,
        cash,
        is_paid: is_paid(total, cash),
        outstanding,
        complete: a.complete_now == Some(true) || !asks_first,
    })
}

/// "60 x Eggs (Unsorted), 2 x Layers", for the ledger.
pub fn order_summary<'a>(items: impl Iterator<Item = (i64, &'a str)>) -> String {
    let text = items
        .map(|(n, what)| format!("{n} x {what}"))
        .collect::<Vec<_>>()
        .join(", ");
    if text.is_empty() {
        DEFAULT_SUMMARY.into()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::Permissions;

    fn d(s: &str) -> Decimal {
        Money::from_db_text(s).unwrap().0
    }

    fn ctx(role: Role) -> AuthContext {
        AuthContext {
            user_id: "u".into(),
            farm_id: "f".into(),
            role,
            is_farm_owner: role == Role::Owner,
            membership_role: None,
            permissions: Permissions::default(),
        }
    }

    fn eggs(quantity: &str, price: &str) -> SaleItemArgs {
        SaleItemArgs {
            id: "l1".into(),
            description: "Eggs".into(),
            quantity: Money(d(quantity)),
            unit_price: Money(d(price)),
            inventory_id: Some("i1".into()),
            livestock_id: None,
            egg_allocation_mode: Some("fifo".into()),
            egg_batch_id: Some("b1".into()),
            egg_quantity_unit: EggUnit::Crate,
            line_discount_amount: Money::ZERO,
            line_discount_type: DiscountType::Flat,
        }
    }

    fn egg_base(price: &str, source: &'static str) -> BaseItem {
        BaseItem {
            description: "Eggs".into(),
            unit_price: d(price),
            price_source: source,
            inventory_id: Some("i1".into()),
            livestock_id: None,
            available: Some(d("90")),
        }
    }

    fn rules(role: Role) -> SaleRules {
        SaleRules::new(&ctx(role), true, DiscountType::Item, 30)
    }

    fn order(cash: Option<&str>, method: &str, customer: Option<&str>) -> OrderCreateArgs {
        OrderCreateArgs {
            id: "o1".into(),
            audit_id: "a1".into(),
            customer_id: customer.map(Into::into),
            discount_amount: Money::ZERO,
            total_cash_received: cash.map(|c| Money(d(c))),
            order_date: None,
            payment_method: method.into(),
            payment_reference: None,
            payment_account_name: None,
            complete_now: None,
            currency: "GHS".into(),
            items: vec![eggs("1", "40")],
            at: "2026-12-22T09:00:00.000Z".into(),
        }
    }

    #[test]
    fn crates_become_eggs_and_only_whole_units_sell() {
        assert_eq!(stock_quantity(&eggs("2", "1"), 30), Ok(60));
        // Half a crate of 30 is 15 whole eggs.
        assert_eq!(stock_quantity(&eggs("0.5", "1"), 30), Ok(15));
        for bad in ["0", "-1", "0.01"] {
            assert!(stock_quantity(&eggs(bad, "1"), 30).is_err(), "{bad}");
        }
        let mut birds = eggs("2", "1");
        birds.inventory_id = None;
        assert_eq!(stock_quantity(&birds, 30), Ok(2));
    }

    #[test]
    fn owners_price_the_crate_and_the_line_keeps_the_full_sum() {
        // 40 / 30 is 1.333…; the line still totals 40, the egg shows 1.33.
        let line = price_line(
            &eggs("1", "40"),
            30,
            egg_base("35", SOURCE_CATEGORY),
            &rules(Role::Owner),
        )
        .unwrap();
        assert_eq!(line.total, d("40"));
        assert_eq!(line.unit_price, d("1.33"));
        assert_eq!(line.base_unit_price, d("1.17"));
        // An unpicked flock is not stored for oldest-first sales.
        assert_eq!(line.egg_batch_id, None);
    }

    #[test]
    fn workers_sell_at_the_set_price_rounded_per_egg() {
        // The web rounds the set price per egg first, so 40 a crate totals 39.90.
        let line = price_line(
            &eggs("1", "99"),
            30,
            egg_base("40", SOURCE_CATEGORY),
            &rules(Role::Worker),
        )
        .unwrap();
        assert_eq!(line.total, d("39.9"));
        // Without a set price they enter one.
        let base = egg_base("40", SOURCE_COST);
        let line = price_line(&eggs("1", "45"), 30, base.clone(), &rules(Role::Worker)).unwrap();
        assert_eq!(line.total, d("45"));
        let err = price_line(&eggs("1", "0"), 30, base, &rules(Role::Worker)).unwrap_err();
        assert_eq!(err.to_string(), "Enter a sale price for Eggs");
    }

    #[test]
    fn stock_and_custom_items_are_checked() {
        let err = price_line(
            &eggs("4", "40"),
            120,
            egg_base("40", SOURCE_CATEGORY),
            &rules(Role::Owner),
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "Not enough stock for Eggs. Available: 90");

        let mut custom = eggs("3", "5");
        custom.inventory_id = None;
        let base = BaseItem {
            description: "Manure".into(),
            unit_price: d("5"),
            price_source: SOURCE_MANUAL,
            inventory_id: None,
            livestock_id: None,
            available: None,
        };
        let err = price_line(&custom, 3, base.clone(), &rules(Role::Worker)).unwrap_err();
        assert_eq!(err.to_string(), CUSTOM_NEEDS_MANAGER);
        assert_eq!(
            price_line(&custom, 3, base, &rules(Role::Manager))
                .unwrap()
                .total,
            d("15")
        );
    }

    #[test]
    fn line_discounts_are_capped_and_giveaways_leave_a_paid_unit() {
        let mut item = eggs("2", "40");
        let base = || egg_base("40", SOURCE_CATEGORY);
        let sell = |item: &SaleItemArgs, role| price_line(item, 60, base(), &rules(role));
        item.line_discount_type = DiscountType::Percent;
        item.line_discount_amount = Money(d("10"));
        assert_eq!(sell(&item, Role::Owner).unwrap().total, d("72"));
        item.line_discount_type = DiscountType::Flat;
        item.line_discount_amount = Money(d("500"));
        assert_eq!(sell(&item, Role::Owner).unwrap().total, d("0"));
        // One crate paid, one free: the discount is the free crate's price.
        item.line_discount_type = DiscountType::Item;
        item.line_discount_amount = Money(d("40"));
        let line = sell(&item, Role::Owner).unwrap();
        assert_eq!((line.total, line.discount), (d("40"), d("40")));
        item.line_discount_amount = Money(d("80"));
        assert!(sell(&item, Role::Owner)
            .unwrap_err()
            .to_string()
            .starts_with("Giveaway for Eggs cannot cover the entire sale"));
        // A cashier gives no line discount; a worker only the farm's kind.
        assert_eq!(sell(&item, Role::Cashier).unwrap().discount, d("0"));
        item.line_discount_type = DiscountType::Percent;
        item.line_discount_amount = Money(d("40"));
        assert_eq!(
            sell(&item, Role::Worker).unwrap().discount_type,
            DiscountType::Item
        );
    }

    #[test]
    fn totals_decide_status_balance_and_completion() {
        let line = |role| {
            price_line(
                &eggs("1", "40"),
                30,
                egg_base("40", SOURCE_COST),
                &rules(role),
            )
            .unwrap()
        };
        let lines = [line(Role::Owner)];
        let cash = PaymentMethod::Cash;

        let t = order_totals(&order(None, "CASH", None), cash, &lines, true).unwrap();
        assert!(t.is_paid && t.complete && t.outstanding.is_zero());

        let err = order_totals(&order(Some("30"), "CASH", None), cash, &lines, true).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Walk-in sales must be paid in full: GHS 40.00"
        );
        let part = order(Some("30"), "CASH", Some("c1"));
        let t = order_totals(&part, cash, &lines, true).unwrap();
        assert!(!t.is_paid && !t.complete);
        assert_eq!(t.outstanding, d("10"));
        let err = order_totals(&part, cash, &lines, false).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Cash received must match the locked sale total of GHS 40.00"
        );

        // Credit asks before the goods leave, even when paid in full.
        let mut credit = order(None, "credit", Some("c1"));
        let t = order_totals(&credit, PaymentMethod::Credit, &lines, false).unwrap();
        assert!(t.is_paid && !t.complete);
        credit.complete_now = Some(true);
        assert!(
            order_totals(&credit, PaymentMethod::Credit, &lines, false)
                .unwrap()
                .complete
        );

        let mut big = order(None, "CASH", None);
        big.discount_amount = Money(d("41"));
        assert!(order_totals(&big, cash, &lines, true).is_err());
        // Only an owner's or manager's order discount counts.
        assert_eq!(
            order_totals(&big, cash, &lines, false).unwrap().total,
            d("40")
        );
    }

    #[test]
    fn payment_details_are_checked_first() {
        let owner = ctx(Role::Owner);
        let mut momo = order(None, "mobile money", None);
        let message = |a: &OrderCreateArgs| a.check(&owner).unwrap_err().to_string();
        assert_eq!(message(&momo), "MoMo phone number is required");
        momo.payment_reference = Some("024".into());
        assert_eq!(message(&momo), "MoMo account holder name is required");
        momo.payment_account_name = Some("Kofi".into());
        assert_eq!(momo.check(&owner), Ok(PaymentMethod::MobileMoney));
        assert_eq!(
            message(&order(None, "CREDIT", None)),
            "Credit sales require a saved customer"
        );
        assert_eq!(
            order(None, "CASH", None).check(&ctx(Role::Cashier)),
            Err(DomainError::unauthorized(SALE_UNAUTHORIZED))
        );
        assert!(order(None, "cheque", None)
            .check(&ctx(Role::Worker))
            .is_ok());
    }

    #[test]
    fn revenue_is_split_by_eggs_and_adds_up() {
        let rows = revenue_by_batch(d("100"), &[("a".into(), 10), ("b".into(), 20)]);
        assert_eq!(
            rows,
            vec![("a".into(), 10, d("33.33")), ("b".into(), 20, d("66.67"))]
        );
        assert!(revenue_by_batch(d("0"), &[("a".into(), 1)]).is_empty());
    }

    #[test]
    fn payment_status_and_unsorted_names() {
        assert_eq!(payment_status(d("40"), d("39.99")), "PAID");
        assert_eq!(payment_status(d("40"), d("10")), "PARTIALLY_PAID");
        assert_eq!(payment_status(d("40"), d("0")), "UNPAID");
        assert!(is_unsorted("Eggs (Unsorted)", None));
        assert!(is_unsorted("Eggs", None));
        assert!(is_unsorted("Tray", Some("Unsorted")));
        assert!(!is_unsorted("Eggs (Large)", Some("Large")));
        assert_eq!(order_summary(std::iter::empty()), DEFAULT_SUMMARY);
    }
}
