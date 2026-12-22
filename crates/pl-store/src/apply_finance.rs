//! The Finance hub's mutations: expenses with their flock split, ledger
//! entries (create, settle, delete), a flock's buying cost and health stock
//! prices, each as the web's server action does it.

use pl_domain::access::{Action, AuthContext, Module};
use pl_domain::finance::{
    self, BatchFinancialsArgs, ExpenseCreateArgs, HealthExpenseRepairArgs, HealthItemCostArgs,
    LedgerCreateArgs, LedgerDeleteArgs, LedgerSettleArgs,
};
use pl_domain::health::{is_health_category, same_name};
use pl_domain::{Decimal, DomainError, Money};
use rusqlite::{params, OptionalExtension, Transaction};
use serde_json::{json, Value};

use crate::apply::{or_fail, ApplyError, Result};

fn can_edit_finance(ctx: &AuthContext) -> bool {
    ctx.can(Module::Finance, Action::Edit)
}

fn cents(m: Money, failure: &str) -> Result<Money> {
    m.to_cents_column()
        .ok_or_else(|| DomainError::failed(failure).into())
}

fn money_text(text: Option<String>) -> Money {
    text.and_then(|t| Money::from_db_text(&t).ok())
        .unwrap_or(Money::ZERO)
}

fn nonempty(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.is_empty())
}

// ---------------------------------------------------------------- expenses

/// `createExpense`.
pub(crate) fn expense_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: ExpenseCreateArgs,
) -> Result<ExpenseCreateArgs> {
    if !can_edit_finance(ctx) {
        return Err(DomainError::unauthorized(finance::EXPENSE_UNAUTHORIZED).into());
    }
    if a.amount.0 <= Decimal::ZERO {
        return Err(DomainError::failed(finance::AMOUNT_POSITIVE).into());
    }
    let rows = finance::prepare_allocations(a.amount, a.allocation_mode, &a.allocations)
        .map_err(ApplyError::from)?;
    if let Some(supplier) = nonempty(&a.supplier_id) {
        let found: Option<String> = or_fail(
            tx.query_row(
                r#"SELECT id FROM suppliers WHERE id = ?1 AND "farmId" = ?2"#,
                params![supplier, ctx.farm_id],
                |r| r.get(0),
            )
            .optional(),
            finance::EXPENSE_FAILED,
        )?;
        if found.is_none() {
            return Err(DomainError::failed(finance::SUPPLIER_NOT_FOUND).into());
        }
    }
    check_allocation_batches(tx, ctx, &a)?;
    if a.allocation_ids.len() < rows.len() {
        return Err(DomainError::failed(finance::EXPENSE_FAILED).into());
    }
    let expense_date = finance::parse_log_date(a.expense_date.as_deref())
        .map_err(|_| DomainError::failed(finance::EXPENSE_FAILED))?
        .unwrap_or_else(|| a.at.clone());
    let amount = cents(a.amount, finance::EXPENSE_FAILED)?;
    or_fail(
        tx.execute(
            r#"INSERT INTO expenses (id, "farmId", user_id, amount, category, description, expense_date,
                   created_at, updated_at, batch_id, "supplierId", is_deleted)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, NULL, ?9, 0)"#,
            params![
                a.id,
                ctx.farm_id,
                ctx.user_id,
                amount.to_db_text(),
                finance::normalize_expense_category(&a.category),
                a.stored_description(),
                expense_date,
                a.at,
                nonempty(&a.supplier_id),
            ],
        ),
        finance::EXPENSE_FAILED,
    )?;
    for (row, id) in rows.iter().zip(&a.allocation_ids) {
        or_fail(
            tx.execute(
                "INSERT INTO expense_allocations (id, expense_id, batch_id, farm_id, allocated_amount,
                     allocation_percentage, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    a.id,
                    row.batch_id,
                    ctx.farm_id,
                    cents(row.allocated_amount, finance::EXPENSE_FAILED)?.to_db_text(),
                    row.allocation_percentage.map(|p| p.to_db_text()),
                    a.at
                ],
            ),
            finance::EXPENSE_FAILED,
        )?;
    }
    Ok(a)
}

/// `validateBatchesForAllocation`: each flock once, and all still active.
fn check_allocation_batches(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: &ExpenseCreateArgs,
) -> Result<()> {
    if a.allocations.is_empty() {
        return Ok(());
    }
    let mut ids: Vec<&str> = a.allocations.iter().map(|r| r.batch_id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != a.allocations.len() {
        return Err(DomainError::failed(finance::DUPLICATE_BATCH).into());
    }
    for id in ids {
        let active: Option<String> = or_fail(
            tx.query_row(
                r#"SELECT id FROM batches WHERE id = ?1 AND "farmId" = ?2 AND status = 'active' AND is_deleted = 0"#,
                params![id, ctx.farm_id],
                |r| r.get(0),
            )
            .optional(),
            finance::EXPENSE_FAILED,
        )?;
        if active.is_none() {
            return Err(DomainError::failed(finance::INACTIVE_BATCH).into());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- ledger

/// The row as Prisma's `JSON.stringify` writes it (decimals as strings).
fn ledger_json(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    id: &str,
) -> rusqlite::Result<Option<Value>> {
    tx.query_row(
        "SELECT id, farm_id, user_id, order_id, customer_id, type, category, amount, deposit_amount,
                outstanding_credit, payment_status, payment_method, reference_num, transaction_date,
                description, is_deleted, deleted_at, settled_at, created_at, updated_at
         FROM financial_transactions WHERE id = ?1 AND farm_id = ?2",
        params![id, ctx.farm_id],
        |r| {
            let dec = |i: usize| -> rusqlite::Result<String> { Ok(money_text(r.get(i)?).to_db_text()) };
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "farmId": r.get::<_, String>(1)?,
                "userId": r.get::<_, String>(2)?,
                "orderId": r.get::<_, Option<String>>(3)?,
                "customerId": r.get::<_, Option<String>>(4)?,
                "type": r.get::<_, String>(5)?,
                "category": r.get::<_, String>(6)?,
                "amount": dec(7)?,
                "depositAmount": dec(8)?,
                "outstandingCredit": dec(9)?,
                "paymentStatus": r.get::<_, String>(10)?,
                "paymentMethod": r.get::<_, String>(11)?,
                "referenceNum": r.get::<_, Option<String>>(12)?,
                "transactionDate": r.get::<_, String>(13)?,
                "description": r.get::<_, Option<String>>(14)?,
                "isDeleted": r.get::<_, bool>(15)?,
                "deletedAt": r.get::<_, Option<String>>(16)?,
                "settledAt": r.get::<_, Option<String>>(17)?,
                "createdAt": r.get::<_, String>(18)?,
                "updatedAt": r.get::<_, String>(19)?,
            }))
        },
    )
    .optional()
}

struct Audit<'a> {
    id: &'a str,
    record_id: &'a str,
    attribute: &'a str,
    old_value: Option<String>,
    new_value: Option<String>,
    action: &'a str,
    description: String,
    at: &'a str,
}

fn audit(tx: &Transaction<'_>, ctx: &AuthContext, a: Audit<'_>, failure: &str) -> Result<()> {
    or_fail(
        tx.execute(
            "INSERT INTO audit_logs (id, table_name, record_id, attribute_name, old_value, new_value,
                 user_id, farm_id, created_at, action_type, description)
             VALUES (?1, 'financial_transactions', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                a.id,
                a.record_id,
                a.attribute,
                a.old_value,
                a.new_value,
                ctx.user_id,
                ctx.farm_id,
                a.at,
                a.action,
                a.description
            ],
        ),
        failure,
    )?;
    Ok(())
}

/// `createFinancialTransaction` → `insertFinancialTransactionRecord`.
pub(crate) fn ledger_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: LedgerCreateArgs,
) -> Result<LedgerCreateArgs> {
    if !can_edit_finance(ctx) {
        return Err(DomainError::unauthorized(finance::LEDGER_UNAUTHORIZED).into());
    }
    let description = a.prepared_description().map_err(ApplyError::from)?;
    let date = finance::parse_log_date(a.transaction_date.as_deref())
        .map_err(|_| DomainError::failed(finance::TRANSACTION_FAILED))?
        .unwrap_or_else(|| a.at.clone());
    let amount = cents(a.amount, finance::TRANSACTION_FAILED)?;
    or_fail(
        tx.execute(
            "INSERT INTO financial_transactions (id, farm_id, user_id, type, category, amount, payment_status,
                 payment_method, reference_num, transaction_date, description, is_deleted, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, ?12, ?12)",
            params![
                a.id,
                ctx.farm_id,
                ctx.user_id,
                a.kind,
                a.category,
                amount.to_db_text(),
                a.payment_status,
                a.payment_method,
                nonempty(&a.reference_num),
                date,
                description,
                a.at
            ],
        ),
        finance::TRANSACTION_FAILED,
    )?;
    let row = or_fail(ledger_json(tx, ctx, &a.id), finance::TRANSACTION_FAILED)?;
    audit(
        tx,
        ctx,
        Audit {
            id: &a.audit_id,
            record_id: &a.id,
            attribute: "all",
            old_value: None,
            new_value: row.map(|v| v.to_string()),
            action: "FINANCIAL_TRANSACTION_CREATED",
            description: format!(
                "Logged {} of {} under {}",
                a.kind.to_lowercase(),
                finance::format_money_code(a.amount, &a.currency),
                a.category
            ),
            at: &a.at,
        },
        finance::TRANSACTION_FAILED,
    )?;
    Ok(a)
}

/// `settleTransaction`.
pub(crate) fn ledger_settle(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: LedgerSettleArgs,
) -> Result<LedgerSettleArgs> {
    if !can_edit_finance(ctx) {
        return Err(DomainError::unauthorized(finance::LEDGER_UNAUTHORIZED).into());
    }
    let existing: Option<(Option<String>, Option<String>, String, String)> = or_fail(
        tx.query_row(
            "SELECT description, reference_num, payment_status, amount FROM financial_transactions
             WHERE id = ?1 AND farm_id = ?2",
            params![a.id, ctx.farm_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional(),
        finance::SETTLE_FAILED,
    )?;
    let Some((description, reference, status, amount)) = existing else {
        return Err(DomainError::failed(finance::NOT_FOUND).into());
    };
    let suffix = a.settled_suffix();
    let description = match description.filter(|d| !d.is_empty()) {
        Some(d) => format!("{d} | {suffix}"),
        None => suffix,
    };
    or_fail(
        tx.execute(
            "UPDATE financial_transactions SET payment_status = 'PAID', reference_num = ?3, description = ?4,
                 settled_at = ?5, updated_at = ?5
             WHERE id = ?1 AND farm_id = ?2",
            params![
                a.id,
                ctx.farm_id,
                nonempty(&a.reference_num).map(str::to_string).or(reference),
                description,
                a.at
            ],
        ),
        finance::SETTLE_FAILED,
    )?;
    audit(
        tx,
        ctx,
        Audit {
            id: &a.audit_id,
            record_id: &a.id,
            attribute: "paymentStatus",
            old_value: Some(status),
            new_value: Some("PAID".into()),
            action: "FINANCIAL_TRANSACTION_SETTLED",
            description: format!(
                "Settled outstanding transaction #{} of {}",
                a.id,
                finance::format_money_code(money_text(Some(amount)), &a.currency)
            ),
            at: &a.at,
        },
        finance::SETTLE_FAILED,
    )?;
    Ok(a)
}

/// `deleteFinancialTransaction`: a soft delete with its reason kept.
pub(crate) fn ledger_delete(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: LedgerDeleteArgs,
) -> Result<LedgerDeleteArgs> {
    if !can_edit_finance(ctx) {
        return Err(DomainError::unauthorized(finance::LEDGER_UNAUTHORIZED).into());
    }
    let a = a.validate().map_err(ApplyError::from)?;
    let Some(row) = or_fail(ledger_json(tx, ctx, &a.id), finance::DELETE_FAILED)? else {
        return Err(DomainError::failed(finance::NOT_FOUND).into());
    };
    or_fail(
        tx.execute(
            "INSERT INTO delete_logs (id, user_id, farm_id, table_name, deleted_data_csv, deleted_at, reason)
             VALUES (?1, ?2, ?3, 'financial_transactions', ?4, ?5, ?6)",
            params![a.delete_log_id, ctx.user_id, ctx.farm_id, row.to_string(), a.at, a.reason.trim()],
        ),
        finance::DELETE_FAILED,
    )?;
    or_fail(
        tx.execute(
            "UPDATE financial_transactions SET is_deleted = 1, deleted_at = ?3, updated_at = ?3
             WHERE id = ?1 AND farm_id = ?2",
            params![a.id, ctx.farm_id, a.at],
        ),
        finance::DELETE_FAILED,
    )?;
    audit(
        tx,
        ctx,
        Audit {
            id: &a.audit_id,
            record_id: &a.id,
            attribute: "isDeleted",
            old_value: Some("false".into()),
            new_value: Some("true".into()),
            action: "FINANCIAL_TRANSACTION_DELETED",
            description: format!(
                "Deleted financial transaction #{}. Reason: {}",
                a.id, a.reason
            ),
            at: &a.at,
        },
        finance::DELETE_FAILED,
    )?;
    Ok(a)
}

// ---------------------------------------------------------------- costs the hub asks for

/// `updateBatchFinancials`: the flock's buying cost, and an expense for each part.
pub(crate) fn batch_financials(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: BatchFinancialsArgs,
) -> Result<BatchFinancialsArgs> {
    if !can_edit_finance(ctx) {
        return Err(DomainError::unauthorized(finance::BATCH_COST_UNAUTHORIZED).into());
    }
    let batch: Option<(String, String)> = or_fail(
        tx.query_row(
            r#"SELECT "batchName", "arrivalDate" FROM batches WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional(),
        finance::BATCH_COST_FAILED,
    )?;
    let Some((name, arrival)) = batch else {
        return Err(DomainError::failed(finance::BATCH_COST_FAILED).into());
    };
    or_fail(
        tx.execute(
            r#"UPDATE batches SET "initialCostActual" = ?3, "initialCostCarriage" = ?4, "initialCostOther" = ?5,
                   "updatedAt" = ?6
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![
                a.id,
                ctx.farm_id,
                cents(a.actual_cost, finance::BATCH_COST_FAILED)?.to_db_text(),
                cents(a.carriage_inward, finance::BATCH_COST_FAILED)?.to_db_text(),
                a.other_json(),
                a.at
            ],
        ),
        finance::BATCH_COST_FAILED,
    )?;
    let lines = a.expense_lines();
    if a.expense_ids.len() < lines.len() {
        return Err(DomainError::failed(finance::BATCH_COST_FAILED).into());
    }
    for ((category, amount, label), id) in lines.into_iter().zip(&a.expense_ids) {
        let description = match (category, label) {
            ("EQUIPMENT", _) => format!("Initial cost for {name}"),
            ("MAINTENANCE", _) => format!("Carriage for {name}"),
            (_, Some(label)) => format!("{label} (Initial for {name})"),
            _ => format!("(Initial for {name})"),
        };
        or_fail(
            tx.execute(
                r#"INSERT INTO expenses (id, "farmId", user_id, amount, category, description, expense_date,
                       created_at, updated_at, batch_id, is_deleted)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, 0)"#,
                params![
                    id,
                    ctx.farm_id,
                    ctx.user_id,
                    cents(amount, finance::BATCH_COST_FAILED)?.to_db_text(),
                    category,
                    description,
                    arrival,
                    a.at,
                    a.id
                ],
            ),
            finance::BATCH_COST_FAILED,
        )?;
    }
    Ok(a)
}

/// `getHealthStockBillableQuantity`: stock on hand plus the doses on schedules
/// that are not cancelled.
pub fn health_billable_quantity(
    conn: &rusqlite::Connection,
    farm_id: &str,
    item_name: &str,
    stock: Decimal,
) -> rusqlite::Result<Decimal> {
    let mut scheduled = Decimal::ZERO;
    for sql in [
        r#"SELECT "vaccineName", quantity, status FROM vaccination_schedules WHERE "farmId" = ?1"#,
        r#"SELECT "medicationName", quantity, status FROM medication_schedules WHERE "farmId" = ?1"#,
    ] {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([farm_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (name, qty, status) = row?;
            if !same_name(&name, item_name) || status.to_uppercase() == "CANCELLED" {
                continue;
            }
            let q = money_text(qty).0;
            if q > Decimal::ZERO {
                scheduled += q;
            }
        }
    }
    Ok((stock + scheduled).max(stock).max(scheduled))
}

/// `upsertHealthStockCostExpense`; true when an expense was written.
pub(crate) fn upsert_health_expense(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    item: &HealthItem,
    cost: Money,
    new_id: &str,
    at: &str,
    failure: &str,
) -> Result<bool> {
    let qty = or_fail(
        health_billable_quantity(tx, &ctx.farm_id, &item.name, item.stock.0),
        failure,
    )?;
    let total = cost.0 * qty;
    let description = finance::health_stock_cost_description(
        &item.name,
        qty,
        item.unit
            .as_deref()
            .filter(|u| !u.is_empty())
            .unwrap_or("dose"),
    );
    let existing = or_fail(existing_health_expense(tx, ctx, &item.name), failure)?;
    if total <= Decimal::ZERO {
        return Ok(false);
    }
    let amount = cents(Money(total), failure)?.to_db_text();
    match existing {
        Some(id) => or_fail(
            tx.execute(
                "UPDATE expenses SET amount = ?2, description = ?3, updated_at = ?4 WHERE id = ?1",
                params![id, amount, description, at],
            ),
            failure,
        )?,
        None => or_fail(
            tx.execute(
                r#"INSERT INTO expenses (id, "farmId", user_id, amount, category, description, expense_date,
                       created_at, updated_at, is_deleted)
                   VALUES (?1, ?2, ?3, ?4, 'MEDICATION', ?5, ?6, ?6, ?6, 0)"#,
                params![new_id, ctx.farm_id, ctx.user_id, amount, description, at],
            ),
            failure,
        )?,
    };
    Ok(true)
}

/// The newest live expense whose description starts "Health stock cost: {name}".
fn existing_health_expense(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    name: &str,
) -> rusqlite::Result<Option<String>> {
    let prefix = format!("{} {name}", finance::HEALTH_STOCK_COST_PREFIX);
    tx.query_row(
        r#"SELECT id FROM expenses
           WHERE "farmId" = ?1 AND is_deleted = 0 AND substr(description, 1, length(?2)) = ?2
           ORDER BY created_at DESC, rowid DESC LIMIT 1"#,
        params![ctx.farm_id, prefix],
        |r| r.get(0),
    )
    .optional()
}

/// name, unit, stock level, cost per unit, category.
type HealthItemRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

pub(crate) struct HealthItem {
    pub(crate) name: String,
    pub(crate) unit: Option<String>,
    pub(crate) stock: Money,
    pub(crate) cost: Option<Money>,
}

fn health_item(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    id: &str,
) -> rusqlite::Result<Option<HealthItem>> {
    let row: Option<HealthItemRow> = tx
        .query_row(
            r#"SELECT "itemName", unit, "stockLevel", "costPerUnit", category FROM inventory
               WHERE id = ?1 AND "farmId" = ?2 AND is_deleted = 0"#,
            params![id, ctx.farm_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    Ok(row
        .filter(|r| is_health_category(r.4.as_deref()))
        .map(|(name, unit, stock, cost, _)| HealthItem {
            name,
            unit,
            stock: money_text(stock),
            cost: cost.and_then(|c| Money::from_db_text(&c).ok()),
        }))
}

/// `setHealthItemCost`: price the item, then log (or update) its purchase.
pub(crate) fn health_item_cost(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: HealthItemCostArgs,
) -> Result<HealthItemCostArgs> {
    if !can_edit_finance(ctx) {
        return Err(DomainError::unauthorized(finance::HEALTH_COST_UNAUTHORIZED).into());
    }
    if a.cost_per_unit.0 < Decimal::ZERO {
        return Err(DomainError::failed(finance::VALID_COST).into());
    }
    let Some(item) = or_fail(
        health_item(tx, ctx, &a.inventory_id),
        finance::ITEM_NOT_FOUND,
    )?
    else {
        return Err(DomainError::failed(finance::ITEM_NOT_FOUND).into());
    };
    let cost = cents(a.cost_per_unit, finance::VALID_COST)?;
    or_fail(
        tx.execute(
            r#"UPDATE inventory SET "costPerUnit" = ?2, "updatedAt" = ?3 WHERE id = ?1"#,
            params![a.inventory_id, cost.to_db_text(), a.at],
        ),
        finance::ITEM_NOT_FOUND,
    )?;
    upsert_health_expense(
        tx,
        ctx,
        &item,
        a.cost_per_unit,
        &a.expense_id,
        &a.at,
        finance::ITEM_NOT_FOUND,
    )?;
    Ok(a)
}

/// `repairMissingHealthStockExpenses`: priced health stock with no purchase expense.
pub(crate) fn health_expense_repair(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: HealthExpenseRepairArgs,
) -> Result<HealthExpenseRepairArgs> {
    if !can_edit_finance(ctx) {
        return Ok(a);
    }
    const FAILED: &str = "Failed to repair health stock expenses";
    for (inventory_id, expense_id) in &a.items {
        let Some(item) = or_fail(health_item(tx, ctx, inventory_id), FAILED)? else {
            continue;
        };
        let Some(cost) = item.cost.filter(|c| c.0 > Decimal::ZERO) else {
            continue;
        };
        if or_fail(existing_health_expense(tx, ctx, &item.name), FAILED)?.is_some() {
            continue;
        }
        upsert_health_expense(tx, ctx, &item, cost, expense_id, &a.at, FAILED)?;
    }
    Ok(a)
}
