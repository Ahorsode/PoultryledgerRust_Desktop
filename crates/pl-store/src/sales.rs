//! The sales screen's reads: everything the web's `sales/page.tsx` loads.

use std::collections::BTreeMap;

use pl_domain::access::AuthContext;
use pl_domain::sale;
use pl_domain::Money;
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::apply_sales::{bird_price, eggs_per_crate, sales_settings};
use crate::inventory::{active_egg_stock, EggStockView};
use crate::views::PersonView;
use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SaleCustomerView {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
}

/// An egg stock item that has eggs to sell (`getSellableEggInventory`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SaleEggItemView {
    pub id: String,
    pub item_name: String,
    /// In eggs.
    pub stock_level: String,
    /// Per crate: the category's price, or the item's cost when it has no category.
    pub selling_price: Option<String>,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
}

/// A flock whose birds can be sold (`getAllBatches`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SaleFlockView {
    pub id: String,
    pub batch_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current_count: i64,
    /// Buying cost per bird, which is the set price; "0" when not known.
    pub base_price: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct OrderItemView {
    pub id: String,
    pub description: String,
    /// Eggs for an egg line, birds for a flock.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub quantity: i64,
    pub unit_price: String,
    pub total_price: String,
    pub inventory_id: Option<String>,
    pub livestock_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct OrderCustomerView {
    pub name: String,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub balance_owed: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct OrderView {
    pub id: String,
    pub customer_id: Option<String>,
    /// Given by the server's sequence; empty until the order has synced.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub invoice_number: Option<i64>,
    pub subtotal_amount: String,
    pub tax_amount: String,
    pub total_amount: String,
    pub discount_amount: String,
    pub status: String,
    pub order_date: String,
    pub paid_at: Option<String>,
    pub customer: Option<OrderCustomerView>,
    pub items: Vec<OrderItemView>,
    pub user: Option<PersonView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SalesPageView {
    /// The 50 newest live orders.
    pub orders: Vec<OrderView>,
    /// Every live order, so the numbering survives the 50-row limit.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub order_count: i64,
    pub customers: Vec<SaleCustomerView>,
    pub egg_items: Vec<SaleEggItemView>,
    pub egg_stock: EggStockView,
    /// Eggs left from active layer flocks, by egg category (`getEggFifoAvailabilityMap`).
    #[cfg_attr(feature = "ts", ts(type = "Record<string, number>"))]
    pub eggs_by_category: BTreeMap<String, i64>,
    pub flocks: Vec<SaleFlockView>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub eggs_per_crate: i64,
    pub allow_batch_override: bool,
    pub allow_worker_discounts: bool,
    /// "flat", "percent" or "item".
    pub default_discount_type: String,
    pub can_override_price: bool,
    /// Shows "Record payment"; the action has its own check.
    pub can_record_payment: bool,
}

fn amount(text: Option<String>) -> Money {
    text.and_then(|t| Money::from_db_text(&t).ok())
        .unwrap_or(Money::ZERO)
}

fn text(t: Option<String>) -> String {
    amount(t).to_db_text()
}

/// Live orders, newest first; `getAllOrders` takes 50.
pub fn orders(conn: &Connection, farm_id: &str, limit: Option<u32>) -> Result<Vec<OrderView>> {
    let mut stmt = conn.prepare(
        r#"SELECT o.id, o."customerId", o.invoice_number, o.subtotal_amount, o.tax_amount, o."totalAmount",
                  o."discountAmount", o.status, o.order_date, o.paid_at,
                  c.name, c.phone, c.address, c."balanceOwed", u.firstname, u.surname, u.role
           FROM orders o
           LEFT JOIN customers c ON c.id = o."customerId"
           LEFT JOIN users u ON u.id = o.user_id
           WHERE o."farmId" = ?1 AND o.is_deleted = 0
           ORDER BY o.order_date DESC, o.rowid DESC LIMIT ?2"#,
    )?;
    let mut orders = stmt
        .query_map(params![farm_id, limit.map_or(-1, i64::from)], |r| {
            let customer: Option<String> = r.get(10)?;
            let role: Option<String> = r.get(16)?;
            Ok(OrderView {
                id: r.get(0)?,
                customer_id: r.get(1)?,
                invoice_number: r.get(2)?,
                subtotal_amount: text(r.get(3)?),
                tax_amount: text(r.get(4)?),
                total_amount: text(r.get(5)?),
                discount_amount: text(r.get(6)?),
                status: r.get(7)?,
                order_date: r.get(8)?,
                paid_at: r.get(9)?,
                customer: match customer {
                    Some(name) => Some(OrderCustomerView {
                        name,
                        phone: r.get(11)?,
                        address: r.get(12)?,
                        balance_owed: text(r.get(13)?),
                    }),
                    None => None,
                },
                items: Vec::new(),
                user: match role {
                    Some(role) => Some(PersonView::new(r.get(14)?, r.get(15)?, role)),
                    None => None,
                },
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut stmt = conn.prepare(
        r#"SELECT id, description, quantity, "unitPrice", "totalPrice", "inventoryId", "livestockId"
           FROM order_items WHERE "orderId" = ?1 ORDER BY rowid"#,
    )?;
    for order in &mut orders {
        order.items = stmt
            .query_map([&order.id], |r| {
                Ok(OrderItemView {
                    id: r.get(0)?,
                    description: r.get(1)?,
                    quantity: r.get(2)?,
                    unit_price: text(r.get(3)?),
                    total_price: text(r.get(4)?),
                    inventory_id: r.get(5)?,
                    livestock_id: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
    }
    Ok(orders)
}

fn egg_items(conn: &Connection, farm_id: &str) -> Result<Vec<SaleEggItemView>> {
    let mut stmt = conn.prepare(
        r#"SELECT i.id, i."itemName", i."stockLevel", i."costPerUnit", c.id, c.name, c."sellingPrice"
           FROM inventory i LEFT JOIN egg_categories c ON c.id = i."eggCategoryId"
           WHERE i."farmId" = ?1 AND i.is_deleted = 0
             AND (i.category IN ('EGG', 'EGGS', 'EGG_STOCK', 'EGG_INVENTORY') OR i."eggCategoryId" IS NOT NULL)
           ORDER BY i."itemName", i.rowid"#,
    )?;
    let rows = stmt
        .query_map([farm_id], |r| {
            let cost: Option<String> = r.get(3)?;
            let price: Option<String> = r.get(6)?;
            Ok(SaleEggItemView {
                id: r.get(0)?,
                item_name: r.get(1)?,
                stock_level: text(r.get(2)?),
                selling_price: price.or(cost).map(|p| text(Some(p))),
                category_id: r.get(4)?,
                category_name: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter(|i| amount(Some(i.stock_level.clone())).0 > Money::ZERO.0)
        .collect())
}

fn eggs_by_category(conn: &Connection, farm_id: &str) -> Result<BTreeMap<String, i64>> {
    let mut stmt = conn.prepare(
        r#"SELECT COALESCE(e."categoryId", '__uncategorized__'), SUM(e."eggsRemaining")
           FROM egg_production e
           JOIN batches b ON b.id = e."batchId"
           WHERE e."farmId" = ?1 AND e.is_deleted = 0 AND e."eggsRemaining" > 0
             AND lower(b.status) = 'active' AND b.type = 'POULTRY_LAYER' AND b.is_deleted = 0
           GROUP BY 1"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn flocks(conn: &Connection, farm_id: &str) -> Result<Vec<SaleFlockView>> {
    let mut stmt = conn.prepare(
        r#"SELECT id, "batchName", "currentCount", "initialCount",
                  COALESCE("initialCostActual", initial_actual_cost)
           FROM batches WHERE "farmId" = ?1 AND is_deleted = 0
           ORDER BY "arrivalDate" DESC, rowid"#,
    )?;
    let rows = stmt.query_map([farm_id], |r| {
        Ok(SaleFlockView {
            id: r.get(0)?,
            batch_name: r.get(1)?,
            current_count: r.get(2)?,
            base_price: Money(bird_price(amount(r.get(4)?), r.get(3)?)).to_db_text(),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn sales_page(conn: &Connection, ctx: &AuthContext) -> Result<SalesPageView> {
    let farm = ctx.farm_id.as_str();
    let settings = sales_settings(conn, farm)?;
    let mut stmt = conn.prepare(
        r#"SELECT id, name, phone FROM customers WHERE "farmId" = ?1 ORDER BY name, rowid"#,
    )?;
    let customers = stmt
        .query_map([farm], |r| {
            Ok(SaleCustomerView {
                id: r.get(0)?,
                name: r.get(1)?,
                phone: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(SalesPageView {
        orders: orders(conn, farm, Some(50))?,
        order_count: conn.query_row(
            r#"SELECT count(*) FROM orders WHERE "farmId" = ?1 AND is_deleted = 0"#,
            params![farm],
            |r| r.get(0),
        )?,
        customers,
        egg_items: egg_items(conn, farm)?,
        egg_stock: active_egg_stock(conn, farm)?,
        eggs_by_category: eggs_by_category(conn, farm)?,
        flocks: flocks(conn, farm)?,
        eggs_per_crate: eggs_per_crate(conn, farm)?,
        allow_batch_override: settings.allow_batch_override,
        allow_worker_discounts: settings.allow_worker_discounts,
        default_discount_type: settings.discount_type.as_str().into(),
        can_override_price: sale::can_override_price(ctx),
        can_record_payment: sale::sees_record_payment(ctx),
    })
}

/// A completed egg sale, for the eggs screen's Sales tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EggSaleView {
    pub id: String,
    pub order_date: String,
    pub customer_name: Option<String>,
    /// The stock item's name.
    pub product: String,
    /// Eggs, giveaways included.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub quantity: i64,
    /// Per egg.
    pub unit_price: String,
    pub total_price: String,
    pub line_discount_amount: String,
    pub line_discount_type: String,
}

/// `getEggSalesHistory`: the 100 newest.
pub fn egg_sales(conn: &Connection, farm_id: &str) -> Result<Vec<EggSaleView>> {
    let mut stmt = conn.prepare(
        r#"SELECT i.id, o.order_date, c.name, s."itemName", i.description, i.quantity, i."unitPrice",
                  i."totalPrice", i.line_discount_amount, i.line_discount_type
           FROM order_items i
           JOIN orders o ON o.id = i."orderId"
           JOIN inventory s ON s.id = i."inventoryId"
           LEFT JOIN customers c ON c.id = o."customerId"
           WHERE o."farmId" = ?1 AND o.status = 'COMPLETED' AND o.is_deleted = 0
             AND s.category = 'EGGS' AND s.is_deleted = 0
           ORDER BY o.order_date DESC, i.rowid DESC LIMIT 100"#,
    )?;
    let rows = stmt
        .query_map([farm_id], |r| {
            let item: String = r.get(3)?;
            Ok(EggSaleView {
                id: r.get(0)?,
                order_date: r.get(1)?,
                customer_name: r.get(2)?,
                product: if item.is_empty() { r.get(4)? } else { item },
                quantity: r.get(5)?,
                unit_price: text(r.get(6)?),
                total_price: text(r.get(7)?),
                line_discount_amount: text(r.get(8)?),
                line_discount_type: r.get(9)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(rows)
}
