//! Stock items: `createInventoryItem`, `updateInventoryItem` and
//! `deleteInventoryItem` from the web's `inventory-actions.ts`.

use crate::apply::{or_fail, Result};
use crate::apply_finance::{upsert_health_expense, HealthItem};
use pl_domain::access::AuthContext;
use pl_domain::feed::{self, InventoryCreateArgs};
use pl_domain::inventory::{self as rules, InventoryDeleteArgs, InventoryUpdateArgs};
use pl_domain::{DomainError, Money};
use rusqlite::{params, OptionalExtension, Transaction};
use serde_json::{json, Value};

/// Decimal(15, 2) columns keep two places, as Postgres rounds them.
fn cents(m: Money, failure: &str) -> Result<Money> {
    m.to_cents_column()
        .ok_or_else(|| DomainError::failed(failure).into())
}

fn money(text: Option<String>) -> Option<Money> {
    text.and_then(|t| Money::from_db_text(&t).ok())
}

/// `supplierBelongsToFarm`: true when no supplier was given.
fn supplier_belongs(
    tx: &Transaction<'_>,
    farm_id: &str,
    id: Option<&str>,
) -> rusqlite::Result<bool> {
    let Some(id) = id.filter(|s| !s.is_empty()) else {
        return Ok(true);
    };
    tx.query_row(
        r#"SELECT 1 FROM suppliers WHERE id = ?1 AND "farmId" = ?2"#,
        params![id, farm_id],
        |_| Ok(()),
    )
    .optional()
    .map(|r| r.is_some())
}

pub(crate) fn inventory_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: InventoryCreateArgs,
) -> Result<InventoryCreateArgs> {
    feed::authorize_inventory(ctx)?;
    let fail = feed::ITEM_CREATE_FAILED;
    let supplier = a.supplier_id.as_deref().filter(|s| !s.is_empty());
    if !or_fail(supplier_belongs(tx, &ctx.farm_id, supplier), fail)? {
        return Err(DomainError::failed(rules::SUPPLIER_NOT_FOUND).into());
    }
    let stock = rules::normalized_stock(
        a.category.as_deref(),
        a.usage_type.as_deref(),
        a.stock_level,
    );
    let cost = a.cost_per_unit.map(|c| cents(c, fail)).transpose()?;
    or_fail(
        tx.execute(
            r#"INSERT INTO inventory (id, "itemName", "stockLevel", unit, category, "costPerUnit",
                   "usageType", "supplierId", "userId", "createdAt", "updatedAt", "farmId")
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10, ?11)"#,
            params![
                a.id,
                a.item_name,
                cents(stock, fail)?.to_db_text(),
                a.unit,
                a.category,
                cost.map(Money::to_db_text),
                a.usage_type,
                supplier,
                ctx.user_id,
                a.at,
                ctx.farm_id
            ],
        ),
        fail,
    )?;

    let sums = rules::purchase_money(
        stock,
        a.cost_per_unit,
        a.payment_plan.as_deref(),
        a.amount_paid,
        supplier.is_some(),
    );
    if sums.paid_now.0 > Money::ZERO.0 {
        let expense_id = a
            .expense_id
            .clone()
            .unwrap_or_else(|| format!("{}:purchase", a.id));
        or_fail(
            tx.execute(
                r#"INSERT INTO expenses (id, "farmId", user_id, amount, category, description, expense_date,
                       created_at, updated_at, "supplierId", is_deleted)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?7, ?8, 0)"#,
                params![
                    expense_id,
                    ctx.farm_id,
                    ctx.user_id,
                    cents(sums.paid_now, fail)?.to_db_text(),
                    rules::purchase_expense_category(a.category.as_deref()),
                    rules::purchase_description(&a.item_name, stock, &a.unit),
                    a.at,
                    supplier
                ],
            ),
            fail,
        )?;
    }
    if let (Some(supplier), true) = (supplier, sums.debt.0 > Money::ZERO.0) {
        let owed: Option<String> = or_fail(
            tx.query_row(
                r#"SELECT "balanceOwed" FROM suppliers WHERE id = ?1"#,
                [supplier],
                |r| r.get(0),
            )
            .optional(),
            fail,
        )?;
        let total = money(owed).unwrap_or(Money::ZERO) + sums.debt;
        or_fail(
            tx.execute(
                r#"UPDATE suppliers SET "balanceOwed" = ?2, "updatedAt" = ?3 WHERE id = ?1"#,
                params![supplier, cents(total, fail)?.to_db_text(), a.at],
            ),
            fail,
        )?;
    }
    Ok(a)
}

pub(crate) fn inventory_update(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: InventoryUpdateArgs,
) -> Result<InventoryUpdateArgs> {
    feed::authorize_inventory(ctx)?;
    let fail = rules::ITEM_UPDATE_FAILED;
    type Existing = (String, String, Option<String>, Option<String>);
    let existing: Option<Existing> = or_fail(
        tx.query_row(
            r#"SELECT "itemName", unit, category, "costPerUnit" FROM inventory
               WHERE id = ?1 AND "farmId" = ?2 AND is_deleted = 0"#,
            params![a.id, ctx.farm_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional(),
        fail,
    )?;
    let Some((old_name, old_unit, old_category, old_cost)) = existing else {
        return Err(DomainError::failed(rules::ITEM_NOT_FOUND).into());
    };
    let stock = cents(
        rules::normalized_stock(
            a.category.as_deref(),
            a.usage_type.as_deref(),
            a.stock_level,
        ),
        fail,
    )?;
    let cost = a.cost_per_unit.map(|c| cents(c, fail)).transpose()?;
    let supplier = a.supplier_id.as_deref().filter(|s| !s.is_empty());
    // Like Prisma, a field the form left out keeps its saved value.
    or_fail(
        tx.execute(
            r#"UPDATE inventory SET "itemName" = ?3, "stockLevel" = ?4, unit = ?5, category = ?6,
                   "costPerUnit" = COALESCE(?7, "costPerUnit"),
                   "supplierId" = COALESCE(?8, "supplierId"),
                   "usageType" = COALESCE(?9, "usageType"),
                   "updatedAt" = ?10
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![
                a.id,
                ctx.farm_id,
                a.item_name,
                stock.to_db_text(),
                a.unit,
                a.category,
                cost.map(Money::to_db_text),
                supplier,
                a.usage_type,
                a.at
            ],
        ),
        fail,
    )?;

    let old_cost = money(old_cost);
    if let Some(new_cost) = a.cost_per_unit {
        let changed = old_cost.is_none_or(|c| c.0 != new_cost.0);
        if rules::is_health_category(old_category.as_deref())
            && new_cost.0 >= Money::ZERO.0
            && changed
        {
            let item = HealthItem {
                name: old_name,
                unit: Some(old_unit),
                stock,
                cost: Some(new_cost),
            };
            upsert_health_expense(tx, ctx, &item, new_cost, &a.expense_id, &a.at, fail)?;
        }
    }
    Ok(a)
}

/// The deleted row as Prisma writes it into the delete log.
fn inventory_json(
    tx: &Transaction<'_>,
    id: &str,
    farm_id: &str,
) -> rusqlite::Result<Option<Value>> {
    tx.query_row(
        r#"SELECT id, "itemName", "stockLevel", unit, category, "userId", "createdAt", "updatedAt",
                  "farmId", "reorderLevel", "costPerUnit", "usageType", "eggCategoryId",
                  "supplierId", is_deleted, deleted_at
           FROM inventory WHERE id = ?1 AND "farmId" = ?2"#,
        params![id, farm_id],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "itemName": r.get::<_, String>(1)?,
                "stockLevel": r.get::<_, String>(2)?,
                "unit": r.get::<_, String>(3)?,
                "category": r.get::<_, Option<String>>(4)?,
                "userId": r.get::<_, String>(5)?,
                "createdAt": r.get::<_, String>(6)?,
                "updatedAt": r.get::<_, String>(7)?,
                "farmId": r.get::<_, String>(8)?,
                "reorderLevel": r.get::<_, Option<String>>(9)?,
                "costPerUnit": r.get::<_, Option<String>>(10)?,
                "usageType": r.get::<_, Option<String>>(11)?,
                "eggCategoryId": r.get::<_, Option<String>>(12)?,
                "supplierId": r.get::<_, Option<String>>(13)?,
                "isDeleted": r.get::<_, bool>(14)?,
                "deletedAt": r.get::<_, Option<String>>(15)?,
            }))
        },
    )
    .optional()
}

pub(crate) fn inventory_delete(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: InventoryDeleteArgs,
) -> Result<InventoryDeleteArgs> {
    feed::authorize_inventory(ctx)?;
    let a = a.validate()?;
    let fail = rules::ITEM_DELETE_FAILED;
    if let Some(row) = or_fail(inventory_json(tx, &a.id, &ctx.farm_id), fail)? {
        or_fail(
            tx.execute(
                "INSERT INTO delete_logs (id, user_id, farm_id, table_name, deleted_data_csv, deleted_at, reason)
                 VALUES (?1, ?2, ?3, 'inventory', ?4, ?5, ?6)",
                params![a.delete_log_id, ctx.user_id, ctx.farm_id, row.to_string(), a.at, a.reason],
            ),
            fail,
        )?;
    }
    let n = or_fail(
        tx.execute(
            r#"UPDATE inventory SET is_deleted = 1, deleted_at = ?3 WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id, a.at],
        ),
        fail,
    )?;
    if n == 0 {
        return Err(DomainError::failed(fail).into());
    }
    Ok(a)
}
