//! Sales: `createOrder` and `updateOrderStatus` (`order-actions.ts`),
//! `recordPayment` (`payment-actions.ts`), with the shared steps in
//! `complete-order.ts`, `egg-fifo-utils.ts` and `order-ledger-sync.ts`.

use pl_domain::access::AuthContext;
use pl_domain::sale::{
    self, BaseItem, DiscountType, OrderCreateArgs, OrderStatusArgs, PaymentRecordArgs,
    SaleItemArgs, SaleLine, SaleRules,
};
use pl_domain::{finance, Decimal, DomainError, Money, Role};
use rusqlite::{params, OptionalExtension, Transaction};
use serde_json::{json, Value};

use crate::apply::{or_fail, ApplyError, Result};

fn failed(message: impl Into<String>) -> ApplyError {
    DomainError::failed(message).into()
}

fn money(text: Option<String>) -> Money {
    text.and_then(|t| Money::from_db_text(&t).ok())
        .unwrap_or(Money::ZERO)
}

/// Decimal(15, 2) columns keep two places, as Postgres rounds them.
fn cents(v: Decimal, failure: &str) -> Result<String> {
    Money(v)
        .to_cents_column()
        .map(Money::to_db_text)
        .ok_or_else(|| failed(failure))
}

/// A JSON number, as the web's `JSON.stringify` writes one.
fn number(v: Decimal) -> Value {
    serde_json::from_str(&v.normalize().to_string()).unwrap_or(Value::Null)
}

pub(crate) fn eggs_per_crate(conn: &rusqlite::Connection, farm_id: &str) -> rusqlite::Result<i64> {
    Ok(conn
        .query_row(
            r#"SELECT "eggsPerCrate" FROM farm_settings WHERE "farmId" = ?1"#,
            [farm_id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(30))
}

/// `sales_settings`, with the web's defaults for a farm that has none yet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SalesSettings {
    pub allow_batch_override: bool,
    pub allow_worker_discounts: bool,
    pub discount_type: DiscountType,
}

pub(crate) fn sales_settings(
    conn: &rusqlite::Connection,
    farm_id: &str,
) -> rusqlite::Result<SalesSettings> {
    let row = conn
        .query_row(
            "SELECT allow_batch_override, allow_worker_discounts, default_discount_type
             FROM sales_settings WHERE farm_id = ?1",
            [farm_id],
            |r| {
                let kind: String = r.get(2)?;
                Ok(SalesSettings {
                    allow_batch_override: r.get(0)?,
                    allow_worker_discounts: r.get(1)?,
                    discount_type: DiscountType::from_setting(Some(&kind)),
                })
            },
        )
        .optional()?;
    Ok(row.unwrap_or(SalesSettings {
        allow_batch_override: false,
        allow_worker_discounts: true,
        discount_type: DiscountType::Item,
    }))
}

// ---------------------------------------------------------------- eggs

/// Which collections a sale may take eggs from.
#[derive(Clone, Copy)]
struct EggScope<'a> {
    /// One flock; otherwise every active, live layer flock.
    batch_id: Option<&'a str>,
    category_id: Option<&'a str>,
}

/// Collections with eggs left, oldest first: id, flock, eggs left.
fn egg_collections(
    tx: &Transaction<'_>,
    farm_id: &str,
    scope: EggScope<'_>,
) -> rusqlite::Result<Vec<(String, String, i64)>> {
    let mut stmt = tx.prepare(
        r#"SELECT e.id, e."batchId", e."eggsRemaining"
           FROM egg_production e
           JOIN batches b ON b.id = e."batchId"
           WHERE e."farmId" = ?1 AND e.is_deleted = 0 AND e."eggsRemaining" > 0
             AND (?3 IS NULL OR e."categoryId" = ?3)
             AND CASE WHEN ?2 IS NULL
                 THEN lower(b.status) = 'active' AND b.type = 'POULTRY_LAYER' AND b.is_deleted = 0
                 ELSE e."batchId" = ?2 END
           ORDER BY e."logDate", e."createdAt", e.id"#,
    )?;
    let rows = stmt.query_map(params![farm_id, scope.batch_id, scope.category_id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    rows.collect()
}

/// `getFifoEggAvailability`.
fn eggs_available(
    tx: &Transaction<'_>,
    farm_id: &str,
    scope: EggScope<'_>,
) -> rusqlite::Result<i64> {
    Ok(egg_collections(tx, farm_id, scope)?
        .iter()
        .map(|(_, _, n)| n)
        .sum())
}

/// `deductEggFifoWithAllocations`: takes eggs from the oldest collections and
/// says how many came from each flock.
fn take_eggs(
    tx: &Transaction<'_>,
    farm_id: &str,
    quantity: i64,
    scope: EggScope<'_>,
) -> rusqlite::Result<Vec<(String, i64)>> {
    let mut left = quantity;
    let mut by_batch: Vec<(String, i64)> = Vec::new();
    for (id, batch, remaining) in egg_collections(tx, farm_id, scope)? {
        if left <= 0 {
            break;
        }
        let take = remaining.min(left);
        tx.execute(
            r#"UPDATE egg_production SET "eggsRemaining" = "eggsRemaining" - ?2 WHERE id = ?1"#,
            params![id, take],
        )?;
        match by_batch.iter_mut().find(|(b, _)| *b == batch) {
            Some((_, n)) => *n += take,
            None => by_batch.push((batch, take)),
        }
        left -= take;
    }
    Ok(by_batch)
}

/// Puts eggs back into the newest collections, up to what each one held.
fn return_eggs(tx: &Transaction<'_>, farm_id: &str, quantity: i64) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare(
        r#"SELECT id, "eggsCollected" - "unusableCount" - "eggsRemaining" FROM egg_production
           WHERE "farmId" = ?1 ORDER BY "logDate" DESC, "createdAt" DESC, id DESC"#,
    )?;
    let rows: Vec<(String, i64)> = stmt
        .query_map([farm_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut left = quantity;
    for (id, room) in rows {
        if left <= 0 {
            break;
        }
        let add = room.min(left);
        if add <= 0 {
            continue;
        }
        tx.execute(
            r#"UPDATE egg_production SET "eggsRemaining" = "eggsRemaining" + ?2 WHERE id = ?1"#,
            params![id, add],
        )?;
        left -= add;
    }
    Ok(())
}

// ---------------------------------------------------------------- ledger

struct LedgerOrder<'a> {
    order_id: &'a str,
    user_id: &'a str,
    customer_id: Option<&'a str>,
    total: Decimal,
    received: Decimal,
    method: &'a str,
    reference: Option<&'a str>,
    date: &'a str,
    summary: String,
    /// Revenue per flock, once the goods have left.
    by_batch: &'a [(String, Decimal)],
}

/// `upsertOrderLedger`: one ledger row per order.
fn upsert_ledger(
    tx: &Transaction<'_>,
    farm_id: &str,
    o: LedgerOrder<'_>,
    at: &str,
    fail: &str,
) -> Result<()> {
    let total = finance::round_money(o.total);
    let deposit = finance::round_money(o.received);
    let credit = (total - deposit).max(Decimal::ZERO);
    let status = sale::payment_status(total, deposit);
    let description = if o.by_batch.is_empty() {
        o.summary
    } else {
        format!(
            "{} {}",
            o.summary,
            finance::encode_ledger_allocation(o.by_batch)
        )
        .trim()
        .to_owned()
    };
    let settled = (status == "PAID").then_some(o.date);
    let existing: Option<String> = or_fail(
        tx.query_row(
            "SELECT id FROM financial_transactions WHERE order_id = ?1 AND farm_id = ?2 AND is_deleted = 0",
            params![o.order_id, farm_id],
            |r| r.get(0),
        )
        .optional(),
        fail,
    )?;
    let is_new = existing.is_none();
    let id = existing.unwrap_or_else(|| format!("{}_transaction", o.order_id));
    let sql = if is_new {
        "INSERT INTO financial_transactions (id, farm_id, user_id, order_id, customer_id, type, category,
             amount, deposit_amount, outstanding_credit, payment_status, payment_method, reference_num,
             transaction_date, description, settled_at, is_deleted, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'REVENUE', 'SALES', ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 0, ?15, ?15)"
    } else {
        "UPDATE financial_transactions SET farm_id = ?2, user_id = ?3, order_id = ?4, customer_id = ?5,
             type = 'REVENUE', category = 'SALES', amount = ?6, deposit_amount = ?7,
             outstanding_credit = ?8, payment_status = ?9, payment_method = ?10, reference_num = ?11,
             transaction_date = ?12, description = ?13, settled_at = COALESCE(?14, settled_at),
             updated_at = ?15
         WHERE id = ?1"
    };
    or_fail(
        tx.execute(
            sql,
            params![
                id,
                farm_id,
                o.user_id,
                o.order_id,
                o.customer_id,
                cents(total, fail)?,
                cents(deposit, fail)?,
                cents(credit, fail)?,
                status,
                o.method,
                o.reference,
                o.date,
                description,
                settled,
                at
            ],
        ),
        fail,
    )?;
    Ok(())
}

// ---------------------------------------------------------------- completing

struct StoredItem {
    id: String,
    description: String,
    quantity: i64,
    total: Decimal,
    inventory_id: Option<String>,
    livestock_id: Option<String>,
    egg_mode: Option<String>,
    egg_batch_id: Option<String>,
}

struct StoredOrder {
    id: String,
    user_id: String,
    customer_id: Option<String>,
    status: String,
    total: Decimal,
    received: Decimal,
    method: Option<String>,
    reference: Option<String>,
    date: String,
    items: Vec<StoredItem>,
}

impl StoredOrder {
    fn summary(&self) -> String {
        sale::order_summary(
            self.items
                .iter()
                .map(|i| (i.quantity, i.description.as_str())),
        )
    }

    fn method(&self) -> &str {
        self.method
            .as_deref()
            .filter(|m| !m.is_empty())
            .unwrap_or("CASH")
    }
}

fn load_order(
    tx: &Transaction<'_>,
    farm_id: &str,
    id: &str,
    live_only: bool,
) -> rusqlite::Result<Option<StoredOrder>> {
    let order = tx
        .query_row(
            r#"SELECT id, user_id, "customerId", status, "totalAmount", cash_received, payment_method,
                      payment_reference, order_date
               FROM orders WHERE id = ?1 AND "farmId" = ?2 AND (is_deleted = 0 OR NOT ?3)"#,
            params![id, farm_id, live_only],
            |r| {
                Ok(StoredOrder {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    customer_id: r.get(2)?,
                    status: r.get(3)?,
                    total: money(r.get(4)?).0,
                    received: money(r.get(5)?).0,
                    method: r.get(6)?,
                    reference: r.get(7)?,
                    date: r.get(8)?,
                    items: Vec::new(),
                })
            },
        )
        .optional()?;
    let Some(mut order) = order else {
        return Ok(None);
    };
    let mut stmt = tx.prepare(
        r#"SELECT id, description, quantity, "totalPrice", "inventoryId", "livestockId",
                  egg_allocation_mode, egg_batch_id
           FROM order_items WHERE "orderId" = ?1 ORDER BY rowid"#,
    )?;
    order.items = stmt
        .query_map([id], |r| {
            Ok(StoredItem {
                id: r.get(0)?,
                description: r.get(1)?,
                quantity: r.get(2)?,
                total: money(r.get(3)?).0,
                inventory_id: r.get(4)?,
                livestock_id: r.get(5)?,
                egg_mode: r.get(6)?,
                egg_batch_id: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(order))
}

fn add_revenue(rows: &mut Vec<(String, Decimal)>, batch: &str, amount: Decimal) {
    match rows.iter_mut().find(|(b, _)| b == batch) {
        Some((_, sum)) => *sum = finance::round_money(*sum + amount),
        None => rows.push((batch.to_owned(), finance::round_money(amount))),
    }
}

/// `completeOrderInTransaction`: the goods leave stock, eggs come from the
/// oldest collections and the ledger row learns which flocks earned the money.
fn complete_order(
    tx: &Transaction<'_>,
    farm_id: &str,
    order: &StoredOrder,
    at: &str,
    fail: &str,
) -> Result<()> {
    if order.status == "COMPLETED" {
        return Ok(());
    }
    let mut revenue: Vec<(String, Decimal)> = Vec::new();
    for item in &order.items {
        if let Some(stock_id) = item.inventory_id.as_deref() {
            type Stock = (String, String, Option<String>, Option<String>);
            let stock: Option<Stock> = or_fail(
                tx.query_row(
                    r#"SELECT "stockLevel", "itemName", category, "eggCategoryId" FROM inventory
                       WHERE id = ?1 AND "farmId" = ?2"#,
                    params![stock_id, farm_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional(),
                fail,
            )?;
            let Some((level, name, category, egg_category)) = stock else {
                return Err(failed(format!(
                    "Inventory item missing for {}",
                    item.description
                )));
            };
            let level = money(Some(level)).0;
            let quantity = Decimal::from(item.quantity);
            let name = if name.is_empty() {
                &item.description
            } else {
                &name
            };
            let is_eggs = sale::is_egg_category(category.as_deref());
            if is_eggs {
                let batch = item
                    .egg_batch_id
                    .as_deref()
                    .filter(|b| item.egg_mode.as_deref() == Some("batch") && !b.is_empty());
                let scope = EggScope {
                    batch_id: batch,
                    category_id: egg_category
                        .as_deref()
                        .filter(|c| !c.is_empty() && !sale::is_unsorted(name, None)),
                };
                let available = or_fail(eggs_available(tx, farm_id, scope), fail)?;
                if available < item.quantity {
                    return Err(failed(format!(
                        "Insufficient egg stock for {name}. Available: {available}"
                    )));
                }
                let taken = or_fail(take_eggs(tx, farm_id, item.quantity, scope), fail)?;
                for (batch, eggs, amount) in sale::revenue_by_batch(item.total, &taken) {
                    or_fail(
                        tx.execute(
                            "INSERT INTO order_item_batch_allocations (id, order_item_id, batch_id, farm_id,
                                 eggs_used, revenue_amount, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                            params![
                                format!("{}:{batch}:{at}", item.id),
                                item.id,
                                batch,
                                farm_id,
                                eggs,
                                cents(amount, fail)?,
                                at
                            ],
                        ),
                        fail,
                    )?;
                    add_revenue(&mut revenue, &batch, amount);
                }
            } else if level < quantity {
                return Err(failed(format!("Insufficient stock for {name}")));
            }
            let next = (level - quantity).max(Decimal::ZERO);
            or_fail(
                tx.execute(
                    r#"UPDATE inventory SET "stockLevel" = ?2, "updatedAt" = ?3 WHERE id = ?1"#,
                    params![stock_id, Money(next).to_db_text(), at],
                ),
                fail,
            )?;
            // On the web an egg line stops here.
            if is_eggs {
                continue;
            }
        }
        if let Some(batch) = item.livestock_id.as_deref() {
            or_fail(
                tx.execute(
                    r#"UPDATE batches SET "currentCount" = "currentCount" - ?2, "updatedAt" = ?3 WHERE id = ?1"#,
                    params![batch, item.quantity, at],
                ),
                fail,
            )?;
            add_revenue(&mut revenue, batch, item.total);
        }
    }
    or_fail(
        tx.execute(
            "UPDATE orders SET status = 'COMPLETED', updated_at = ?2 WHERE id = ?1",
            params![order.id, at],
        ),
        fail,
    )?;
    upsert_ledger(
        tx,
        farm_id,
        LedgerOrder {
            order_id: &order.id,
            user_id: &order.user_id,
            customer_id: order.customer_id.as_deref(),
            total: order.total,
            received: order.received,
            method: order.method(),
            reference: order.reference.as_deref(),
            date: &order.date,
            summary: order.summary(),
            by_batch: &revenue,
        },
        at,
        fail,
    )
}

// ---------------------------------------------------------------- order.create

/// `getAuthoritativeSaleItem`: the farm's own price and stock for an item.
fn base_item(tx: &Transaction<'_>, farm_id: &str, item: &SaleItemArgs) -> Result<BaseItem> {
    let fail = sale::ORDER_FAILED;
    let asked = item.description.trim();
    let named = |fallback: String| {
        if asked.is_empty() {
            fallback
        } else {
            asked.to_owned()
        }
    };
    if let Some(id) = item.inventory() {
        type Stock = (
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let row: Option<Stock> = or_fail(
            tx.query_row(
                r#"SELECT i."itemName", i."stockLevel", i.category, i."costPerUnit", i."eggCategoryId",
                          c.name, c."sellingPrice"
                   FROM inventory i LEFT JOIN egg_categories c ON c.id = i."eggCategoryId"
                   WHERE i.id = ?1 AND i."farmId" = ?2 AND i.is_deleted = 0"#,
                params![id, farm_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .optional(),
            fail,
        )?;
        let Some((name, level, category, cost, egg_category, category_name, set_price)) = row
        else {
            return Err(failed(sale::STOCK_NOT_AVAILABLE));
        };
        let available = if sale::is_egg_category(category.as_deref()) {
            let any_size =
                item.from_one_flock() || sale::is_unsorted(&name, category_name.as_deref());
            let scope = EggScope {
                batch_id: item.egg_batch(),
                category_id: egg_category.as_deref().filter(|_| !any_size),
            };
            Decimal::from(or_fail(eggs_available(tx, farm_id, scope), fail)?)
        } else {
            money(Some(level)).0
        };
        let set_price = money(set_price).0;
        let (unit_price, price_source) = if set_price > Decimal::ZERO {
            (set_price, sale::SOURCE_CATEGORY)
        } else {
            (money(cost).0, sale::SOURCE_COST)
        };
        return Ok(BaseItem {
            description: named(name),
            unit_price,
            price_source,
            inventory_id: Some(id.to_owned()),
            livestock_id: None,
            available: Some(available),
        });
    }
    if let Some(id) = item.livestock() {
        type Flock = (String, i64, i64, Option<String>, Option<String>);
        let row: Option<Flock> = or_fail(
            tx.query_row(
                r#"SELECT "batchName", "initialCount", "currentCount", "initialCostActual", initial_actual_cost
                   FROM batches WHERE id = ?1 AND "farmId" = ?2 AND is_deleted = 0"#,
                params![id, farm_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional(),
            fail,
        )?;
        let Some((name, initial, current, cost, legacy_cost)) = row else {
            return Err(failed(sale::BATCH_NOT_AVAILABLE));
        };
        return Ok(BaseItem {
            description: named(name),
            unit_price: bird_price(money(cost.or(legacy_cost)), initial),
            price_source: sale::SOURCE_BATCH,
            inventory_id: None,
            livestock_id: Some(id.to_owned()),
            available: Some(Decimal::from(current)),
        });
    }
    Ok(BaseItem {
        description: asked.to_owned(),
        unit_price: item.unit_price.0,
        price_source: sale::SOURCE_MANUAL,
        inventory_id: None,
        livestock_id: None,
        available: None,
    })
}

/// What a bird cost to buy, which the web uses as its set price.
pub(crate) fn bird_price(cost: Money, initial_count: i64) -> Decimal {
    if initial_count > 0 {
        finance::round_money(cost.0 / Decimal::from(initial_count))
    } else {
        Decimal::ZERO
    }
}

struct Audit<'a> {
    id: String,
    attribute: String,
    old_value: Option<String>,
    new_value: String,
    reason: &'a str,
    action: &'a str,
    description: String,
    metadata: Option<Value>,
}

fn audit(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    order: &OrderCreateArgs,
    a: Audit<'_>,
) -> Result<()> {
    or_fail(
        tx.execute(
            "INSERT INTO audit_logs (id, table_name, record_id, attribute_name, old_value, new_value, reason,
                 user_id, farm_id, created_at, action_type, description, metadata)
             VALUES (?1, 'orders', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                a.id,
                order.id,
                a.attribute,
                a.old_value,
                a.new_value,
                a.reason,
                ctx.user_id,
                ctx.farm_id,
                order.at,
                a.action,
                a.description,
                a.metadata.map(|m| m.to_string())
            ],
        ),
        sale::ORDER_FAILED,
    )?;
    Ok(())
}

/// `createOrder`.
pub(crate) fn order_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: OrderCreateArgs,
) -> Result<OrderCreateArgs> {
    let fail = sale::ORDER_FAILED;
    let method = a.check(ctx)?;
    let settings = or_fail(sales_settings(tx, &ctx.farm_id), fail)?;
    let per_crate = or_fail(eggs_per_crate(tx, &ctx.farm_id), fail)?;
    let rules = SaleRules::new(
        ctx,
        settings.allow_worker_discounts,
        settings.discount_type,
        per_crate,
    );
    let chosen_date =
        finance::parse_log_date(a.order_date.as_deref()).map_err(|e| failed(e.to_string()))?;

    let mut lines: Vec<SaleLine> = Vec::with_capacity(a.items.len());
    for item in &a.items {
        let quantity = sale::stock_quantity(item, per_crate)?;
        let base = base_item(tx, &ctx.farm_id, item)?;
        lines.push(sale::price_line(item, quantity, base, &rules)?);
    }
    let t = sale::order_totals(&a, method, &lines, rules.can_override_price)?;
    let status = if t.is_paid { "PAID" } else { "PENDING" };
    let date = chosen_date.clone().unwrap_or_else(|| a.at.clone());
    let paid_at = (t.is_paid && !t.complete).then_some(date.as_str());

    or_fail(
        tx.execute(
            r#"INSERT INTO orders (id, "farmId", "customerId", subtotal_amount, tax_amount, "totalAmount",
                   currency, status, "discountAmount", payment_method, payment_reference,
                   payment_account_name, cash_received, created_at, order_date, paid_at, updated_at, user_id)
               VALUES (?1, ?2, ?3, ?4, '0', ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?13, ?16)"#,
            params![
                a.id,
                ctx.farm_id,
                a.customer(),
                cents(t.subtotal, fail)?,
                cents(t.total, fail)?,
                a.currency,
                status,
                cents(t.discount, fail)?,
                method.as_str(),
                a.reference(),
                a.account_name(),
                cents(t.cash, fail)?,
                a.at,
                date,
                paid_at,
                ctx.user_id
            ],
        ),
        fail,
    )?;
    for line in &lines {
        or_fail(
            tx.execute(
                r#"INSERT INTO order_items (id, "orderId", description, quantity, "unitPrice", "totalPrice",
                       "inventoryId", "livestockId", egg_allocation_mode, egg_batch_id,
                       line_discount_amount, line_discount_type)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"#,
                params![
                    line.id,
                    a.id,
                    line.description,
                    line.quantity,
                    cents(line.unit_price, fail)?,
                    cents(line.total, fail)?,
                    line.inventory_id,
                    line.livestock_id,
                    line.egg_allocation_mode,
                    line.egg_batch_id,
                    cents(line.discount, fail)?,
                    line.discount_type.as_str()
                ],
            ),
            fail,
        )?;
    }
    let order =
        or_fail(load_order(tx, &ctx.farm_id, &a.id, true), fail)?.ok_or_else(|| failed(fail))?;
    upsert_ledger(
        tx,
        &ctx.farm_id,
        LedgerOrder {
            order_id: &order.id,
            user_id: &ctx.user_id,
            customer_id: a.customer(),
            total: t.total,
            received: t.cash,
            method: method.as_str(),
            reference: a.reference(),
            date: &date,
            summary: order.summary(),
            by_batch: &[],
        },
        &a.at,
        fail,
    )?;
    if t.complete {
        complete_order(tx, &ctx.farm_id, &order, &a.at, fail)?;
    }
    if let Some(customer) = a.customer().filter(|_| t.outstanding > Decimal::ZERO) {
        change_balance(tx, &ctx.farm_id, customer, t.outstanding, &a.at, fail)?;
    }
    audit_order(tx, ctx, &a, &lines, &t, method, chosen_date, &rules)?;
    Ok(a)
}

/// Adds to (or, below zero, takes from) what a customer owes.
fn change_balance(
    tx: &Transaction<'_>,
    farm_id: &str,
    customer: &str,
    by: Decimal,
    at: &str,
    fail: &str,
) -> Result<()> {
    let owed: Option<String> = or_fail(
        tx.query_row(
            r#"SELECT "balanceOwed" FROM customers WHERE id = ?1 AND "farmId" = ?2"#,
            params![customer, farm_id],
            |r| r.get(0),
        )
        .optional(),
        fail,
    )?;
    let Some(owed) = owed else {
        return Err(failed(fail));
    };
    or_fail(
        tx.execute(
            r#"UPDATE customers SET "balanceOwed" = ?2, "updatedAt" = ?3 WHERE id = ?1"#,
            params![customer, cents(money(Some(owed)).0 + by, fail)?, at],
        ),
        fail,
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn audit_order(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: &OrderCreateArgs,
    lines: &[SaleLine],
    t: &sale::OrderTotals,
    method: sale::PaymentMethod,
    chosen_date: Option<String>,
    rules: &SaleRules,
) -> Result<()> {
    let items: Vec<Value> = lines
        .iter()
        .map(|l| {
            json!({
                "description": l.description,
                "quantity": l.quantity,
                "unitPrice": number(l.unit_price),
                "baseUnitPrice": number(l.base_unit_price),
                "basePriceSource": l.price_source,
            })
        })
        .collect();
    let new_value = json!({
        "totalAmount": number(t.total),
        "cashReceived": number(t.cash),
        "status": if t.is_paid { "PAID" } else { "PENDING" },
        "paymentMethod": method.as_str(),
    });
    audit(
        tx,
        ctx,
        a,
        Audit {
            id: a.audit_id.clone(),
            attribute: "create".into(),
            old_value: None,
            new_value: new_value.to_string(),
            reason: "Farm-gate sales entry",
            action: "ORDER_CREATED",
            description: if rules.can_override_price {
                "Sales order created by privileged operator".into()
            } else {
                "Sales order created with locked server-side pricing".into()
            },
            metadata: Some(json!({
                "cashReceived": number(t.cash),
                "subtotal": number(t.subtotal),
                "discount": number(t.discount),
                "taxAmount": 0,
                "selectedOrderDate": chosen_date,
                "canOverridePrice": rules.can_override_price,
                "items": items,
            })),
        },
    )?;
    if !rules.can_override_price {
        return Ok(());
    }
    for (i, line) in lines.iter().enumerate() {
        if line.base_unit_price > Decimal::ZERO
            && !sale::balances(line.base_unit_price, line.unit_price)
        {
            audit(
                tx,
                ctx,
                a,
                Audit {
                    id: format!("{}:price:{i}", a.audit_id),
                    attribute: format!("items.{i}.unitPrice"),
                    old_value: Some(format!("{:.2}", line.base_unit_price)),
                    new_value: format!("{:.2}", line.unit_price),
                    reason: "Manager/owner price override",
                    action: "PRICE_OVERRIDE",
                    description: format!("{} unit price overridden during sale", line.description),
                    metadata: None,
                },
            )?;
        }
    }
    if t.discount > Decimal::ZERO {
        audit(
            tx,
            ctx,
            a,
            Audit {
                id: format!("{}:discount", a.audit_id),
                attribute: "discountAmount".into(),
                old_value: Some("0.00".into()),
                new_value: format!("{:.2}", t.discount),
                reason: "Manager/owner discount override",
                action: "DISCOUNT_OVERRIDE",
                description: "Discount applied during sales entry".into(),
                metadata: None,
            },
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------- order.status

/// `updateOrderStatus`. Like the web it checks no sales permission, and every
/// failure reads "Failed to update status".
pub(crate) fn order_status(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: OrderStatusArgs,
) -> Result<OrderStatusArgs> {
    let fail = sale::STATUS_FAILED;
    let order =
        or_fail(load_order(tx, &ctx.farm_id, &a.id, false), fail)?.ok_or_else(|| failed(fail))?;
    if ctx.role == Role::Cashier && order.status == "PAID" && a.status != "PAID" {
        return Err(failed(sale::CASHIER_PAID));
    }
    if a.status == "COMPLETED" && order.status != "COMPLETED" {
        complete_order(tx, &ctx.farm_id, &order, &a.at, fail).map_err(|e| {
            tracing::warn!(error = %e, "completing an order failed");
            failed(fail)
        })?;
        return Ok(a);
    }
    or_fail(
        tx.execute(
            "UPDATE orders SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![a.id, a.status, a.at],
        ),
        fail,
    )?;
    if order.status == "COMPLETED" && a.status != "COMPLETED" {
        or_fail(return_goods(tx, &ctx.farm_id, &order, &a.at), fail)?;
    }
    Ok(a)
}

/// Undoes a completion: stock, eggs and birds go back.
fn return_goods(
    tx: &Transaction<'_>,
    farm_id: &str,
    order: &StoredOrder,
    at: &str,
) -> rusqlite::Result<()> {
    for item in &order.items {
        if let Some(stock_id) = &item.inventory_id {
            let (level, category): (String, Option<String>) = tx.query_row(
                r#"SELECT "stockLevel", category FROM inventory WHERE id = ?1"#,
                [stock_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let next = money(Some(level)).0 + Decimal::from(item.quantity);
            tx.execute(
                r#"UPDATE inventory SET "stockLevel" = ?2, "updatedAt" = ?3 WHERE id = ?1"#,
                params![stock_id, Money(next).to_db_text(), at],
            )?;
            if category.as_deref() == Some("EGGS") {
                return_eggs(tx, farm_id, item.quantity)?;
            }
        }
        if let Some(batch) = &item.livestock_id {
            tx.execute(
                r#"UPDATE batches SET "currentCount" = "currentCount" + ?2, "updatedAt" = ?3 WHERE id = ?1"#,
                params![batch, item.quantity, at],
            )?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- payment.record

/// `recordPayment`.
pub(crate) fn payment_record(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: PaymentRecordArgs,
) -> Result<PaymentRecordArgs> {
    let fail = sale::PAYMENT_FAILED;
    if !sale::can_record_payment(ctx) {
        return Err(DomainError::unauthorized(sale::PAYMENT_UNAUTHORIZED).into());
    }
    let amount = finance::round_money(a.amount.0);
    if amount <= Decimal::ZERO {
        return Err(DomainError::invalid("amount", sale::PAYMENT_AMOUNT).into());
    }
    let date = finance::parse_log_date(a.payment_date.as_deref())
        .map_err(|_| failed(fail))?
        .unwrap_or_else(|| a.at.clone());
    let balance: Option<String> = or_fail(
        tx.query_row(
            r#"SELECT "balanceOwed" FROM customers WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.customer_id, ctx.farm_id],
            |r| r.get(0),
        )
        .optional(),
        fail,
    )?;
    let Some(balance) = balance else {
        return Err(failed(sale::CUSTOMER_NOT_FOUND));
    };
    if sale::exceeds_balance(amount, money(Some(balance)).0) {
        return Err(failed(sale::PAYMENT_TOO_MUCH));
    }
    change_balance(tx, &ctx.farm_id, &a.customer_id, -amount, &a.at, fail)?;

    let Some(order_id) = a.order_id.as_deref().filter(|s| !s.is_empty()) else {
        return Ok(a);
    };
    let order = or_fail(load_order(tx, &ctx.farm_id, order_id, true), fail)?
        .ok_or_else(|| failed(sale::ORDER_NOT_FOUND))?;
    let received = finance::round_money(order.received + amount);
    let paid = sale::is_paid(order.total, received);
    or_fail(
        tx.execute(
            "UPDATE orders SET cash_received = ?2, status = ?3, paid_at = COALESCE(?4, paid_at), updated_at = ?5
             WHERE id = ?1",
            params![
                order.id,
                cents(received, fail)?,
                if paid { "PAID" } else { order.status.as_str() },
                paid.then_some(&date),
                a.at
            ],
        ),
        fail,
    )?;
    upsert_ledger(
        tx,
        &ctx.farm_id,
        LedgerOrder {
            order_id: &order.id,
            user_id: &ctx.user_id,
            customer_id: order.customer_id.as_deref(),
            total: order.total,
            received,
            method: order.method(),
            reference: order.reference.as_deref(),
            date: &date,
            summary: order.summary(),
            by_batch: &[],
        },
        &a.at,
        fail,
    )?;
    Ok(a)
}
