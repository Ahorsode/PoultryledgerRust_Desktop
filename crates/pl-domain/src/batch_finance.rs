//! Port of `lib/analytics/batch-revenue.ts` and `lib/analytics/batch-finance.ts`:
//! what one flock earned and what it cost.
//!
//! - Buying a flock, its carriage and set-up belong to that flock alone.
//! - Feed and medicine bought for stock are charged by usage ([`crate::batch_consumption`]).
//! - Other farm costs, and sales tied to no flock, are shared by head count.
//!
//! Derived figures are `f64`, rounded at the same steps as the web's.
//! Months are UTC, as on the web's server.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::batch_consumption::{
    allocate_consumption, is_consumption_based, ConsumptionContext, FeedAllocations,
};
use crate::finance::parse_ledger_allocation;

/// JavaScript's `Math.round`: halves go up.
pub fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// `roundMoney`.
pub fn round_money(v: f64) -> f64 {
    js_round(v * 100.0) / 100.0
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeadcountBatch {
    pub id: String,
    pub current_count: i64,
}

/// `computeHeadcountShare`.
pub fn headcount_share(batch_id: &str, batches: &[HeadcountBatch]) -> f64 {
    let total: i64 = batches.iter().map(|b| b.current_count).sum();
    if total <= 0 {
        return 0.0;
    }
    let mine = batches.iter().find(|b| b.id == batch_id);
    mine.map_or(0, |b| b.current_count) as f64 / total as f64
}

// ---------------------------------------------------------------- revenue

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RevenueKind {
    Direct,
    Allocated,
    EggBatch,
    Ledger,
    GeneralShare,
}

/// An order line, with its order's date and status.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OrderItemRow {
    pub id: String,
    pub description: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub total_price: f64,
    pub livestock_id: Option<String>,
    pub egg_allocation_mode: Option<String>,
    pub egg_batch_id: Option<String>,
    pub order_date: String,
    pub order_status: String,
}

/// An egg sale's money given to one flock (`order_item_batch_allocations`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SaleAllocationRow {
    pub id: String,
    pub order_item_id: String,
    pub batch_id: String,
    pub revenue_amount: f64,
    pub eggs_used: f64,
    pub description: String,
    pub order_date: String,
    pub order_status: String,
}

/// Money in typed on the Finance hub and split across flocks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LedgerRevenueRow {
    pub id: String,
    pub transaction_date: String,
    pub description: String,
}

/// `BatchRevenueItem`.
#[derive(Debug, Clone, PartialEq)]
pub struct RevenueItem {
    pub id: String,
    pub description: String,
    pub quantity: Option<f64>,
    pub unit_price: Option<f64>,
    pub total_price: f64,
    pub date: String,
    pub kind: RevenueKind,
    pub percentage: Option<f64>,
}

fn cancelled(status: &str) -> bool {
    status.eq_ignore_ascii_case("CANCELLED")
}

fn or_text(text: &str, fallback: &str) -> String {
    if text.is_empty() { fallback } else { text }.to_string()
}

/// `buildFarmRevenueByBatch`: every sale and split ledger entry, given to the
/// active flocks. Newest first within a flock. `now` dates the shared part.
pub fn farm_revenue_by_batch(
    order_items: &[OrderItemRow],
    allocations: &[SaleAllocationRow],
    ledger: &[LedgerRevenueRow],
    batches: &[HeadcountBatch],
    now: &str,
) -> HashMap<String, Vec<RevenueItem>> {
    let mut by_batch: HashMap<String, Vec<RevenueItem>> =
        batches.iter().map(|b| (b.id.clone(), vec![])).collect();

    let mut allocated: HashSet<&str> = HashSet::new();
    for row in allocations {
        if cancelled(&row.order_status) {
            continue;
        }
        let Some(items) = by_batch.get_mut(&row.batch_id) else {
            continue;
        };
        allocated.insert(&row.order_item_id);
        items.push(RevenueItem {
            id: row.id.clone(),
            description: or_text(&row.description, "Allocated sale"),
            quantity: Some(row.eggs_used),
            unit_price: None,
            total_price: round_money(row.revenue_amount),
            date: row.order_date.clone(),
            kind: RevenueKind::Allocated,
            percentage: None,
        });
    }

    let mut unlinked = 0.0;
    for item in order_items {
        if cancelled(&item.order_status) || allocated.contains(item.id.as_str()) {
            continue;
        }
        let egg_batch = item
            .egg_batch_id
            .as_deref()
            .filter(|_| item.egg_allocation_mode.as_deref() == Some("batch"));
        let (owner, kind, fallback) = match (egg_batch, item.livestock_id.as_deref()) {
            (Some(b), _) if by_batch.contains_key(b) => {
                (b, RevenueKind::EggBatch, "Egg batch sale")
            }
            (_, Some(b)) if by_batch.contains_key(b) => (b, RevenueKind::Direct, "Direct sale"),
            _ => {
                unlinked += item.total_price;
                continue;
            }
        };
        by_batch
            .get_mut(owner)
            .expect("checked above")
            .push(RevenueItem {
                id: item.id.clone(),
                description: or_text(&item.description, fallback),
                quantity: Some(item.quantity),
                unit_price: Some(item.unit_price),
                total_price: round_money(item.total_price),
                date: item.order_date.clone(),
                kind,
                percentage: None,
            });
    }

    if unlinked > 0.0 && !batches.is_empty() {
        let heads: i64 = batches.iter().map(|b| b.current_count.max(0)).sum();
        let n = batches.len() as f64;
        let mut given = 0.0;
        for (i, batch) in batches.iter().enumerate() {
            let share = if heads > 0 {
                batch.current_count as f64 / heads as f64
            } else {
                1.0 / n
            };
            // The last flock takes what is left, so the parts add up.
            let amount = if i == batches.len() - 1 {
                round_money(unlinked - given)
            } else if heads > 0 {
                round_money(unlinked * share)
            } else {
                round_money(unlinked / n)
            };
            given += amount;
            if amount <= 0.0 {
                continue;
            }
            by_batch
                .get_mut(&batch.id)
                .expect("every active flock has a list")
                .push(RevenueItem {
                    id: format!("general-share-{}", batch.id),
                    description: "Unlinked sales (headcount share)".into(),
                    quantity: None,
                    unit_price: None,
                    total_price: amount,
                    date: now.into(),
                    kind: RevenueKind::GeneralShare,
                    percentage: Some(if heads > 0 {
                        round_money(share * 100.0)
                    } else {
                        round_money(100.0 / n)
                    }),
                });
        }
    }

    for entry in ledger {
        let Some((text, rows)) = parse_ledger_allocation(&entry.description) else {
            continue;
        };
        for (batch_id, amount) in rows {
            let amount = round_money(amount);
            let Some(items) = by_batch.get_mut(&batch_id).filter(|_| amount > 0.0) else {
                continue;
            };
            items.push(RevenueItem {
                id: format!("{}-{batch_id}", entry.id),
                description: or_text(&text, "Manual ledger revenue"),
                quantity: None,
                unit_price: None,
                total_price: amount,
                date: entry.transaction_date.clone(),
                kind: RevenueKind::Ledger,
                percentage: None,
            });
        }
    }

    for items in by_batch.values_mut() {
        items.sort_by(|a, b| b.date.cmp(&a.date));
    }
    by_batch
}

/// `sumBatchRevenue`.
pub fn sum_revenue(items: &[RevenueItem]) -> f64 {
    round_money(items.iter().map(|i| i.total_price).sum())
}

// ---------------------------------------------------------------- costs

/// An expense, its amount as a number.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExpenseRow {
    pub id: String,
    pub amount: f64,
    pub category: String,
    pub description: Option<String>,
    /// UTC timestamp.
    pub expense_date: String,
}

/// A flock's part of a split expense; `expense.amount` is that part.
#[derive(Debug, Clone, PartialEq)]
pub struct AllocatedExpenseRow {
    /// `id` is the allocation's.
    pub expense: ExpenseRow,
    pub percentage: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OtherCost {
    pub label: String,
    pub amount: f64,
}

/// What buying the flock cost.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InitialCosts {
    pub actual: f64,
    pub carriage: f64,
    pub other: Vec<OtherCost>,
}

impl InitialCosts {
    /// `getBatchInitialInvestment`.
    pub fn total(&self) -> f64 {
        self.actual + self.carriage + self.other.iter().map(|o| o.amount).sum::<f64>()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ExpenseKind {
    Initial,
    Direct,
    Allocated,
    Consumption,
    General,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ExpenseLine {
    pub id: String,
    pub date: String,
    pub category: String,
    pub description: String,
    pub amount: f64,
    pub kind: ExpenseKind,
    pub percentage: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RevenueLine {
    pub id: String,
    pub date: String,
    pub description: String,
    pub amount: f64,
    pub quantity: Option<f64>,
    pub kind: RevenueKind,
    pub percentage: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FinanceMonth {
    /// "Dec 26".
    pub label: String,
    pub revenue: f64,
    pub initial: f64,
    pub operating: f64,
    pub consumption: f64,
    pub general: f64,
    pub expenses: f64,
    pub profit: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FinanceSummaryPoint {
    pub label: String,
    /// "initial", "operating", "consumption", "general" or "revenue".
    pub key: String,
    pub amount: f64,
}

/// `BatchFinanceResult`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BatchFinance {
    pub initial_investment: f64,
    pub direct_expense_total: f64,
    pub allocated_expense_total: f64,
    pub general_pool_total: f64,
    pub general_allocated_total: f64,
    pub consumption_allocated_total: f64,
    pub operating_expenses: f64,
    pub total_expenses: f64,
    pub total_revenue: f64,
    pub net_profit: f64,
    pub headcount_share_pct: f64,
    pub finance_monthly: Vec<FinanceMonth>,
    pub finance_summary: Vec<FinanceSummaryPoint>,
    /// The 25 newest.
    pub expense_breakdown: Vec<ExpenseLine>,
    /// The 25 newest.
    pub revenue_breakdown: Vec<RevenueLine>,
}

pub struct BatchFinanceInput<'a> {
    pub batch_id: &'a str,
    pub arrival_date: &'a str,
    pub initial: &'a InitialCosts,
    /// Expenses tied to the flock itself.
    pub direct: &'a [ExpenseRow],
    /// Its part of split expenses; deleted ones left out.
    pub allocated: &'a [AllocatedExpenseRow],
    /// Farm expenses tied to no flock and not split.
    pub general: &'a [ExpenseRow],
    /// Cancelled orders left out.
    pub revenue: &'a [RevenueItem],
    pub batches: &'a [HeadcountBatch],
    pub consumption: &'a ConsumptionContext,
}

/// `isBatchInitialExpense`: logged when a flock's buying cost was entered, and
/// already counted in its initial investment.
pub fn is_initial_expense(description: Option<&str>) -> bool {
    let text = description.unwrap_or("").to_ascii_lowercase();
    text.starts_with("initial cost for ")
        || text.starts_with("carriage for ")
        || text.contains("(initial for ")
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn month_key(stamp: &str) -> String {
    stamp.chars().take(7).collect()
}

/// "Dec 26" for "2026-12".
fn month_label(key: &str) -> String {
    let month: usize = key.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    format!(
        "{} {}",
        MONTHS[month.clamp(1, 12) - 1],
        key.get(2..4).unwrap_or("")
    )
}

#[derive(Default)]
struct MonthRow {
    revenue: f64,
    initial: f64,
    operating: f64,
    consumption: f64,
    general: f64,
}

/// `compareNewestFirst`, then the first 25.
fn newest_25<T>(mut rows: Vec<T>, key: impl Fn(&T) -> (&str, &str)) -> Vec<T> {
    rows.sort_by(|a, b| key(b).cmp(&key(a)));
    rows.truncate(25);
    rows
}

/// `computeBatchFinance`.
pub fn compute_batch_finance(input: &BatchFinanceInput<'_>) -> BatchFinance {
    let id = input.batch_id;
    let initial = input.initial.total();
    let share = headcount_share(id, input.batches);
    let share_pct = round_money(share * 100.0);

    let pool: Vec<&ExpenseRow> = input
        .general
        .iter()
        .filter(|e| !is_initial_expense(e.description.as_deref()))
        .collect();
    let (by_usage, by_heads): (Vec<&ExpenseRow>, Vec<&ExpenseRow>) =
        pool.iter().partition(|e| is_consumption_based(e));
    let feed = FeedAllocations::new(&by_usage, input.consumption);
    let mix_cost = feed.mix_cost(id);

    let direct: Vec<&ExpenseRow> = input
        .direct
        .iter()
        .filter(|e| !is_initial_expense(e.description.as_deref()))
        .collect();
    let direct_total: f64 = direct.iter().map(|e| e.amount).sum();
    let allocated_total: f64 = input.allocated.iter().map(|a| a.expense.amount).sum();
    let used: Vec<_> = by_usage
        .iter()
        .map(|e| {
            let part = allocate_consumption(e, id, input.consumption, input.batches, &feed);
            (*e, part)
        })
        .collect();
    let used_total = used.iter().map(|(_, p)| p.amount).sum::<f64>() + mix_cost;
    let general_total = by_heads.iter().map(|e| e.amount).sum::<f64>() * share;

    let operating = direct_total + allocated_total + used_total + general_total;
    let total_expenses = initial + operating;
    let total_revenue: f64 = input.revenue.iter().map(|r| r.total_price).sum();

    // ---- By month
    let mut months: BTreeMap<String, MonthRow> = BTreeMap::new();
    let mut month = |stamp: &str, add: &dyn Fn(&mut MonthRow)| {
        add(months.entry(month_key(stamp)).or_default());
    };
    if initial > 0.0 {
        month(input.arrival_date, &|m| m.initial += initial);
    }
    for r in input.revenue {
        month(&r.date, &|m| m.revenue += r.total_price);
    }
    for e in &direct {
        month(&e.expense_date, &|m| m.operating += e.amount);
    }
    for a in input.allocated {
        month(&a.expense.expense_date, &|m| {
            m.operating += a.expense.amount
        });
    }
    for (e, part) in &used {
        month(&e.expense_date, &|m| m.consumption += part.amount);
    }
    for (key, amount) in feed.mix_monthly(id) {
        month(key, &|m| m.consumption += amount);
    }
    for e in &by_heads {
        month(&e.expense_date, &|m| m.general += e.amount * share);
    }
    let finance_monthly = months
        .iter()
        .map(|(key, m)| {
            let expenses = m.initial + m.operating + m.consumption + m.general;
            FinanceMonth {
                label: month_label(key),
                revenue: round_money(m.revenue),
                initial: round_money(m.initial),
                operating: round_money(m.operating),
                consumption: round_money(m.consumption),
                general: round_money(m.general),
                expenses: round_money(expenses),
                profit: round_money(m.revenue - expenses),
            }
        })
        .collect();

    // ---- Lifetime
    let point = |label: &str, key: &str, amount: f64| FinanceSummaryPoint {
        label: label.into(),
        key: key.into(),
        amount: round_money(amount),
    };
    let finance_summary = vec![
        point("Initial Investment", "initial", initial),
        point("Operating", "operating", direct_total + allocated_total),
        point("Feed & Med (by usage)", "consumption", used_total),
        point("General Share", "general", general_total),
        point("Revenue", "revenue", total_revenue),
    ];

    // ---- Lines
    let text = |e: &ExpenseRow| or_text(e.description.as_deref().unwrap_or(""), "—");
    let line = |e: &ExpenseRow, description: String, amount: f64, kind, percentage| ExpenseLine {
        id: e.id.clone(),
        date: e.expense_date.clone(),
        category: e.category.clone(),
        description,
        amount: round_money(amount),
        kind,
        percentage,
    };
    let own_line = |suffix: &str, category: &str, description: &str, amount, kind| ExpenseLine {
        id: format!("{id}-{suffix}"),
        date: input.arrival_date.into(),
        category: category.into(),
        description: description.into(),
        amount,
        kind,
        percentage: None,
    };
    let mut lines = Vec::new();
    if initial > 0.0 {
        lines.push(own_line(
            "initial-investment",
            "LIVESTOCK_PURCHASE",
            "Initial investment (purchase + carriage + setup)",
            round_money(initial),
            ExpenseKind::Initial,
        ));
    }
    for e in &direct {
        lines.push(line(e, text(e), e.amount, ExpenseKind::Direct, None));
    }
    for a in input.allocated {
        let e = &a.expense;
        lines.push(line(
            e,
            text(e),
            e.amount,
            ExpenseKind::Allocated,
            a.percentage,
        ));
    }
    for (e, part) in used.iter().filter(|(_, p)| p.amount > 0.0) {
        let description = match &part.item_name {
            Some(name) => format!("{} → {name}", text(e)),
            None => text(e),
        };
        let pct = Some(part.share_pct);
        lines.push(line(
            e,
            description,
            part.amount,
            ExpenseKind::Consumption,
            pct,
        ));
    }
    if mix_cost > 0.0 {
        lines.push(own_line(
            "formulated-feed",
            "FEED",
            "Formulated feed (by usage)",
            mix_cost,
            ExpenseKind::Consumption,
        ));
    }
    for e in &by_heads {
        let amount = e.amount * share;
        lines.push(line(
            e,
            text(e),
            amount,
            ExpenseKind::General,
            Some(share_pct),
        ));
    }

    let revenue_lines = input
        .revenue
        .iter()
        .map(|r| RevenueLine {
            id: r.id.clone(),
            date: r.date.clone(),
            description: or_text(&r.description, "Sale"),
            amount: round_money(r.total_price),
            quantity: r.quantity,
            kind: r.kind,
            percentage: r.percentage,
        })
        .collect();

    BatchFinance {
        initial_investment: round_money(initial),
        direct_expense_total: round_money(direct_total),
        allocated_expense_total: round_money(allocated_total),
        general_pool_total: round_money(pool.iter().map(|e| e.amount).sum()),
        general_allocated_total: round_money(general_total),
        consumption_allocated_total: round_money(used_total),
        operating_expenses: round_money(operating),
        total_expenses: round_money(total_expenses),
        total_revenue: round_money(total_revenue),
        net_profit: round_money(total_revenue - total_expenses),
        headcount_share_pct: share_pct,
        finance_monthly,
        finance_summary,
        expense_breakdown: newest_25(lines, |l| (&l.date, &l.id)),
        revenue_breakdown: newest_25(revenue_lines, |l: &RevenueLine| (&l.date, &l.id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batch_consumption::{
        parse_inventory_purchase, FeedingRow, FormulationRow, HealthUseRow, IngredientRow, StockRow,
    };

    const NOW: &str = "2026-12-22T09:00:00.000Z";

    fn batches() -> Vec<HeadcountBatch> {
        ["batch-a", "batch-b"]
            .map(|id| HeadcountBatch {
                id: id.into(),
                current_count: 100,
            })
            .to_vec()
    }

    fn item(id: &str, total: f64, livestock: Option<&str>) -> OrderItemRow {
        OrderItemRow {
            id: id.into(),
            description: "Sale".into(),
            quantity: 1.0,
            total_price: total,
            livestock_id: livestock.map(Into::into),
            order_date: "2026-01-01T00:00:00.000Z".into(),
            order_status: "COMPLETED".into(),
            ..Default::default()
        }
    }

    fn expense(id: &str, amount: f64, category: &str, text: &str, day: &str) -> ExpenseRow {
        ExpenseRow {
            id: id.into(),
            amount,
            category: category.into(),
            description: Some(text.into()),
            expense_date: format!("{day}T00:00:00.000Z"),
        }
    }

    // ---- The web's batch-revenue.test.ts

    #[test]
    fn does_not_double_count_items_with_batch_allocations() {
        let map = farm_revenue_by_batch(
            &[item("item-1", 100.0, Some("batch-a"))],
            &[SaleAllocationRow {
                id: "alloc-1".into(),
                order_item_id: "item-1".into(),
                batch_id: "batch-a".into(),
                revenue_amount: 100.0,
                eggs_used: 50.0,
                description: "Eggs".into(),
                order_date: "2026-01-01".into(),
                order_status: "COMPLETED".into(),
            }],
            &[],
            &batches(),
            NOW,
        );
        assert_eq!(sum_revenue(&map["batch-a"]), 100.0);
    }

    #[test]
    fn counts_direct_livestock_sales_once() {
        let items = [item("item-2", 250.0, Some("batch-b"))];
        let map = farm_revenue_by_batch(&items, &[], &[], &batches(), NOW);
        assert_eq!(sum_revenue(&map["batch-b"]), 250.0);
        assert!(map["batch-a"].is_empty());
    }

    #[test]
    fn includes_manual_ledger_revenue_without_an_order() {
        let tag = crate::finance::encode_ledger_allocation(&[(
            "batch-a".into(),
            rust_decimal::Decimal::from(80),
        )]);
        let entry = |id: &str, description: String| LedgerRevenueRow {
            id: id.into(),
            transaction_date: "2026-03-01T00:00:00.000Z".into(),
            description,
        };
        let map = farm_revenue_by_batch(
            &[],
            &[],
            &[
                entry("manual-1", format!("Manure {tag}")),
                entry("manual-2", tag),
                entry("manual-3", "No split".into()),
            ],
            &batches(),
            NOW,
        );
        let items = &map["batch-a"];
        assert_eq!(sum_revenue(items), 160.0);
        assert_eq!(items[0].id, "manual-1-batch-a");
        assert_eq!(items[0].description, "Manure");
        assert_eq!(items[1].description, "Manual ledger revenue");
    }

    #[test]
    fn splits_unlinked_sales_by_headcount() {
        let map = farm_revenue_by_batch(&[item("item-3", 200.0, None)], &[], &[], &batches(), NOW);
        let items = &map["batch-a"];
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, RevenueKind::GeneralShare);
        assert_eq!(items[0].total_price, 100.0);
        assert_eq!(items[0].percentage, Some(50.0));
        assert_eq!(items[0].date, NOW);
    }

    // ---- The rest of the rules

    #[test]
    fn cancelled_sales_and_uneven_shares() {
        let mut gone = item("x", 500.0, Some("batch-a"));
        gone.order_status = "CANCELLED".into();
        let mut eggs = item("eggs", 60.0, Some("batch-a"));
        eggs.egg_allocation_mode = Some("batch".into());
        eggs.egg_batch_id = Some("batch-b".into());
        // Sold from a flock that is no longer active: shared like any other.
        let old = item("old", 100.0, Some("batch-gone"));
        let mut flocks = batches();
        flocks[0].current_count = 200;
        let map = farm_revenue_by_batch(&[gone, eggs, old], &[], &[], &flocks, NOW);
        assert_eq!(sum_revenue(&map["batch-a"]), 66.67);
        // The last flock takes the remainder.
        assert_eq!(sum_revenue(&map["batch-b"]), 93.33);
        assert!(map["batch-b"]
            .iter()
            .any(|i| i.kind == RevenueKind::EggBatch));
    }

    #[test]
    fn stock_purchase_descriptions_are_read_like_the_webs_pattern() {
        let read = |s| parse_inventory_purchase(Some(s));
        assert_eq!(
            read("Inventory Purchase: Layer mash (20 bags @ 5)"),
            Some(("Layer mash".into(), 20.0))
        );
        assert_eq!(
            read("inventory purchase:Maize (white) (12.5 kg)"),
            Some(("Maize (white)".into(), 12.5))
        );
        assert_eq!(read("Inventory Purchase: Maize (20)"), None);
        assert_eq!(read("Bought: Maize (20 bags)"), None);
        assert_eq!(read("—"), None);
    }

    fn feeding(
        batch: &str,
        item: Option<&str>,
        mix: Option<&str>,
        n: f64,
        day: &str,
    ) -> FeedingRow {
        FeedingRow {
            batch_id: Some(batch.into()),
            feed_type_id: item.map(Into::into),
            formulation_id: mix.map(Into::into),
            amount_consumed: n,
            log_date: format!("{day}T00:00:00.000Z"),
        }
    }

    #[test]
    fn a_flocks_costs_follow_usage_then_head_count() {
        let context = ConsumptionContext::new(
            &[
                feeding("batch-a", Some("mash"), None, 6.0, "2026-02-10"),
                feeding("batch-b", Some("mash"), None, 8.0, "2026-02-05"),
                feeding("batch-a", None, Some("mix"), 5.0, "2026-03-02"),
            ],
            &[HealthUseRow {
                batch_id: "batch-b".into(),
                name: "gumboro ".into(),
                quantity: 4.0,
                status: "PENDING".into(),
            }],
            &[
                StockRow {
                    id: "mash".into(),
                    item_name: "Mash".into(),
                    cost_per_unit: 0.0,
                },
                StockRow {
                    id: "soya".into(),
                    item_name: "Soya".into(),
                    cost_per_unit: 3.0,
                },
            ],
            vec![FormulationRow {
                id: "mix".into(),
                created_at: "2026-03-01T00:00:00.000Z".into(),
                ingredients: vec![IngredientRow {
                    inventory_id: "soya".into(),
                    quantity: 10.0,
                }],
            }],
        );
        let general = [
            expense(
                "f1",
                100.0,
                "FEED",
                "Inventory Purchase: Mash (10 bags)",
                "2026-02-01",
            ),
            expense(
                "f2",
                60.0,
                "FEED",
                "Inventory Purchase: Mash (5 bags)",
                "2026-02-02",
            ),
            expense(
                "m1",
                40.0,
                "MEDICATION",
                "Health stock cost: Gumboro (4 doses)",
                "2026-02-03",
            ),
            expense("w1", 50.0, "SALARY", "Wages", "2026-04-01"),
            expense("i1", 999.0, "OTHER", "Carriage for batch-a", "2026-01-01"),
        ];
        let direct = [expense("d1", 20.0, "OTHER", "", "2026-04-02")];
        let allocated = [AllocatedExpenseRow {
            expense: expense("a1", 30.0, "UTILITIES", "Power", "2026-04-03"),
            percentage: Some(60.0),
        }];
        let initial = InitialCosts {
            actual: 200.0,
            carriage: 25.0,
            other: vec![OtherCost {
                label: "Permit".into(),
                amount: 5.0,
            }],
        };
        let revenue = farm_revenue_by_batch(
            &[item("s1", 500.0, Some("batch-a"))],
            &[],
            &[],
            &batches(),
            NOW,
        );
        let r = compute_batch_finance(&BatchFinanceInput {
            batch_id: "batch-a",
            arrival_date: "2026-01-05T00:00:00.000Z",
            initial: &initial,
            direct: &direct,
            allocated: &allocated,
            general: &general,
            revenue: &revenue["batch-a"],
            batches: &batches(),
            consumption: &context,
        });

        assert_eq!(r.initial_investment, 230.0);
        // batch-b ate first: 8 of the 10 bags at 10. batch-a gets the last 2
        // (20) and 4 at 12 (48). The mix: 5 of 10 at 3 = 15. No medicine.
        assert_eq!(r.consumption_allocated_total, 83.0);
        assert_eq!(r.general_allocated_total, 25.0);
        assert_eq!(r.general_pool_total, 250.0);
        assert_eq!(r.operating_expenses, 158.0);
        assert_eq!(r.total_expenses, 388.0);
        assert_eq!(r.net_profit, 112.0);
        assert_eq!(r.headcount_share_pct, 50.0);

        let labels: Vec<_> = r
            .finance_monthly
            .iter()
            .map(|m| (m.label.as_str(), m.revenue, m.expenses))
            .collect();
        assert_eq!(
            labels,
            vec![
                ("Jan 26", 500.0, 230.0),
                ("Feb 26", 0.0, 68.0),
                ("Mar 26", 0.0, 15.0),
                ("Apr 26", 0.0, 75.0),
            ]
        );
        let lines: Vec<_> = r
            .expense_breakdown
            .iter()
            .map(|l| {
                (
                    l.id.as_str(),
                    l.description.as_str(),
                    l.amount,
                    l.percentage,
                )
            })
            .collect();
        assert_eq!(
            lines,
            vec![
                ("a1", "Power", 30.0, Some(60.0)),
                ("d1", "—", 20.0, None),
                ("w1", "Wages", 25.0, Some(50.0)),
                (
                    "f2",
                    "Inventory Purchase: Mash (5 bags) → Mash",
                    48.0,
                    Some(80.0)
                ),
                (
                    "f1",
                    "Inventory Purchase: Mash (10 bags) → Mash",
                    20.0,
                    Some(20.0)
                ),
                (
                    "batch-a-initial-investment",
                    "Initial investment (purchase + carriage + setup)",
                    230.0,
                    None
                ),
                (
                    "batch-a-formulated-feed",
                    "Formulated feed (by usage)",
                    15.0,
                    None
                ),
            ]
        );
    }

    #[test]
    fn unused_medicine_is_shared_and_uneaten_feed_is_not() {
        let stock = [StockRow {
            id: "mash".into(),
            item_name: "Mash".into(),
            cost_per_unit: 0.0,
        }];
        let context = ConsumptionContext::new(&[], &[], &stock, vec![]);
        let general = [
            expense(
                "f1",
                100.0,
                "FEED",
                "Inventory Purchase: Mash (10 bags)",
                "2026-02-01",
            ),
            expense(
                "m1",
                40.0,
                "MEDICATION",
                "Inventory Purchase: Gumboro (4 doses)",
                "2026-02-03",
            ),
        ];
        let r = compute_batch_finance(&BatchFinanceInput {
            batch_id: "batch-a",
            arrival_date: "2026-01-05T00:00:00.000Z",
            initial: &InitialCosts::default(),
            direct: &[],
            allocated: &[],
            general: &general,
            revenue: &[],
            batches: &batches(),
            consumption: &context,
        });
        assert_eq!(r.consumption_allocated_total, 20.0);
        assert_eq!(r.expense_breakdown.len(), 1);
        assert_eq!(r.net_profit, -20.0);
    }

    #[test]
    fn halves_round_up_as_in_javascript() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
    }
}
