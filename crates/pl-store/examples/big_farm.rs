//! Makes a farm with two years of records and times what each screen reads.
//!
//! ```text
//! cargo run --release -p pl-store --example big_farm -- <new folder>
//! ```
//!
//! The folder then opens in a development build of the app with
//! `POULTRY_LEDGER_DATA_DIR=<folder>`. Goal: every screen under 200 ms.

use std::path::PathBuf;
use std::time::Instant;

use pl_store::detail::{flock_detail, DetailAccess};
use pl_store::rusqlite::{params, Transaction};
use pl_store::{
    admin, analytics, backup, context, dashboard, finance, inventory, partners, profile, reports,
    sales, views, Result, Store,
};

const DAYS: i64 = 730;
const NOW: &str = "2026-12-22T12:00:00.000Z";
const LIMIT_MS: f64 = 200.0;

fn day(ago: i64) -> String {
    let at = pl_domain::time::add_days(NOW, -ago).unwrap();
    format!("{}T08:00:00.000Z", pl_domain::time::day_key(&at))
}

/// Ten layer flocks and ten of broilers, half of them finished.
fn fill(tx: &Transaction<'_>, farm: &str, user: &str) -> Result<()> {
    tx.execute(
        r#"INSERT INTO houses (id, "farmId", name, capacity, "createdAt", "updatedAt")
           VALUES ('h1', ?1, 'House 1', 5000, ?2, ?2)"#,
        params![farm, day(DAYS)],
    )?;
    tx.execute(
        r#"INSERT INTO egg_categories (id, "farmId", name, "createdAt", "updatedAt")
           VALUES ('unsorted', ?1, 'Unsorted', ?2, ?2)"#,
        params![farm, day(DAYS)],
    )?;
    let mut stock = tx.prepare(
        r#"INSERT INTO inventory (id, "farmId", "itemName", "stockLevel", unit, category, "eggCategoryId",
                                  "costPerUnit", "supplierId", "createdAt", "updatedAt")
           VALUES (?1, ?2, ?3, '900', 'bags', ?4, ?5, '120', 's1', ?6, ?6)"#,
    )?;
    stock.execute(params![
        "eggs",
        farm,
        "Eggs (Unsorted)",
        "EGGS",
        "unsorted",
        day(DAYS)
    ])?;
    for i in 0..60 {
        let kind = ["FEED", "MEDICINE", "VACCINE"][i % 3];
        let none = None::<String>;
        stock.execute(params![
            format!("i{i}"),
            farm,
            format!("Item {i}"),
            kind,
            none,
            day(DAYS)
        ])?;
    }
    for (table, count) in [("customers", 300), ("suppliers", 60)] {
        let mut add = tx.prepare(&format!(
            r#"INSERT INTO {table} (id, "farmId", name, phone, "createdAt", "updatedAt", "balanceOwed")
               VALUES (?1, ?2, ?3, '0241234567', ?4, ?4, '25')"#
        ))?;
        for i in 0..count {
            let id = format!("{}{i}", &table[..1]);
            add.execute(params![id, farm, format!("Person {i}"), day(DAYS)])?;
        }
    }
    let mut flock = tx.prepare(
        r#"INSERT INTO batches (id, "farmId", "houseId", "batchName", type, "breedType", status, "initialCount",
                                "currentCount", "arrivalDate", "userId", "createdAt", "updatedAt",
                                "initialCostActual")
           VALUES (?1, ?2, 'h1', ?3, ?4, ?5, ?6, 1000, 950, ?7, ?8, ?7, ?7, '12500')"#,
    )?;
    let mut eggs = tx.prepare(
        r#"INSERT INTO egg_production (id, "farmId", "batchId", "eggsCollected", "eggsRemaining", "unusableCount",
                                       "categoryId", "logDate", "userId", "createdAt")
           VALUES (?1, ?2, ?3, 800, ?4, 5, 'unsorted', ?5, ?6, ?5)"#,
    )?;
    let mut feed = tx.prepare(
        r#"INSERT INTO daily_feeding_logs (id, "farmId", batch_id, feed_type_id, amount_consumed, log_date, user_id)
           VALUES (?1, ?2, ?3, ?4, '2.5', ?5, ?6)"#,
    )?;
    let mut lost = tx.prepare(
        r#"INSERT INTO mortality (id, "farmId", "batchId", count, type, "logDate", "userId", "createdAt")
           VALUES (?1, ?2, ?3, 1, 'DEAD', ?4, ?5, ?4)"#,
    )?;
    let mut weigh = tx.prepare(
        r#"INSERT INTO weight_records (id, "farmId", "batchId", "averageWeight", "logDate", "createdAt")
           VALUES (?1, ?2, ?3, '1.8', ?4, ?4)"#,
    )?;
    let mut vaccine = tx.prepare(
        r#"INSERT INTO vaccination_schedules (id, "farmId", "batchId", "vaccineName", "scheduledDate", status)
           VALUES (?1, ?2, ?3, 'Item 2', ?4, ?5)"#,
    )?;
    for b in 0..20 {
        let id = format!("b{b}");
        let layer = b % 2 == 0;
        flock.execute(params![
            id,
            farm,
            format!("Flock {b}"),
            if layer {
                "POULTRY_LAYER"
            } else {
                "POULTRY_BROILER"
            },
            if layer { "isa_brown" } else { "ross_308" },
            if b < 10 { "active" } else { "completed" },
            day(DAYS),
            user
        ])?;
        for d in 0..DAYS {
            let key = format!("{b}-{d}");
            feed.execute(params![
                key,
                farm,
                id,
                format!("i{}", d % 20 * 3),
                day(d),
                user
            ])?;
            if layer {
                let left = if d < 14 { 400 } else { 0 };
                eggs.execute(params![key, farm, id, left, day(d), user])?;
            }
            if d % 5 == 0 {
                lost.execute(params![key, farm, id, day(d), user])?;
            }
            if d % 7 == 0 {
                weigh.execute(params![key, farm, id, day(d)])?;
            }
            if d % 14 == 0 {
                let status = if d == 0 { "PENDING" } else { "COMPLETED" };
                vaccine.execute(params![key, farm, id, day(d), status])?;
            }
        }
    }
    let mut order = tx.prepare(
        r#"INSERT INTO orders (id, "farmId", "customerId", subtotal_amount, "totalAmount", status, order_date,
                               created_at, updated_at, user_id)
           VALUES (?1, ?2, ?3, '150', '150', 'COMPLETED', ?4, ?4, ?4, ?5)"#,
    )?;
    let mut item = tx.prepare(
        r#"INSERT INTO order_items (id, "orderId", description, quantity, "unitPrice", "totalPrice", "inventoryId",
                                    egg_allocation_mode)
           VALUES (?1, ?1, 'Eggs (Unsorted)', 90, '1.67', '150', 'eggs', 'fifo')"#,
    )?;
    let mut share = tx.prepare(
        "INSERT INTO order_item_batch_allocations (id, order_item_id, batch_id, farm_id, eggs_used,
                                                   revenue_amount, created_at, updated_at)
         VALUES (?1, ?1, ?2, ?3, 90, '150', ?4, ?4)",
    )?;
    let mut ledger = tx.prepare(
        "INSERT INTO financial_transactions (id, farm_id, user_id, order_id, type, category, amount,
             payment_status, payment_method, transaction_date, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'EGG_SALE', '150', 'PAID', 'CASH', ?6, ?6, ?6)",
    )?;
    let mut note = tx.prepare(
        "INSERT INTO audit_logs (id, table_name, record_id, attribute_name, new_value, user_id, farm_id,
                                 created_at, action_type, description)
         VALUES (?1, 'orders', ?1, 'status', 'COMPLETED', ?2, ?3, ?4, 'ORDER_CREATED', 'Sale')",
    )?;
    for n in 0..DAYS * 8 {
        let (id, at) = (format!("o{n}"), day(n / 8));
        order.execute(params![id, farm, format!("c{}", n % 300), at, user])?;
        item.execute([&id])?;
        share.execute(params![id, format!("b{}", n % 5 * 2), farm, at])?;
        ledger.execute(params![id, farm, user, id, "REVENUE", at])?;
        note.execute(params![id, user, farm, at])?;
    }
    let mut spend = tx.prepare(
        r#"INSERT INTO expenses (id, "farmId", user_id, amount, category, description, expense_date, created_at,
                                 updated_at, batch_id, "supplierId")
           VALUES (?1, ?2, ?3, '1200', ?4, ?5, ?6, ?6, ?6, ?7, 's1')"#,
    )?;
    for n in 0..DAYS * 4 {
        let (id, at) = (format!("x{n}"), day(n / 4));
        // Feed bought for stock, a flock's own cost, and general costs.
        let (kind, text, flock) = match n % 4 {
            0 => (
                "FEED",
                format!("Inventory Purchase: Item {} (10 bags)", n % 20 * 3),
                None,
            ),
            1 => (
                "TRANSPORT",
                "Feed transport".into(),
                Some(format!("b{}", n % 10)),
            ),
            _ => ("SALARY", "Wages".into(), None),
        };
        spend.execute(params![id, farm, user, kind, text, at, flock])?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let dir = PathBuf::from(std::env::args().nth(1).expect("the folder to create"));
    assert!(!dir.exists(), "{} already exists", dir.display());
    std::fs::create_dir_all(&dir).unwrap();
    let mut store = Store::open(&dir.join("poultry-ledger.sqlite"))?;
    let p = profile::ensure(store.conn_mut())?;

    let start = Instant::now();
    let tx = store.conn_mut().transaction()?;
    fill(&tx, &p.farm_id, &p.user_id)?;
    tx.commit()?;
    let took = start.elapsed().as_secs_f64();
    let conn = store.conn();
    let mut rows = 0i64;
    let mut names = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?;
    for name in names.query_map([], |r| r.get::<_, String>(0))? {
        rows += conn.query_row(&format!("SELECT count(*) FROM {}", name?), [], |r| {
            r.get::<_, i64>(0)
        })?;
    }
    println!("{rows} rows written in {took:.1} s (goal: 50,000 in 60 s)\n");

    let ctx = context::load(conn, &p.user_id, &p.farm_id)?;
    let farm = p.farm_id.as_str();
    let all = DetailAccess {
        edit_health: true,
        view_finance: true,
        edit_finance: true,
    };
    let mut slow = 0;
    let mut time = |name: &str, read: &dyn Fn() -> Result<()>| -> Result<()> {
        let mut best = f64::MAX;
        for _ in 0..3 {
            let t = Instant::now();
            read()?;
            best = best.min(t.elapsed().as_secs_f64() * 1000.0);
        }
        let mark = if best > LIMIT_MS { "  <-- slow" } else { "" };
        slow += usize::from(best > LIMIT_MS);
        println!("{best:8.1} ms  {name}{mark}");
        Ok(())
    };
    time("dashboard", &|| {
        dashboard::dashboard(conn, &ctx, NOW).map(drop)
    })?;
    time("livestock", &|| views::flocks(conn, farm).map(drop))?;
    time("flock page", &|| {
        flock_detail(conn, farm, "b0", NOW, all).map(drop)
    })?;
    time("flock comparison and reports", &|| {
        analytics::batch_reports(conn, farm, NOW, true).map(drop)
    })?;
    time("eggs", &|| {
        views::egg_logs(conn, farm)?;
        sales::egg_sales(conn, farm).map(drop)
    })?;
    time("egg analytics", &|| {
        analytics::egg_stats(conn, farm).map(drop)
    })?;
    time("feeding", &|| {
        views::formulations(conn, farm)?;
        views::stock_items(conn, farm)?;
        views::feeding_logs(conn, farm)?;
        views::feed_efficiency(conn, farm).map(drop)
    })?;
    time("feed analytics", &|| {
        analytics::feed_stats(conn, farm).map(drop)
    })?;
    time("mortality", &|| views::mortality_logs(conn, farm).map(drop))?;
    time("health", &|| {
        views::health_schedules(conn, farm)?;
        views::health_inventory(conn, farm).map(drop)
    })?;
    time("sales", &|| sales::sales_page(conn, &ctx).map(drop))?;
    time("sales analytics", &|| {
        sales::orders(conn, farm, None).map(drop)
    })?;
    time("customers", &|| {
        partners::customer_stats(conn, farm).map(drop)
    })?;
    time("suppliers", &|| {
        partners::supplier_stats(conn, farm).map(drop)
    })?;
    time("customer statement", &|| {
        partners::customer_statement(conn, farm, "c1").map(drop)
    })?;
    time("supplier statement", &|| {
        partners::supplier_statement(conn, farm, "s1").map(drop)
    })?;
    time("finance", &|| {
        finance::health_expense_repair_candidates(conn, farm)?;
        finance::ledger(conn, farm)?;
        finance::missing_cost_batches(conn, farm)?;
        finance::health_items_missing_cost(conn, farm)?;
        finance::allocation_batches(conn, farm).map(drop)
    })?;
    time("inventory", &|| {
        inventory::inventory_page(conn, farm, false).map(drop)
    })?;
    time("item usage", &|| {
        inventory::inventory_usage(conn, farm, "i3").map(drop)
    })?;
    time("reports, two years", &|| {
        reports::farm_report(conn, farm, &day(DAYS), NOW).map(drop)
    })?;
    time("audit log", &|| admin::audit(conn, farm).map(drop))?;
    time("trash", &|| admin::trash(conn, farm).map(drop))?;
    time("inbox", &|| admin::alerts(conn, &ctx, NOW).map(drop))?;
    println!();
    let copy = dir.join("copy.sqlite");
    time("backup", &|| backup::copy_to(conn, &copy))?;
    time("data export", &|| admin::export(conn, &ctx, NOW).map(drop))?;
    std::fs::remove_file(copy).unwrap();
    println!("\n{slow} slower than {LIMIT_MS} ms");
    Ok(())
}
