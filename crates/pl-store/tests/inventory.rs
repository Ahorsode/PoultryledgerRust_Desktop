//! The stock screen (`createInventoryItem`, `updateInventoryItem`,
//! `deleteInventoryItem`, `getInventoryPageData`,
//! `getInventoryItemWithUsage`) against a real SQLite database.

use pl_domain::access::AuthContext;
use pl_domain::feed::InventoryCreateArgs;
use pl_domain::flock::FlockCreateArgs;
use pl_domain::house::HouseArgs;
use pl_domain::inventory::{InventoryDeleteArgs, InventoryUpdateArgs};
use pl_domain::livestock::LivestockType;
use pl_domain::partner::PartnerCreateArgs;
use pl_domain::{Money, Mutation};
use pl_store::inventory::{inventory_page, inventory_usage};
use pl_store::{context, profile, Store};
use rusqlite::params;

const AT: &str = "2026-12-21T09:00:00.000Z";

fn m(s: &str) -> Money {
    Money::from_db_text(s).unwrap()
}

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    let mut run = |mutation| store.run_mutation(&ctx, mutation).unwrap();
    run(Mutation::HouseCreate(HouseArgs {
        id: "h1".into(),
        name: "House 1".into(),
        capacity: 5000,
        at: AT.into(),
    }));
    run(Mutation::FlockCreate(FlockCreateArgs {
        id: "b1".into(),
        house_id: "h1".into(),
        batch_name: "Layers".into(),
        kind: LivestockType::PoultryLayer,
        breed_type: "isa_brown".into(),
        initial_count: 1000,
        arrival_date: "2026-12-01".into(),
        at: AT.into(),
    }));
    run(Mutation::SupplierCreate(PartnerCreateArgs {
        id: "s1".into(),
        name: "Agro Ltd".into(),
        phone: String::new(),
        email: String::new(),
        address: String::new(),
        balance_owed: m("100"),
        at: AT.into(),
    }));
    (store, ctx)
}

fn item(id: &str, name: &str, stock: &str, category: &str) -> InventoryCreateArgs {
    InventoryCreateArgs {
        id: id.into(),
        item_name: name.into(),
        stock_level: m(stock),
        unit: "bags".into(),
        category: Some(category.into()),
        at: AT.into(),
        expense_id: Some(format!("{id}-x")),
        ..Default::default()
    }
}

fn expenses(store: &Store) -> Vec<(String, String, String)> {
    let mut stmt = store
        .conn()
        .prepare("SELECT amount, category, description FROM expenses WHERE is_deleted = 0 ORDER BY rowid")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn supplier_balance(store: &Store) -> String {
    store
        .conn()
        .query_row(
            r#"SELECT "balanceOwed" FROM suppliers WHERE id = 's1'"#,
            [],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn buying_stock_logs_what_was_paid_and_what_is_owed() {
    let (mut store, ctx) = setup();
    let mut full = item("i1", "Layer mash", "10", "FEED");
    full.cost_per_unit = Some(m("25.5"));
    full.payment_plan = Some("full".into());
    store
        .run_mutation(&ctx, Mutation::InventoryCreate(full))
        .unwrap();

    let mut part = item("i2", "Tylosin", "4", "MEDICINE");
    part.unit = "bottles".into();
    part.cost_per_unit = Some(m("30"));
    part.supplier_id = Some("s1".into());
    part.payment_plan = Some("installments".into());
    part.amount_paid = Some(m("50"));
    store
        .run_mutation(&ctx, Mutation::InventoryCreate(part))
        .unwrap();

    let mut unpaid = item("i3", "Gumboro", "100", "VACCINE");
    unpaid.unit = "doses".into();
    unpaid.cost_per_unit = Some(m("0.5"));
    unpaid.supplier_id = Some("s1".into());
    unpaid.usage_type = Some("ONE_TIME".into());
    unpaid.payment_plan = Some("none".into());
    store
        .run_mutation(&ctx, Mutation::InventoryCreate(unpaid))
        .unwrap();

    assert_eq!(
        expenses(&store),
        vec![
            (
                "255".into(),
                "FEED".into(),
                "Inventory Purchase: Layer mash (10 bags)".into()
            ),
            (
                "50".into(),
                "MEDICATION".into(),
                "Inventory Purchase: Tylosin (4 bottles)".into()
            ),
        ]
    );
    // 100 + (120 - 50) + (1 dose x 0.5): a vaccine used once holds one.
    assert_eq!(supplier_balance(&store), "170.5");

    let mut stranger = item("i4", "Grit", "1", "OTHER");
    stranger.supplier_id = Some("nope".into());
    let err = store
        .run_mutation(&ctx, Mutation::InventoryCreate(stranger))
        .unwrap_err();
    assert_eq!(err.to_string(), "Selected supplier was not found");
}

#[test]
fn pricing_health_stock_logs_its_cost_once() {
    let (mut store, ctx) = setup();
    let mut vaccine = item("v1", "Gumboro", "200", "VACCINE");
    vaccine.unit = "doses".into();
    store
        .run_mutation(&ctx, Mutation::InventoryCreate(vaccine))
        .unwrap();
    let update = |cost: Option<&str>, stock: &str, exp: &str| InventoryUpdateArgs {
        id: "v1".into(),
        item_name: "Gumboro".into(),
        stock_level: m(stock),
        unit: "doses".into(),
        category: Some("VACCINE".into()),
        cost_per_unit: cost.map(m),
        supplier_id: None,
        usage_type: Some("QUANTITY".into()),
        expense_id: exp.into(),
        at: AT.into(),
    };
    store
        .run_mutation(
            &ctx,
            Mutation::InventoryUpdate(update(Some("0.2"), "200", "e1")),
        )
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::InventoryUpdate(update(Some("0.25"), "200", "e2")),
        )
        .unwrap();
    // Same price again: nothing new is logged; an empty price keeps the saved one.
    store
        .run_mutation(
            &ctx,
            Mutation::InventoryUpdate(update(Some("0.25"), "180", "e3")),
        )
        .unwrap();
    store
        .run_mutation(&ctx, Mutation::InventoryUpdate(update(None, "180", "e4")))
        .unwrap();
    assert_eq!(
        expenses(&store),
        vec![(
            "50".into(),
            "MEDICATION".into(),
            "Health stock cost: Gumboro (200 doses)".into()
        )]
    );
    let cost: String = store
        .conn()
        .query_row(
            r#"SELECT "costPerUnit" FROM inventory WHERE id = 'v1'"#,
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cost, "0.25");

    let err = store
        .run_mutation(
            &ctx,
            Mutation::InventoryUpdate(InventoryUpdateArgs {
                id: "gone".into(),
                ..update(None, "1", "e5")
            }),
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "Item not found");
}

#[test]
fn the_page_splits_stock_from_used_up_and_counts_layer_eggs() {
    let (mut store, ctx) = setup();
    for (id, name, stock) in [
        ("i1", "maize", "3"),
        ("i2", "Layer mash", "0"),
        ("i3", "Bran", "12.5"),
    ] {
        store
            .run_mutation(
                &ctx,
                Mutation::InventoryCreate(item(id, name, stock, "FEED")),
            )
            .unwrap();
    }
    store
        .conn()
        .execute(
            r#"INSERT INTO egg_production (id, "batchId", "eggsCollected", "logDate", "createdAt", "farmId", "eggsRemaining")
               VALUES ('e1', 'b1', 90, ?1, ?1, ?2, 75), ('e2', 'b1', 30, ?1, ?1, ?2, 0)"#,
            params![AT, ctx.farm_id],
        )
        .unwrap();

    let page = inventory_page(store.conn(), &ctx.farm_id, false).unwrap();
    let names: Vec<_> = page.items.iter().map(|i| i.item_name.as_str()).collect();
    assert_eq!(names, ["Bran", "maize"]);
    assert_eq!(page.items[0].stock_level, "12.5");
    assert_eq!(page.used_up_count, 1);
    assert_eq!(page.egg_stock.total_eggs, 75);
    assert_eq!(page.egg_stock.batches[0].batch_name, "Layers");

    let used = inventory_page(store.conn(), &ctx.farm_id, true).unwrap();
    assert_eq!(used.items.len(), 1);
    assert_eq!(used.egg_stock.total_eggs, 0);
}

#[test]
fn deleting_keeps_a_record_and_usage_lists_every_use() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(
            &ctx,
            Mutation::InventoryCreate(item("v1", "Gumboro", "10", "VACCINE")),
        )
        .unwrap();
    for (id, date, qty, status) in [
        ("s1", "2026-12-10T08:00:00.000Z", Some("20"), "COMPLETED"),
        ("s2", "2026-12-15T08:00:00.000Z", None, "PENDING"),
        ("s3", "2026-12-16T08:00:00.000Z", Some("5"), "CANCELLED"),
    ] {
        store
            .conn()
            .execute(
                r#"INSERT INTO vaccination_schedules (id, "batchId", "vaccineName", "scheduledDate", status, quantity, "farmId")
                   VALUES (?1, 'b1', 'gumboro', ?2, ?3, ?4, ?5)"#,
                params![id, date, status, qty, ctx.farm_id],
            )
            .unwrap();
    }
    let usage = inventory_usage(store.conn(), &ctx.farm_id, "v1")
        .unwrap()
        .unwrap();
    let rows: Vec<_> = usage
        .usage_history
        .iter()
        .map(|u| {
            (
                u.id.as_str(),
                u.quantity.as_str(),
                u.unit.as_str(),
                u.batch_name.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("s2", "1", "bags", Some("Layers")),
            ("s1", "20", "bags", Some("Layers"))
        ]
    );
    assert!(!usage.is_used_up);

    let delete = |reason: &str| InventoryDeleteArgs {
        id: "v1".into(),
        reason: reason.into(),
        delete_log_id: "d1".into(),
        at: AT.into(),
    };
    let err = store
        .run_mutation(&ctx, Mutation::InventoryDelete(delete("no")))
        .unwrap_err();
    assert_eq!(err.to_string(), "A valid reason is required for deletion");
    store
        .run_mutation(&ctx, Mutation::InventoryDelete(delete(" bought twice ")))
        .unwrap();
    let (table, reason, data): (String, String, String) = store
        .conn()
        .query_row(
            "SELECT table_name, reason, deleted_data_csv FROM delete_logs",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (table.as_str(), reason.as_str()),
        ("inventory", "bought twice")
    );
    assert!(data.contains(r#""itemName":"Gumboro""#));
    assert!(inventory_usage(store.conn(), &ctx.farm_id, "v1")
        .unwrap()
        .is_none());
    assert!(inventory_page(store.conn(), &ctx.farm_id, false)
        .unwrap()
        .items
        .is_empty());
}
