//! Customers and suppliers (`createCustomer`, `createSupplier`, their stats and
//! statements) against a real SQLite database.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::money::Money;
use pl_domain::partner::{PartnerCreateArgs, SUPPLIER_FAILED, UNAUTHORIZED};
use pl_domain::{Mutation, Role};
use pl_store::partners::{customer_statement, customer_stats, supplier_statement, supplier_stats};
use pl_store::{context, profile, Store};
use rusqlite::params;

const AT: &str = "2026-12-21T09:00:00.000Z";

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    (store, ctx)
}

fn partner(id: &str, name: &str, balance: &str) -> PartnerCreateArgs {
    PartnerCreateArgs {
        id: id.into(),
        name: name.into(),
        phone: "0241234567".into(),
        email: String::new(),
        address: String::new(),
        balance_owed: Money::from_db_text(balance).unwrap(),
        at: AT.into(),
    }
}

fn worker(ctx: &AuthContext) -> AuthContext {
    let mut w = ctx.clone();
    w.is_farm_owner = false;
    w.role = Role::Worker;
    w.membership_role = Some(Role::Worker);
    w.permissions = Permissions::default();
    w
}

#[test]
fn customers_are_stored_as_typed_with_their_order_totals() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(
            &ctx,
            Mutation::CustomerCreate(partner("c1", "Ama", "12.345")),
        )
        .unwrap();
    store
        .run_mutation(&ctx, Mutation::CustomerCreate(partner("c2", "Kofi", "0")))
        .unwrap();
    // Orders arrive with the sales work; written straight in for now. Deleted ones count too, as on the web.
    for (id, total, deleted, date) in [
        ("o1", "600", 0, "2026-12-01T10:00:00.000Z"),
        ("o2", "450.5", 1, "2026-12-05T10:00:00.000Z"),
    ] {
        store
            .conn()
            .execute(
                r#"INSERT INTO orders (id, "farmId", "customerId", "totalAmount", status, created_at, order_date, updated_at, is_deleted)
                   VALUES (?1, ?2, 'c1', ?3, 'PAID', ?4, ?4, ?4, ?5)"#,
                params![id, ctx.farm_id, total, date, deleted],
            )
            .unwrap();
    }
    store
        .conn()
        .execute(
            r#"INSERT INTO order_items (id, "orderId", description, quantity, "unitPrice", "totalPrice")
               VALUES ('i1', 'o1', 'Eggs', 20, '30', '600')"#,
            [],
        )
        .unwrap();

    let stats = customer_stats(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(stats.len(), 2);
    assert_eq!(stats[0].name, "Ama");
    assert_eq!(stats[0].email.as_deref(), Some(""));
    assert_eq!(stats[0].balance_owed, "12.35");
    assert_eq!(
        (stats[0].order_count, stats[0].total_spent.as_str()),
        (2, "1050.5")
    );
    assert_eq!(
        (stats[1].order_count, stats[1].total_spent.as_str()),
        (0, "0")
    );

    let s = customer_statement(store.conn(), &ctx.farm_id, "c1")
        .unwrap()
        .unwrap();
    assert_eq!(
        s.orders.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(),
        ["o2", "o1"]
    );
    assert_eq!(s.orders[1].items[0].description, "Eggs");
    assert!(customer_statement(store.conn(), &ctx.farm_id, "nope")
        .unwrap()
        .is_none());
}

#[test]
fn anyone_may_add_a_customer_but_suppliers_need_customer_editing() {
    let (mut store, ctx) = setup();
    let w = worker(&ctx);
    store
        .run_mutation(&w, Mutation::CustomerCreate(partner("c1", "Ama", "0")))
        .unwrap();
    let err = store
        .run_mutation(&w, Mutation::SupplierCreate(partner("s1", "Agro", "0")))
        .unwrap_err();
    assert_eq!(err.to_string(), UNAUTHORIZED);

    let mut editor = w.clone();
    editor.permissions = Permissions {
        can_edit_customers: true,
        ..Default::default()
    };
    store
        .run_mutation(
            &editor,
            Mutation::SupplierCreate(partner("s1", "Agro", "0")),
        )
        .unwrap();

    let err = store
        .run_mutation(
            &ctx,
            Mutation::SupplierCreate(partner("s2", "Big", "10000000000000")),
        )
        .unwrap_err();
    assert_eq!(err.to_string(), SUPPLIER_FAILED);
}

#[test]
fn suppliers_sum_their_stock_and_list_stock_and_expenses() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(
            &ctx,
            Mutation::SupplierCreate(partner("s2", "Zed Feeds", "0")),
        )
        .unwrap();
    store
        .run_mutation(&ctx, Mutation::SupplierCreate(partner("s1", "Agro", "250")))
        .unwrap();
    store
        .conn()
        .execute(
            r#"INSERT INTO inventory (id, "itemName", "stockLevel", unit, category, "createdAt", "updatedAt", "farmId", "costPerUnit", "supplierId")
               VALUES ('inv1', 'Layer mash', '10', 'bags', 'FEED', '2026-12-02T00:00:00.000Z', '2026-12-02T00:00:00.000Z', ?1, '250.5', 's1')"#,
            [&ctx.farm_id],
        )
        .unwrap();
    store
        .conn()
        .execute(
            r#"INSERT INTO expenses (id, "farmId", user_id, amount, category, description, expense_date, created_at, updated_at, "supplierId")
               VALUES ('e1', ?1, 'u', '80', 'TRANSPORT', 'Delivery', '2026-12-03T00:00:00.000Z', ?2, ?2, 's1')"#,
            params![ctx.farm_id, AT],
        )
        .unwrap();

    let stats = supplier_stats(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(
        stats.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["Agro", "Zed Feeds"]
    );
    assert_eq!(
        (stats[0].order_count, stats[0].total_spent.as_str()),
        (1, "2505")
    );

    let s = supplier_statement(store.conn(), &ctx.farm_id, "s1")
        .unwrap()
        .unwrap();
    assert_eq!(s.balance_owed, "250");
    let ids: Vec<_> = s
        .entries
        .iter()
        .map(|e| (e.id.as_str(), e.kind.as_str(), e.amount.as_str()))
        .collect();
    assert_eq!(
        ids,
        [
            ("exp-e1", "Expense", "80"),
            ("inv-inv1", "Inventory", "2505")
        ]
    );
}
