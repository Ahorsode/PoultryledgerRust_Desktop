//! Port of `lib/analytics/batch-consumption-finance.ts`: feed and medicine
//! costs are charged to flocks by what each one used, not by head count.
//!
//! Feed bought is kept as lots. Making a feed mix uses up ingredient lots and
//! moves their cost into a lot of the mix; feedings then use lots up, oldest
//! first.
//!
//! These are derived figures, so like the web they are worked out in `f64` and
//! rounded at the same steps; the stored money stays decimal.

use std::collections::{BTreeMap, HashMap};

use crate::batch_finance::{headcount_share, round_money, ExpenseRow, HeadcountBatch};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FeedingRow {
    pub batch_id: Option<String>,
    pub feed_type_id: Option<String>,
    pub formulation_id: Option<String>,
    pub amount_consumed: f64,
    /// UTC timestamp.
    pub log_date: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IngredientRow {
    pub inventory_id: String,
    pub quantity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FormulationRow {
    pub id: String,
    pub created_at: String,
    pub ingredients: Vec<IngredientRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HealthUseRow {
    pub batch_id: String,
    pub name: String,
    pub quantity: f64,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StockRow {
    pub id: String,
    pub item_name: String,
    pub cost_per_unit: f64,
}

#[derive(Debug, Clone, Default)]
struct Usage {
    total: f64,
    by_batch: HashMap<String, f64>,
}

impl Usage {
    fn add(&mut self, batch_id: &str, quantity: f64) {
        self.total += quantity;
        *self.by_batch.entry(batch_id.to_string()).or_default() += quantity;
    }

    fn of(&self, batch_id: &str) -> f64 {
        self.by_batch.get(batch_id).copied().unwrap_or(0.0)
    }
}

#[derive(Debug, Clone)]
struct UseLog {
    batch_id: String,
    quantity: f64,
    log_date: String,
}

/// `buildConsumptionContext`: who used what, farm-wide.
#[derive(Debug, Clone, Default)]
pub struct ConsumptionContext {
    feed_by_item: HashMap<String, Usage>,
    feed_logs_by_item: BTreeMap<String, Vec<UseLog>>,
    feed_logs_by_mix: BTreeMap<String, Vec<UseLog>>,
    formulations: Vec<FormulationRow>,
    health_by_name: HashMap<String, Usage>,
    item_id_by_name: HashMap<String, String>,
    unit_cost_by_item: HashMap<String, f64>,
}

fn normalize_name(name: &str) -> String {
    name.trim().to_lowercase()
}

fn filled(id: &Option<String>) -> Option<&str> {
    id.as_deref().filter(|s| !s.is_empty())
}

impl ConsumptionContext {
    pub fn new(
        feedings: &[FeedingRow],
        health: &[HealthUseRow],
        stock: &[StockRow],
        formulations: Vec<FormulationRow>,
    ) -> Self {
        let mut ctx = ConsumptionContext {
            formulations,
            ..Default::default()
        };
        for item in stock {
            // Two items with one name: the later one is used, as on the web.
            ctx.item_id_by_name
                .insert(normalize_name(&item.item_name), item.id.clone());
            if item.cost_per_unit.is_finite() && item.cost_per_unit > 0.0 {
                ctx.unit_cost_by_item
                    .insert(item.id.clone(), item.cost_per_unit);
            }
        }
        for log in feedings {
            let Some(batch_id) = filled(&log.batch_id) else {
                continue;
            };
            if log.amount_consumed <= 0.0 {
                continue;
            }
            let entry = UseLog {
                batch_id: batch_id.into(),
                quantity: log.amount_consumed,
                log_date: log.log_date.clone(),
            };
            if let Some(item) = filled(&log.feed_type_id) {
                ctx.feed_by_item
                    .entry(item.into())
                    .or_default()
                    .add(batch_id, log.amount_consumed);
                ctx.feed_logs_by_item
                    .entry(item.into())
                    .or_default()
                    .push(entry);
            } else if let Some(mix) = filled(&log.formulation_id) {
                ctx.feed_logs_by_mix
                    .entry(mix.into())
                    .or_default()
                    .push(entry);
            }
        }
        for logs in ctx
            .feed_logs_by_item
            .values_mut()
            .chain(ctx.feed_logs_by_mix.values_mut())
        {
            logs.sort_by(|a, b| a.log_date.cmp(&b.log_date));
        }
        for row in health {
            if row.status.eq_ignore_ascii_case("CANCELLED")
                || row.quantity <= 0.0
                || row.batch_id.is_empty()
                || row.name.is_empty()
            {
                continue;
            }
            ctx.health_by_name
                .entry(normalize_name(&row.name))
                .or_default()
                .add(&row.batch_id, row.quantity);
        }
        ctx
    }
}

/// `/^{prefix}\s*(.+?)\s*\(([0-9.]+)\s/i`: "Inventory Purchase: Maize (20 bags)".
fn parse_stock_text(description: &str, prefix: &str) -> Option<(String, f64)> {
    let head = description.get(..prefix.len())?;
    if !head.eq_ignore_ascii_case(prefix) {
        return None;
    }
    let rest = &description[prefix.len()..];
    for (open, _) in rest.match_indices('(') {
        let name = &rest[..open];
        // `.+?` needs a character and does not cross lines.
        if name.is_empty() || name.trim().contains(['\n', '\r']) {
            continue;
        }
        let after = &rest[open + 1..];
        let digits = after
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(after.len());
        if digits == 0 || !after[digits..].starts_with(char::is_whitespace) {
            continue;
        }
        // `Number("1.2.3")` is NaN, and so is this.
        let quantity = after[..digits].parse().unwrap_or(f64::NAN);
        return Some((name.trim().to_string(), quantity));
    }
    None
}

/// `parseInventoryPurchaseExpense`.
pub fn parse_inventory_purchase(description: Option<&str>) -> Option<(String, f64)> {
    parse_stock_text(description.unwrap_or(""), "Inventory Purchase:")
}

/// `parseHealthStockExpense`.
pub fn parse_health_stock(description: Option<&str>) -> Option<(String, f64)> {
    parse_stock_text(description.unwrap_or(""), "Health stock cost:")
}

/// `isConsumptionBasedExpense`: charged by usage, not by head count.
pub fn is_consumption_based(expense: &ExpenseRow) -> bool {
    let is = |c: &str| expense.category.eq_ignore_ascii_case(c);
    if parse_inventory_purchase(expense.description.as_deref()).is_some() {
        return is("FEED") || is("MEDICATION");
    }
    parse_health_stock(expense.description.as_deref()).is_some() && is("MEDICATION")
}

/// Stock with a price and a date: a feed purchase, or a batch of feed mix.
#[derive(Debug, Clone)]
struct Lot {
    /// The purchase's expense, or the formulation.
    source_id: String,
    date: String,
    unit_cost: f64,
    remaining: f64,
}

/// Takes up to `wanted` from one lot: the first dated on or before `as_of`
/// that has any left, else the first with any left. Gives the lot's position
/// and the quantity taken.
fn take_from_lots(lots: &mut [Lot], wanted: f64, as_of: &str) -> Option<(usize, f64)> {
    let at = lots
        .iter()
        .position(|l| l.remaining > 0.0 && l.date.as_str() <= as_of)
        .or_else(|| lots.iter().position(|l| l.remaining > 0.0))?;
    let used = wanted.min(lots[at].remaining);
    if used <= 0.0 {
        return None;
    }
    lots[at].remaining -= used;
    Some((at, used))
}

fn ingredient_lots(
    expenses: &[&ExpenseRow],
    ctx: &ConsumptionContext,
) -> HashMap<String, Vec<Lot>> {
    let mut lots: HashMap<String, Vec<Lot>> = HashMap::new();
    for e in expenses {
        let Some((name, quantity)) = parse_inventory_purchase(e.description.as_deref()) else {
            continue;
        };
        if name.is_empty() || quantity <= 0.0 || !e.amount.is_finite() || e.amount <= 0.0 {
            continue;
        }
        let Some(item) = ctx.item_id_by_name.get(&normalize_name(&name)) else {
            continue;
        };
        lots.entry(item.clone()).or_default().push(Lot {
            source_id: e.id.clone(),
            date: e.expense_date.clone(),
            unit_cost: e.amount / quantity,
            remaining: quantity,
        });
    }
    for list in lots.values_mut() {
        list.sort_by(|a, b| {
            a.date
                .cmp(&b.date)
                .then_with(|| a.source_id.cmp(&b.source_id))
        });
    }
    lots
}

/// `depleteIngredientLots`: what `quantity` of an ingredient cost. Anything no
/// purchase covers is priced at the item's unit cost, when it has one.
fn ingredient_cost(lots: Option<&mut Vec<Lot>>, quantity: f64, as_of: &str, unit_cost: f64) -> f64 {
    let mut remaining = quantity;
    let mut cost = 0.0;
    if let Some(lots) = lots {
        while remaining > 0.0 {
            let Some((at, used)) = take_from_lots(lots, remaining, as_of) else {
                break;
            };
            remaining -= used;
            cost += used * lots[at].unit_cost;
        }
    }
    if remaining > 0.0 && unit_cost > 0.0 {
        cost += remaining * unit_cost;
    }
    cost
}

fn formulation_lots(
    lots: &mut HashMap<String, Vec<Lot>>,
    ctx: &ConsumptionContext,
) -> HashMap<String, Vec<Lot>> {
    let mut mixes: Vec<&FormulationRow> = ctx.formulations.iter().collect();
    mixes.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut out: HashMap<String, Vec<Lot>> = HashMap::new();
    for mix in mixes {
        let mut total_cost = 0.0;
        let mut produced = 0.0;
        for i in &mix.ingredients {
            if i.inventory_id.is_empty() || i.quantity <= 0.0 {
                continue;
            }
            let fallback = ctx.unit_cost_by_item.get(&i.inventory_id).copied();
            total_cost += ingredient_cost(
                lots.get_mut(&i.inventory_id),
                i.quantity,
                &mix.created_at,
                fallback.unwrap_or(0.0),
            );
            produced += i.quantity;
        }
        if produced <= 0.0 || total_cost <= 0.0 {
            continue;
        }
        out.entry(mix.id.clone()).or_default().push(Lot {
            source_id: mix.id.clone(),
            date: mix.created_at.clone(),
            unit_cost: total_cost / produced,
            remaining: produced,
        });
    }
    out
}

/// `buildFeedAllocationIndexes`: where the cost of feed went.
#[derive(Debug, Clone, Default)]
pub struct FeedAllocations {
    /// Expense id → flock id → cost.
    by_expense: HashMap<String, HashMap<String, f64>>,
    /// Flock id → cost of feed mixes eaten.
    mix_cost: HashMap<String, f64>,
    /// Flock id → "YYYY-MM" → the same cost by month.
    mix_monthly: HashMap<String, BTreeMap<String, f64>>,
}

impl FeedAllocations {
    pub fn new(expenses: &[&ExpenseRow], ctx: &ConsumptionContext) -> Self {
        let feed: Vec<&ExpenseRow> = expenses
            .iter()
            .copied()
            .filter(|e| e.category.eq_ignore_ascii_case("FEED"))
            .collect();
        let mut lots = ingredient_lots(&feed, ctx);
        // Mixes take their ingredients before any direct feeding does.
        let mut mixes = formulation_lots(&mut lots, ctx);
        let mut out = FeedAllocations::default();

        for (item, logs) in &ctx.feed_logs_by_item {
            let Some(lots) = lots.get_mut(item) else {
                continue;
            };
            for log in logs {
                let mut wanted = log.quantity;
                while wanted > 0.0 {
                    let Some((at, used)) = take_from_lots(lots, wanted, &log.log_date) else {
                        break;
                    };
                    wanted -= used;
                    *out.by_expense
                        .entry(lots[at].source_id.clone())
                        .or_default()
                        .entry(log.batch_id.clone())
                        .or_default() += used * lots[at].unit_cost;
                }
            }
        }

        for (mix, logs) in &ctx.feed_logs_by_mix {
            let Some(lots) = mixes.get_mut(mix) else {
                continue;
            };
            for log in logs {
                let mut wanted = log.quantity;
                while wanted > 0.0 {
                    let Some((at, used)) = take_from_lots(lots, wanted, &log.log_date) else {
                        break;
                    };
                    wanted -= used;
                    let cost = round_money(used * lots[at].unit_cost);
                    *out.mix_cost.entry(log.batch_id.clone()).or_default() += cost;
                    *out.mix_monthly
                        .entry(log.batch_id.clone())
                        .or_default()
                        .entry(log.log_date.chars().take(7).collect())
                        .or_default() += cost;
                }
            }
        }
        out
    }

    /// The feed mixes a flock ate.
    pub fn mix_cost(&self, batch_id: &str) -> f64 {
        round_money(self.mix_cost.get(batch_id).copied().unwrap_or(0.0))
    }

    pub fn mix_monthly(&self, batch_id: &str) -> impl Iterator<Item = (&str, f64)> {
        self.mix_monthly
            .get(batch_id)
            .into_iter()
            .flat_map(|m| m.iter().map(|(k, v)| (k.as_str(), *v)))
    }
}

/// One expense's cost to one flock.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsumptionShare {
    pub amount: f64,
    pub share_pct: f64,
    pub item_name: Option<String>,
}

/// `allocateConsumptionExpense`.
pub fn allocate_consumption(
    expense: &ExpenseRow,
    batch_id: &str,
    ctx: &ConsumptionContext,
    batches: &[HeadcountBatch],
    feed: &FeedAllocations,
) -> ConsumptionShare {
    let amount = expense.amount;
    if amount <= 0.0 {
        return ConsumptionShare {
            amount: 0.0,
            share_pct: 0.0,
            item_name: None,
        };
    }
    let heads = headcount_share(batch_id, batches);
    let share_of = |share: f64, item_name: Option<String>| ConsumptionShare {
        amount: round_money(amount * share),
        share_pct: round_money(share * 100.0),
        item_name,
    };
    // `usageShare`: by head count only when nobody has used the item yet.
    let health_share = |name: &str| match ctx.health_by_name.get(&normalize_name(name)) {
        Some(u) if u.total > 0.0 => u.of(batch_id) / u.total,
        _ => heads,
    };

    let description = expense.description.as_deref();
    if let Some((name, bought)) = parse_inventory_purchase(description).filter(|p| !p.0.is_empty())
    {
        if expense.category.eq_ignore_ascii_case("FEED") {
            if let Some(costs) = feed.by_expense.get(&expense.id) {
                let cost = round_money(costs.get(batch_id).copied().unwrap_or(0.0));
                return ConsumptionShare {
                    amount: cost,
                    share_pct: round_money((cost / amount).clamp(0.0, 1.0) * 100.0),
                    item_name: Some(name),
                };
            }
            let eaten = ctx
                .item_id_by_name
                .get(&normalize_name(&name))
                .and_then(|id| ctx.feed_by_item.get(id))
                .map_or(0.0, |u| u.of(batch_id));
            let share = if bought.is_finite() && bought > 0.0 && eaten > 0.0 {
                (eaten / bought).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return share_of(share, Some(name));
        }
        if expense.category.eq_ignore_ascii_case("MEDICATION") {
            return share_of(health_share(&name), Some(name));
        }
    }
    if let Some((name, _)) = parse_health_stock(description).filter(|p| !p.0.is_empty()) {
        return share_of(health_share(&name), Some(name));
    }
    share_of(heads, None)
}
