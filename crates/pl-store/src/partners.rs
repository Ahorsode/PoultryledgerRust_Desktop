//! Customers and suppliers: the card lists (`getCustomerStats`,
//! `getSupplierStats`) and the statements (`statement-actions.ts`).
//!
//! As on the web, totals read every order and stock item linked to the
//! profile, deleted ones included.

use pl_domain::money::Money;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::Result;

/// One profile card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PartnerStatView {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub created_at: String,
    pub balance_owed: String,
    /// Sales for a customer, stock items for a supplier.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub order_count: i64,
    /// Spent by the customer, or paid to the supplier (stock level × cost).
    pub total_spent: String,
}

/// id, name, phone, email, address, created, balance.
type ProfileRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
);

fn money(text: Option<String>) -> Money {
    text.and_then(|t| Money::from_db_text(&t).ok())
        .unwrap_or(Money::ZERO)
}

fn text(m: Money) -> String {
    m.to_db_text()
}

/// `getCustomerStats`: no sort order on the web, so the order they were added.
pub fn customer_stats(conn: &Connection, farm_id: &str) -> Result<Vec<PartnerStatView>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, name, phone, email, address, "createdAt", "balanceOwed" FROM customers
           WHERE "farmId" = ?1 ORDER BY "createdAt", rowid"#,
    )?;
    let mut totals = conn.prepare(r#"SELECT "totalAmount" FROM orders WHERE "customerId" = ?1"#)?;
    let rows: Vec<ProfileRow> = stmt
        .query_map([farm_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<std::result::Result<_, _>>()?;
    rows.into_iter()
        .map(|(id, name, phone, email, address, created_at, balance)| {
            let amounts: Vec<Money> = totals
                .query_map([&id], |r| r.get::<_, Option<String>>(0))?
                .map(|t| t.map(money))
                .collect::<std::result::Result<_, _>>()?;
            Ok(PartnerStatView {
                order_count: amounts.len() as i64,
                total_spent: text(amounts.into_iter().sum()),
                balance_owed: text(money(Some(balance))),
                id,
                name,
                phone,
                email,
                address,
                created_at,
            })
        })
        .collect()
}

/// `getSupplierStats`: by name.
pub fn supplier_stats(conn: &Connection, farm_id: &str) -> Result<Vec<PartnerStatView>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, name, phone, email, address, "createdAt", "balanceOwed" FROM suppliers
           WHERE "farmId" = ?1 ORDER BY name, rowid"#,
    )?;
    let mut stock = conn
        .prepare(r#"SELECT "stockLevel", "costPerUnit" FROM inventory WHERE "supplierId" = ?1"#)?;
    let rows: Vec<ProfileRow> = stmt
        .query_map([farm_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<std::result::Result<_, _>>()?;
    rows.into_iter()
        .map(|(id, name, phone, email, address, created_at, balance)| {
            let values: Vec<Money> = stock
                .query_map([&id], |r| Ok(money(r.get(0)?) * money(r.get(1)?)))?
                .collect::<std::result::Result<_, _>>()?;
            Ok(PartnerStatView {
                order_count: values.len() as i64,
                total_spent: text(values.into_iter().sum()),
                balance_owed: text(money(Some(balance))),
                id,
                name,
                phone,
                email,
                address,
                created_at,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StatementItemView {
    pub description: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub quantity: i64,
    pub total_price: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StatementOrderView {
    pub id: String,
    pub status: String,
    pub order_date: String,
    pub created_at: String,
    pub total_amount: String,
    pub discount_amount: String,
    pub items: Vec<StatementItemView>,
}

/// One line of a supplier's statement: a stock item bought or an expense paid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SupplierEntryView {
    /// `inv-…` or `exp-…`.
    pub id: String,
    /// "Inventory" or "Expense".
    #[serde(rename = "type")]
    pub kind: String,
    pub name: Option<String>,
    pub date: String,
    pub amount: String,
    /// Stock: level, unit and cost; expense: its category.
    pub stock_level: Option<String>,
    pub unit: Option<String>,
    pub cost_per_unit: Option<String>,
    pub category: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StatementView {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub balance_owed: String,
    /// A customer's orders, newest first.
    pub orders: Vec<StatementOrderView>,
    /// A supplier's stock items and expenses, newest first.
    pub entries: Vec<SupplierEntryView>,
}

type Head = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

fn head(conn: &Connection, table: &str, farm_id: &str, id: &str) -> Result<Option<Head>> {
    let sql = format!(
        r#"SELECT id, name, phone, email, address, "balanceOwed" FROM {table} WHERE id = ?1 AND "farmId" = ?2"#
    );
    Ok(conn
        .query_row(&sql, params![id, farm_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .optional()?)
}

fn statement((id, name, phone, email, address, balance): Head) -> StatementView {
    StatementView {
        id,
        name,
        phone,
        email,
        address,
        balance_owed: text(money(Some(balance))),
        orders: Vec::new(),
        entries: Vec::new(),
    }
}

/// `getCustomerStatement`; the page sorts by order date (or created date), newest first.
pub fn customer_statement(
    conn: &Connection,
    farm_id: &str,
    id: &str,
) -> Result<Option<StatementView>> {
    let Some(h) = head(conn, "customers", farm_id, id)? else {
        return Ok(None);
    };
    let mut view = statement(h);
    let mut stmt = conn.prepare(
        r#"SELECT id, status, order_date, created_at, "totalAmount", "discountAmount" FROM orders
           WHERE "customerId" = ?1 ORDER BY COALESCE(order_date, created_at) DESC, rowid DESC"#,
    )?;
    let mut items = conn.prepare(
        r#"SELECT description, quantity, "totalPrice" FROM order_items WHERE "orderId" = ?1 ORDER BY rowid"#,
    )?;
    let orders: Vec<(String, String, String, String, String, String)> = stmt
        .query_map([id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<std::result::Result<_, _>>()?;
    for (oid, status, order_date, created_at, total, discount) in orders {
        let lines = items
            .query_map([&oid], |r| {
                Ok(StatementItemView {
                    description: r.get(0)?,
                    quantity: r.get(1)?,
                    total_price: text(money(r.get(2)?)),
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        view.orders.push(StatementOrderView {
            id: oid,
            status,
            order_date,
            created_at,
            total_amount: text(money(Some(total))),
            discount_amount: text(money(Some(discount))),
            items: lines,
        });
    }
    Ok(Some(view))
}

/// `getSupplierStatement` plus the page's merge of stock items and expenses.
pub fn supplier_statement(
    conn: &Connection,
    farm_id: &str,
    id: &str,
) -> Result<Option<StatementView>> {
    let Some(h) = head(conn, "suppliers", farm_id, id)? else {
        return Ok(None);
    };
    let mut view = statement(h);
    let mut stock = conn.prepare(
        r#"SELECT id, "itemName", "createdAt", "stockLevel", "costPerUnit", unit FROM inventory
           WHERE "supplierId" = ?1 ORDER BY "createdAt" DESC, rowid DESC"#,
    )?;
    let mut entries: Vec<SupplierEntryView> = stock
        .query_map([id], |r| {
            let level = money(r.get(3)?);
            let cost = money(r.get(4)?);
            Ok(SupplierEntryView {
                id: format!("inv-{}", r.get::<_, String>(0)?),
                kind: "Inventory".into(),
                name: r.get(1)?,
                date: r.get(2)?,
                amount: text(level * cost),
                stock_level: Some(text(level)),
                unit: r.get(5)?,
                cost_per_unit: Some(text(cost)),
                category: None,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut expenses = conn.prepare(
        r#"SELECT id, description, expense_date, amount, category FROM expenses
           WHERE "supplierId" = ?1 ORDER BY expense_date DESC, rowid DESC"#,
    )?;
    for e in expenses.query_map([id], |r| {
        Ok(SupplierEntryView {
            id: format!("exp-{}", r.get::<_, String>(0)?),
            kind: "Expense".into(),
            name: r.get(1)?,
            date: r.get(2)?,
            amount: text(money(r.get(3)?)),
            stock_level: None,
            unit: None,
            cost_per_unit: None,
            category: r.get(4)?,
        })
    })? {
        entries.push(e?);
    }
    // `.sort((a, b) => b.date - a.date)`: a stable sort, newest first.
    entries.sort_by(|a, b| {
        let t = |d: &str| pl_domain::time::epoch_millis(d).unwrap_or(0);
        t(&b.date).cmp(&t(&a.date))
    });
    view.entries = entries;
    Ok(Some(view))
}
