//! Sales against a real SQLite database: `createOrder`, `updateOrderStatus`,
//! `recordPayment` and what the sales page reads.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::eggs::{EggCounts, EggCreateArgs};
use pl_domain::finance::{AllocationInput, AllocationMode, ExpenseCreateArgs};
use pl_domain::flock::FlockCreateArgs;
use pl_domain::house::HouseArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::partner::PartnerCreateArgs;
use pl_domain::sale::*;
use pl_domain::{Money, Mutation, Role};
use pl_store::detail::{flock_detail, DetailAccess};
use pl_store::sales::{egg_sales, sales_page};
use pl_store::{context, profile, Store};
use rusqlite::types::FromSql;

const AT: &str = "2026-12-22T09:00:00.000Z";

fn m(s: &str) -> Money {
    Money::from_db_text(s).unwrap()
}

fn seed() -> Vec<Mutation> {
    let flock = |id: &str, name: &str| {
        Mutation::FlockCreate(FlockCreateArgs {
            id: id.into(),
            house_id: "h1".into(),
            batch_name: name.into(),
            kind: LivestockType::PoultryLayer,
            breed_type: "isa_brown".into(),
            initial_count: 100,
            arrival_date: "2026-06-01".into(),
            at: AT.into(),
        })
    };
    let eggs = |id: &str, batch: &str, day: &str, good| {
        Mutation::EggCreate(EggCreateArgs {
            id: id.into(),
            batch_id: batch.into(),
            counts: EggCounts {
                eggs_collected: good,
                unusable_count: 0,
                quality_grade: None,
                is_sorted: false,
                small_count: 0,
                medium_count: 0,
                large_count: 0,
                log_date: day.into(),
            },
            new_category_id: "cat".into(),
            new_inventory_id: "eggs".into(),
            at: AT.into(),
        })
    };
    vec![
        Mutation::HouseCreate(HouseArgs {
            id: "h1".into(),
            name: "House 1".into(),
            capacity: 5000,
            at: AT.into(),
        }),
        flock("b1", "Layers A"),
        flock("b2", "Layers B"),
        // The older collection is entered last: order is by date, not entry.
        eggs("e2", "b2", "2026-12-20", 60),
        eggs("e1", "b1", "2026-12-18", 45),
        Mutation::CustomerCreate(PartnerCreateArgs {
            id: "c1".into(),
            name: "Ama Owusu".into(),
            phone: "0241234567".into(),
            email: String::new(),
            address: String::new(),
            balance_owed: m("5"),
            at: AT.into(),
        }),
    ]
}

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    for mutation in seed() {
        store.run_mutation(&ctx, mutation).unwrap();
    }
    (store, ctx)
}

/// The same person with another role and no farm of their own.
fn as_role(ctx: &AuthContext, role: Role) -> AuthContext {
    AuthContext {
        role,
        is_farm_owner: false,
        membership_role: Some(role),
        permissions: Permissions::default(),
        ..ctx.clone()
    }
}

fn crates(n: &str, price: &str) -> SaleItemArgs {
    SaleItemArgs {
        id: "l1".into(),
        description: "Eggs (Unsorted)".into(),
        quantity: m(n),
        unit_price: m(price),
        inventory_id: Some("eggs".into()),
        livestock_id: None,
        egg_allocation_mode: Some("fifo".into()),
        egg_batch_id: None,
        egg_quantity_unit: EggUnit::Crate,
        line_discount_amount: Money::ZERO,
        line_discount_type: DiscountType::Flat,
    }
}

fn birds(n: &str, price: &str) -> SaleItemArgs {
    SaleItemArgs {
        id: "l2".into(),
        description: "Layers A".into(),
        inventory_id: None,
        livestock_id: Some("b1".into()),
        egg_allocation_mode: None,
        ..crates(n, price)
    }
}

fn order(id: &str, items: Vec<SaleItemArgs>) -> OrderCreateArgs {
    OrderCreateArgs {
        id: id.into(),
        audit_id: format!("{id}-a"),
        customer_id: None,
        discount_amount: Money::ZERO,
        total_cash_received: None,
        order_date: Some("2026-12-21T16:30".into()),
        payment_method: "CASH".into(),
        payment_reference: None,
        payment_account_name: None,
        complete_now: None,
        currency: "GHS".into(),
        items: items
            .into_iter()
            .map(|i| SaleItemArgs {
                id: format!("{id}-{}", i.id),
                ..i
            })
            .collect(),
        at: AT.into(),
    }
}

fn credit(id: &str, items: Vec<SaleItemArgs>, cash: &str) -> OrderCreateArgs {
    OrderCreateArgs {
        customer_id: Some("c1".into()),
        payment_method: "CREDIT".into(),
        total_cash_received: Some(m(cash)),
        ..order(id, items)
    }
}

fn get<T: FromSql>(store: &Store, sql: &str) -> T {
    store.conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

/// Eggs left in each collection, the egg stock item, birds in flock b1.
fn stock(store: &Store) -> (i64, i64, String, i64) {
    (
        get(
            store,
            r#"SELECT "eggsRemaining" FROM egg_production WHERE id = 'e1'"#,
        ),
        get(
            store,
            r#"SELECT "eggsRemaining" FROM egg_production WHERE id = 'e2'"#,
        ),
        get(
            store,
            r#"SELECT "stockLevel" FROM inventory WHERE id = 'eggs'"#,
        ),
        get(
            store,
            r#"SELECT "currentCount" FROM batches WHERE id = 'b1'"#,
        ),
    )
}

fn balance(store: &Store) -> String {
    get(
        store,
        r#"SELECT "balanceOwed" FROM customers WHERE id = 'c1'"#,
    )
}

fn error(store: &mut Store, ctx: &AuthContext, mutation: Mutation) -> String {
    store.run_mutation(ctx, mutation).unwrap_err().to_string()
}

#[test]
fn a_paid_sale_takes_the_oldest_eggs_and_credits_each_flock() {
    let (mut store, ctx) = setup();
    // Two crates at 40 and three birds at 50: 230, less 10 off the sale.
    let mut a = order("o1", vec![crates("2", "40"), birds("3", "50")]);
    a.discount_amount = m("10");
    store.run_mutation(&ctx, Mutation::OrderCreate(a)).unwrap();

    // 45 from the older collection, 15 from the newer.
    assert_eq!(stock(&store), (0, 45, "45".into(), 97));
    let page = sales_page(store.conn(), &ctx).unwrap();
    let o = &page.orders[0];
    assert_eq!(
        (
            o.status.as_str(),
            o.subtotal_amount.as_str(),
            o.total_amount.as_str(),
            o.discount_amount.as_str(),
            o.order_date.as_str()
        ),
        ("COMPLETED", "230", "220", "10", "2026-12-21T16:30:00.000Z")
    );
    // Stored per egg, two decimals.
    assert_eq!(o.items[0].quantity, 60);
    assert_eq!(o.items[0].unit_price, "1.33");
    assert_eq!(o.items[0].total_price, "80");
    // As on the web, a sale completed at once has no paid date.
    assert_eq!(o.paid_at, None);
    assert_eq!(o.invoice_number, None);

    let split: String = get(
        &store,
        "SELECT group_concat(batch_id || ':' || eggs_used || ':' || revenue_amount, ' ')
         FROM order_item_batch_allocations ORDER BY rowid",
    );
    assert_eq!(split, "b1:45:60 b2:15:20");
    let ledger: String = get(
        &store,
        "SELECT id || '|' || type || '|' || category || '|' || amount || '|' || outstanding_credit || '|' ||
                payment_status || '|' || settled_at || '|' || description
         FROM financial_transactions",
    );
    assert_eq!(
        ledger,
        "o1_transaction|REVENUE|SALES|220|0|PAID|2026-12-21T16:30:00.000Z|60 x Eggs (Unsorted), 3 x Layers A \
         [LEDGER_ALLOC:{\"allocations\":[{\"batchId\":\"b1\",\"amount\":210},{\"batchId\":\"b2\",\"amount\":20}]})"
    );
    let audits: String = get(
        &store,
        "SELECT group_concat(action_type, ' ') FROM audit_logs WHERE table_name = 'orders'",
    );
    assert_eq!(audits, "ORDER_CREATED DISCOUNT_OVERRIDE");
}

#[test]
fn credit_waits_then_completing_and_paying_settle_it() {
    let (mut store, ctx) = setup();
    let before = stock(&store);
    store
        .run_mutation(
            &ctx,
            Mutation::OrderCreate(credit("o1", vec![crates("1", "40")], "15")),
        )
        .unwrap();
    // Saved for later: nothing leaves, the rest is owed on top of the old 5.
    assert_eq!(stock(&store), before);
    assert_eq!(balance(&store), "30");
    let status = |store: &Store| -> String { get(store, "SELECT status FROM orders") };
    assert_eq!(status(&store), "PENDING");
    let ledger = |store: &Store| -> String {
        get(
            store,
            "SELECT payment_status || ' ' || deposit_amount || ' ' || outstanding_credit
             FROM financial_transactions",
        )
    };
    assert_eq!(ledger(&store), "PARTIALLY_PAID 15 25");

    let pay = |amount: &str| {
        Mutation::PaymentRecord(PaymentRecordArgs {
            customer_id: "c1".into(),
            amount: m(amount),
            order_id: Some("o1".into()),
            payment_date: Some("2026-12-22T08:00".into()),
            at: AT.into(),
        })
    };
    assert_eq!(error(&mut store, &ctx, pay("0")), PAYMENT_AMOUNT);
    assert_eq!(error(&mut store, &ctx, pay("30.02")), PAYMENT_TOO_MUCH);
    let cashier = as_role(&ctx, Role::Cashier);
    assert_eq!(error(&mut store, &cashier, pay("25")), PAYMENT_UNAUTHORIZED);
    store.run_mutation(&ctx, pay("25")).unwrap();
    assert_eq!(balance(&store), "5");
    assert_eq!(status(&store), "PAID");
    assert_eq!(ledger(&store), "PAID 40 0");
    let paid_at: String = get(&store, "SELECT paid_at FROM orders");
    assert_eq!(paid_at, "2026-12-22T08:00:00.000Z");

    let set = |status: &str| {
        Mutation::OrderStatus(OrderStatusArgs {
            id: "o1".into(),
            status: status.into(),
            at: AT.into(),
        })
    };
    assert_eq!(error(&mut store, &cashier, set("CANCELLED")), CASHIER_PAID);
    store.run_mutation(&ctx, set("COMPLETED")).unwrap();
    assert_eq!(stock(&store), (15, 60, "75".into(), 100));
    // Taking it back returns the eggs to the newest collections with room.
    store.run_mutation(&ctx, set("CANCELLED")).unwrap();
    assert_eq!(stock(&store), before);
}

#[test]
fn a_flock_can_be_picked_and_short_stock_undoes_everything() {
    let (mut store, ctx) = setup();
    let mut item = crates("1", "40");
    item.egg_allocation_mode = Some("batch".into());
    item.egg_batch_id = Some("b2".into());
    store
        .run_mutation(&ctx, Mutation::OrderCreate(order("o1", vec![item.clone()])))
        .unwrap();
    assert_eq!((stock(&store).0, stock(&store).1), (45, 30));

    item.quantity = m("2");
    assert_eq!(
        error(
            &mut store,
            &ctx,
            Mutation::OrderCreate(order("o2", vec![item]))
        ),
        "Not enough stock for Eggs (Unsorted). Available: 30"
    );
    // Each line fits alone, both together do not: the whole sale is refused.
    let mut second = crates("2", "40");
    second.id = "l9".into();
    assert_eq!(
        error(
            &mut store,
            &ctx,
            Mutation::OrderCreate(order("o3", vec![crates("1", "40"), second]))
        ),
        "Insufficient egg stock for Eggs (Unsorted). Available: 45"
    );
    let orders: i64 = get(&store, "SELECT count(*) FROM orders");
    assert_eq!(orders, 1);
    assert_eq!((stock(&store).0, stock(&store).1), (45, 30));
    let queued: i64 = get(
        &store,
        "SELECT count(*) FROM outbox WHERE name = 'order.create'",
    );
    assert_eq!(queued, 1);
}

#[test]
fn workers_sell_at_set_prices_with_the_farms_discount() {
    let (mut store, ctx) = setup();
    let worker = as_role(&ctx, Role::Worker);
    store
        .conn()
        .execute_batch(
            r#"UPDATE egg_categories SET "sellingPrice" = '45' WHERE id = 'cat';
               UPDATE batches SET "initialCostActual" = '2000' WHERE id = 'b1';"#,
        )
        .unwrap();
    // Whatever price they send, the set one counts: 45 a crate, 20 a bird.
    let sold = order("o1", vec![crates("1", "1"), birds("1", "1")]);
    store
        .run_mutation(&worker, Mutation::OrderCreate(sold))
        .unwrap();
    let total: String = get(&store, r#"SELECT "totalAmount" FROM orders"#);
    assert_eq!(total, "65");
    let audits: i64 = get(
        &store,
        "SELECT count(*) FROM audit_logs WHERE action_type = 'PRICE_OVERRIDE'",
    );
    assert_eq!(audits, 0);

    let page = sales_page(store.conn(), &worker).unwrap();
    assert!(!page.can_override_price && !page.can_record_payment);
    assert!(page.allow_worker_discounts && !page.allow_batch_override);
    assert_eq!(page.default_discount_type, "item");
    let farm = &ctx.farm_id;
    store
        .conn()
        .execute(
            "INSERT INTO sales_settings (id, farm_id, allow_batch_override, allow_worker_discounts,
                 default_discount_type, created_at, updated_at) VALUES ('s', ?1, 1, 0, 'percent', ?2, ?2)",
            [farm.as_str(), AT],
        )
        .unwrap();
    let mut cheap = crates("1", "45");
    cheap.line_discount_type = DiscountType::Percent;
    cheap.line_discount_amount = m("50");
    store
        .run_mutation(&worker, Mutation::OrderCreate(order("o2", vec![cheap])))
        .unwrap();
    let total: String = get(
        &store,
        r#"SELECT "totalAmount" FROM orders WHERE id = 'o2'"#,
    );
    assert_eq!(total, "45");

    // An owner's price that differs is noted.
    store
        .run_mutation(
            &ctx,
            Mutation::OrderCreate(order("o3", vec![birds("1", "35")])),
        )
        .unwrap();
    let note: String = get(
        &store,
        "SELECT attribute_name || ' ' || old_value || ' ' || new_value FROM audit_logs
         WHERE action_type = 'PRICE_OVERRIDE'",
    );
    assert_eq!(note, "items.0.unitPrice 20.00 35.00");
}

#[test]
fn the_page_lists_what_can_be_sold() {
    let (mut store, ctx) = setup();
    let page = sales_page(store.conn(), &ctx).unwrap();
    assert_eq!(page.order_count, 0);
    assert_eq!(page.customers.len(), 1);
    assert_eq!(page.egg_items.len(), 1);
    assert_eq!(page.egg_items[0].stock_level, "105");
    assert_eq!(page.egg_items[0].selling_price.as_deref(), Some("0"));
    assert_eq!(page.egg_stock.total_eggs, 105);
    assert_eq!(page.eggs_by_category.get("cat"), Some(&105));
    assert_eq!(page.flocks.len(), 2);
    assert_eq!(page.flocks[0].base_price, "0");
    assert!(page.can_override_price && page.can_record_payment);

    store
        .run_mutation(
            &ctx,
            Mutation::OrderCreate(credit("o1", vec![birds("2", "50")], "0")),
        )
        .unwrap();
    let mut older = order("o0", vec![birds("1", "50")]);
    older.order_date = Some("2026-12-01T10:00".into());
    store
        .run_mutation(&ctx, Mutation::OrderCreate(older))
        .unwrap();
    let page = sales_page(store.conn(), &ctx).unwrap();
    let ids: Vec<_> = page.orders.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["o1", "o0"]);
    let customer = page.orders[0].customer.as_ref().unwrap();
    assert_eq!(customer.balance_owed, "105");
    assert_eq!(page.orders[0].user.as_ref().unwrap().role, "OWNER");
}

#[test]
fn replaying_the_queue_gives_the_same_rows() {
    let (mut store, ctx) = setup();
    for mutation in [
        Mutation::OrderCreate(order("o1", vec![crates("2", "40")])),
        Mutation::OrderCreate(credit("o2", vec![birds("2", "50")], "20")),
        Mutation::OrderStatus(OrderStatusArgs {
            id: "o2".into(),
            status: "COMPLETED".into(),
            at: AT.into(),
        }),
    ] {
        store.run_mutation(&ctx, mutation).unwrap();
    }
    let queue: Vec<(String, String)> = store
        .conn()
        .prepare("SELECT name, args_json FROM outbox ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut other = Store::open_in_memory().unwrap();
    let p = profile::ensure(other.conn_mut()).unwrap();
    let other_ctx = context::load(other.conn(), &p.user_id, &p.farm_id).unwrap();
    for (name, args) in queue {
        other
            .run_mutation(&other_ctx, Mutation::from_outbox(&name, &args).unwrap())
            .unwrap();
    }
    assert_eq!(stock(&store), stock(&other));
    assert_eq!(balance(&store), balance(&other));
    let mut a = sales_page(store.conn(), &ctx).unwrap().orders;
    let mut b = sales_page(other.conn(), &other_ctx).unwrap().orders;
    for o in a.iter_mut().chain(b.iter_mut()) {
        o.user = None;
    }
    assert_eq!(a, b);
}

const FINANCE: DetailAccess = DetailAccess {
    edit_health: false,
    view_finance: true,
    edit_finance: true,
};
const NOW: &str = "2026-12-22T12:00:00.000Z";

fn expense(id: &str, amount: &str, text: &str, split: &[(&str, &str)]) -> Mutation {
    Mutation::ExpenseCreate(ExpenseCreateArgs {
        id: id.into(),
        amount: m(amount),
        category: "FEED".into(),
        description: Some(text.into()),
        reference: None,
        expense_date: Some("2026-12-20T10:00".into()),
        supplier_id: None,
        allocation_mode: Some(AllocationMode::Percentage),
        allocations: split
            .iter()
            .map(|(batch, pct)| AllocationInput {
                batch_id: (*batch).into(),
                percentage: Some(m(pct)),
                amount: None,
            })
            .collect(),
        allocation_ids: split.iter().map(|(b, _)| format!("{id}-{b}")).collect(),
        at: AT.into(),
    })
}

#[test]
fn the_flock_page_shows_what_the_flock_earned_and_cost() {
    let (mut store, ctx) = setup();
    for mutation in [
        Mutation::OrderCreate(order("o1", vec![crates("2", "40"), birds("3", "50")])),
        // A line tied to no flock and no stock is shared by head count.
        Mutation::OrderCreate(order(
            "o2",
            vec![SaleItemArgs {
                description: "Manure".into(),
                livestock_id: None,
                ..birds("1", "197")
            }],
        )),
        expense("x1", "100", "Vet visit", &[("b1", "60"), ("b2", "40")]),
        expense("x2", "394", "Wages", &[]),
    ] {
        store.run_mutation(&ctx, mutation).unwrap();
    }
    let d = flock_detail(store.conn(), &ctx.farm_id, "b1", NOW, FINANCE)
        .unwrap()
        .unwrap();
    let f = d.finance.unwrap();
    // 60 of eggs, 150 of birds, and 97 of 197 birds' share of the manure.
    assert_eq!(f.total_revenue, 307.0);
    assert_eq!(f.headcount_share_pct, 49.24);
    // 60 of the vet, 97/197 of the wages.
    assert_eq!(f.total_expenses, 254.0);
    assert_eq!(f.net_profit, 53.0);
    let sales: Vec<_> = d
        .logs
        .sales_records
        .iter()
        .map(|s| (s.description.as_str(), s.quantity, s.total_price))
        .collect();
    assert_eq!(
        sales,
        vec![
            ("Unlinked sales (headcount share)", 0.0, 97.0),
            ("Eggs (Unsorted)", 45.0, 60.0),
            ("Layers A", 3.0, 150.0),
        ]
    );
    let days: Vec<_> = d
        .sales_daily
        .iter()
        .map(|p| (p.label.as_str(), p.revenue, p.units))
        .collect();
    assert_eq!(days, vec![("Dec 21", 210.0, 48.0), ("Dec 22", 97.0, 0.0)]);
    let flocks: Vec<_> = d
        .allocation_batches
        .iter()
        .map(|b| (b.name.as_str(), b.current_count))
        .collect();
    assert_eq!(flocks, vec![("Layers A", 97), ("Layers B", 100)]);
    assert!(d.can_edit_finance);

    // Cancelling the sale takes its money off the page.
    store
        .run_mutation(
            &ctx,
            Mutation::OrderStatus(OrderStatusArgs {
                id: "o1".into(),
                status: "CANCELLED".into(),
                at: AT.into(),
            }),
        )
        .unwrap();
    let d = flock_detail(store.conn(), &ctx.farm_id, "b1", NOW, FINANCE)
        .unwrap()
        .unwrap();
    assert_eq!(d.logs.sales_records.len(), 1);

    // Without finance access none of it is loaded.
    let d = flock_detail(
        store.conn(),
        &ctx.farm_id,
        "b1",
        NOW,
        DetailAccess::default(),
    )
    .unwrap()
    .unwrap();
    assert!(d.finance.is_none() && d.sales_daily.is_empty());
    assert!(d.logs.sales_records.is_empty() && d.allocation_batches.is_empty());
}

#[test]
fn completed_egg_sales_are_listed_for_the_eggs_screen() {
    let (mut store, ctx) = setup();
    for mutation in [
        Mutation::OrderCreate(order("o1", vec![crates("2", "40"), birds("3", "50")])),
        // Still owed, so not completed.
        Mutation::OrderCreate(credit("o2", vec![crates("1", "40")], "0")),
    ] {
        store.run_mutation(&ctx, mutation).unwrap();
    }
    let sales = egg_sales(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(sales.len(), 1);
    assert_eq!(sales[0].id, "o1-l1");
    assert_eq!(sales[0].customer_name, None);
    assert_eq!(sales[0].quantity, 60);
    assert_eq!(sales[0].total_price, "80");
}
