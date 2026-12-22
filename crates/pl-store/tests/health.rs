//! Vaccination and medication schedules against a real SQLite database:
//! stock must move as `createHealthSchedulesBulk` and
//! `updateHealthScheduleStatus` move it on the web.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::feed::InventoryCreateArgs;
use pl_domain::flock::FlockCreateArgs;
use pl_domain::health::*;
use pl_domain::house::HouseArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::money::Quantity;
use pl_domain::{Mutation, Role};
use pl_store::{context, profile, views, Store};

const AT: &str = "2026-12-21T09:00:00.000Z";

fn q(s: &str) -> Quantity {
    Quantity::from_db_text(s).unwrap()
}

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::HouseCreate(HouseArgs {
                id: "h1".into(),
                name: "House 1".into(),
                capacity: 2000,
                at: AT.into(),
            }),
        )
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::FlockCreate(FlockCreateArgs {
                id: "b1".into(),
                house_id: "h1".into(),
                batch_name: "Layers".into(),
                kind: LivestockType::PoultryLayer,
                breed_type: "isa_brown".into(),
                initial_count: 500,
                arrival_date: "2026-12-01".into(),
                at: AT.into(),
            }),
        )
        .unwrap();
    (store, ctx)
}

fn register(
    kind: ScheduleKind,
    name: &str,
    usage: &str,
    qty: Option<&str>,
    unit: &str,
) -> Mutation {
    Mutation::HealthItemRegister(ItemRegisterArgs {
        id: format!("item-{name}"),
        kind,
        name: name.into(),
        usage_type: usage.into(),
        quantity: qty.map(q),
        unit: Some(unit.into()),
        at: AT.into(),
    })
}

fn entry(
    id: &str,
    kind: ScheduleKind,
    name: &str,
    status: &str,
    usage: &str,
    qty: Option<&str>,
) -> ScheduleEntry {
    ScheduleEntry {
        id: id.into(),
        kind,
        batch_id: "b1".into(),
        name: name.into(),
        is_new_item: false,
        new_inventory_id: format!("new-{id}"),
        scheduled_date: "2026-12-22".into(),
        status: status.into(),
        usage_type: usage.into(),
        quantity: qty.map(q),
        unit: None,
        notes: None,
    }
}

fn create(entries: Vec<ScheduleEntry>) -> Mutation {
    Mutation::HealthSchedulesCreate(SchedulesCreateArgs {
        entries,
        at: AT.into(),
    })
}

fn status(kind: ScheduleKind, id: &str, to: &str) -> Mutation {
    Mutation::HealthScheduleStatus(StatusArgs {
        kind,
        id: id.into(),
        status: to.into(),
        at: AT.into(),
    })
}

type Offered = Vec<(String, String)>;

/// Name and stock of the items offered on the vaccine and medicine lists.
fn offered(store: &Store, ctx: &AuthContext) -> (Offered, Offered) {
    let inv = views::health_inventory(store.conn(), &ctx.farm_id).unwrap();
    let pairs = |v: Vec<views::HealthItemView>| {
        v.into_iter()
            .map(|i| (i.item_name, i.stock_level))
            .collect()
    };
    (pairs(inv.vaccine), pairs(inv.medicine))
}

fn stock(store: &Store, name: &str) -> String {
    store
        .conn()
        .query_row(
            r#"SELECT "stockLevel" FROM inventory WHERE "itemName" = ?1"#,
            [name],
            |r| r.get(0),
        )
        .unwrap()
}

const VAX: ScheduleKind = ScheduleKind::Vaccination;
const MED: ScheduleKind = ScheduleKind::Medication;

#[test]
fn a_one_time_vaccine_is_used_once() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, register(VAX, "Gumboro", ONE_TIME, None, "dose"))
        .unwrap();
    assert_eq!(
        offered(&store, &ctx).0,
        vec![("Gumboro".into(), "1".into())]
    );

    store
        .run_mutation(
            &ctx,
            create(vec![entry("s1", VAX, "gumboro", PENDING, ONE_TIME, None)]),
        )
        .unwrap();
    assert_eq!(stock(&store, "Gumboro"), "1");
    store
        .run_mutation(&ctx, status(VAX, "s1", COMPLETED))
        .unwrap();
    assert_eq!(stock(&store, "Gumboro"), "0");
    assert!(offered(&store, &ctx).0.is_empty());

    let err = store
        .run_mutation(
            &ctx,
            create(vec![entry("s2", VAX, "Gumboro", PENDING, ONE_TIME, None)]),
        )
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "\"Gumboro\" is one-time use and has already been used."
    );

    // Back to pending puts the dose back.
    store
        .run_mutation(&ctx, status(VAX, "s1", "PENDING"))
        .unwrap();
    assert_eq!(stock(&store, "Gumboro"), "1");
    assert_eq!(offered(&store, &ctx).0.len(), 1);
}

#[test]
fn a_measured_medicine_loses_the_amount() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, register(MED, "Amoxil", QUANTITY, Some("500"), "ml"))
        .unwrap();
    store
        .run_mutation(
            &ctx,
            create(vec![entry(
                "m1",
                MED,
                "Amoxil",
                COMPLETED,
                QUANTITY,
                Some("200"),
            )]),
        )
        .unwrap();
    assert_eq!(stock(&store, "Amoxil"), "300");
    assert_eq!(
        offered(&store, &ctx).1,
        vec![("Amoxil".into(), "300".into())]
    );

    let err = store
        .run_mutation(
            &ctx,
            create(vec![entry(
                "m2",
                MED,
                "Amoxil",
                COMPLETED,
                QUANTITY,
                Some("300.5"),
            )]),
        )
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Not enough \"Amoxil\" in stock (300 ml available, 300.5 requested)."
    );
    // The whole batch of entries was refused.
    assert!(
        views::health_schedules(store.conn(), &ctx.farm_id)
            .unwrap()
            .medications
            .len()
            == 1
    );

    store
        .run_mutation(&ctx, status(MED, "m1", "CANCELLED"))
        .unwrap();
    assert_eq!(stock(&store, "Amoxil"), "500");
}

#[test]
fn a_new_item_is_added_to_stock_once() {
    let (mut store, ctx) = setup();
    let mut first = entry("s1", VAX, "Newcastle Lasota", COMPLETED, ONE_TIME, None);
    first.is_new_item = true;
    let mut second = entry("s2", VAX, "newcastle lasota", PENDING, ONE_TIME, None);
    second.is_new_item = true;
    store
        .run_mutation(&ctx, create(vec![first, second]))
        .unwrap();
    let items: i64 = store
        .conn()
        .query_row("SELECT COUNT(*) FROM inventory", [], |r| r.get(0))
        .unwrap();
    assert_eq!(items, 1);
    // Completed at once, so the one dose is gone.
    assert_eq!(stock(&store, "Newcastle Lasota"), "0");
    let category: String = store
        .conn()
        .query_row("SELECT category FROM inventory", [], |r| r.get(0))
        .unwrap();
    assert_eq!(category, "VACCINE");

    let list = views::health_schedules(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(list.vaccinations.len(), 2);
    assert_eq!(
        list.vaccinations[0].scheduled_date,
        "2026-12-22T00:00:00.000Z"
    );
    assert_eq!(list.vaccinations[0].quantity.as_deref(), Some("1"));
    assert_eq!(list.vaccinations[0].unit.as_deref(), Some("dose"));
    assert_eq!(list.vaccinations[0].batch_name.as_deref(), Some("Layers"));
}

#[test]
fn lower_case_categories_are_not_health_stock() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(
            &ctx,
            Mutation::InventoryCreate(InventoryCreateArgs {
                id: "x".into(),
                item_name: "Vitamins".into(),
                stock_level: q("4"),
                unit: "sachet".into(),
                category: Some("medicine".into()),
                at: AT.into(),
                ..Default::default()
            }),
        )
        .unwrap();
    assert_eq!(offered(&store, &ctx), (vec![], vec![]));
    // Completing a schedule for it leaves that stock alone, as on the web.
    store
        .run_mutation(
            &ctx,
            create(vec![entry(
                "m1",
                MED,
                "Vitamins",
                COMPLETED,
                QUANTITY,
                Some("1"),
            )]),
        )
        .unwrap();
    assert_eq!(stock(&store, "Vitamins"), "4");
}

#[test]
fn missing_batches_and_schedules() {
    let (mut store, ctx) = setup();
    let mut e = entry("s1", VAX, "Gumboro", PENDING, ONE_TIME, None);
    e.batch_id = "ghost".into();
    assert_eq!(
        store
            .run_mutation(&ctx, create(vec![e]))
            .unwrap_err()
            .to_string(),
        BATCH_NOT_FOUND
    );
    assert_eq!(
        store
            .run_mutation(&ctx, status(VAX, "nope", COMPLETED))
            .unwrap_err()
            .to_string(),
        SCHEDULE_NOT_FOUND
    );
    store
        .run_mutation(
            &ctx,
            create(vec![entry("s1", MED, "Gumboro", PENDING, ONE_TIME, None)]),
        )
        .unwrap();
    let del = |kind| {
        Mutation::HealthScheduleDelete(ScheduleDeleteArgs {
            kind,
            id: "s1".into(),
            at: AT.into(),
        })
    };
    // Wrong list: not found.
    assert_eq!(
        store.run_mutation(&ctx, del(VAX)).unwrap_err().to_string(),
        SCHEDULE_NOT_FOUND
    );
    store.run_mutation(&ctx, del(MED)).unwrap();
    assert!(views::health_schedules(store.conn(), &ctx.farm_id)
        .unwrap()
        .medications
        .is_empty());
}

#[test]
fn only_health_editors_may_schedule() {
    let (mut store, mut ctx) = setup();
    store
        .run_mutation(
            &ctx,
            create(vec![entry("s1", VAX, "Gumboro", PENDING, ONE_TIME, None)]),
        )
        .unwrap();
    ctx.is_farm_owner = false;
    ctx.role = Role::Worker;
    ctx.membership_role = Some(Role::Worker);
    ctx.permissions = Permissions {
        can_view_health: true,
        ..Default::default()
    };
    fn store_err(store: &mut Store, ctx: &AuthContext, m: Mutation) -> String {
        store.run_mutation(ctx, m).unwrap_err().to_string()
    }
    assert_eq!(
        store_err(
            &mut store,
            &ctx,
            create(vec![entry("s2", VAX, "Gumboro", PENDING, ONE_TIME, None)])
        ),
        UNAUTHORIZED
    );
    assert_eq!(
        store_err(
            &mut store,
            &ctx,
            register(VAX, "Gumboro", ONE_TIME, None, "dose")
        ),
        UNAUTHORIZED
    );
    // The web has no permission check on status changes.
    store
        .run_mutation(&ctx, status(VAX, "s1", CANCELLED))
        .unwrap();
}
