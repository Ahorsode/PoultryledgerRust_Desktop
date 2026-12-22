//! Feed stock, feed mixes and feeding logs against a real SQLite database:
//! stock must move exactly as `createInventoryItem`, `createFeedFormulation`
//! and `createFeedingLog` move it on the web.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::feed::*;
use pl_domain::flock::FlockCreateArgs;
use pl_domain::house::HouseArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::money::Quantity;
use pl_domain::{Mutation, Role};
use pl_store::{context, profile, views, Store};
use rusqlite::params;

const AT: &str = "2026-12-21T09:00:00.000Z";

fn q(s: &str) -> Quantity {
    Quantity::from_db_text(s).unwrap()
}

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    let run = |store: &mut Store, m| store.run_mutation(&ctx, m).unwrap();
    run(
        &mut store,
        Mutation::HouseCreate(HouseArgs {
            id: "h1".into(),
            name: "House 1".into(),
            capacity: 2000,
            at: AT.into(),
        }),
    );
    run(
        &mut store,
        Mutation::FlockCreate(FlockCreateArgs {
            id: "b1".into(),
            house_id: "h1".into(),
            batch_name: "Broilers".into(),
            kind: LivestockType::PoultryBroiler,
            breed_type: "ross_308".into(),
            initial_count: 100,
            arrival_date: "2026-12-01".into(),
            at: AT.into(),
        }),
    );
    run(&mut store, item("maize", "Maize", "10", "FEED"));
    run(&mut store, item("soya", "Soya meal", "4", "feed"));
    run(&mut store, item("vax", "Gumboro vaccine", "3", "MEDICINE"));
    (store, ctx)
}

fn item(id: &str, name: &str, stock: &str, category: &str) -> Mutation {
    Mutation::InventoryCreate(InventoryCreateArgs {
        id: id.into(),
        item_name: name.into(),
        stock_level: q(stock),
        unit: "bags".into(),
        category: Some(category.into()),
        at: AT.into(),
        ..Default::default()
    })
}

fn feeding(id: &str, item: Option<&str>, mix: Option<&str>, bags: &str) -> Mutation {
    Mutation::FeedingCreate(FeedingCreateArgs {
        id: id.into(),
        batch_id: "b1".into(),
        feed_type_id: item.map(Into::into),
        formulation_id: mix.map(Into::into),
        amount_consumed: q(bags),
        log_date: "2026-12-21".into(),
        at: AT.into(),
    })
}

fn mix(id: &str, parts: &[(&str, &str)]) -> Mutation {
    Mutation::FormulationCreate(FormulationCreateArgs {
        id: id.into(),
        name: "Starter mix".into(),
        kind: FeedType::Starter,
        target_livestock: Some("POULTRY_BROILER".into()),
        ingredients: parts
            .iter()
            .map(|(inv, bags)| IngredientArgs {
                id: format!("{id}-{inv}"),
                inventory_id: (*inv).into(),
                quantity: q(bags),
            })
            .collect(),
        at: AT.into(),
    })
}

fn stock(store: &Store, ctx: &AuthContext) -> Vec<(String, String, bool)> {
    views::stock_items(store.conn(), &ctx.farm_id)
        .unwrap()
        .into_iter()
        .map(|i| (i.item_name, i.stock_level, i.is_feed))
        .collect()
}

#[test]
fn stock_lists_items_with_stock_by_name() {
    let (store, ctx) = setup();
    assert_eq!(
        stock(&store, &ctx),
        vec![
            ("Gumboro vaccine".into(), "3".into(), false),
            ("Maize".into(), "10".into(), true),
            ("Soya meal".into(), "4".into(), true),
        ]
    );
    assert!(views::stock_items(store.conn(), &ctx.farm_id).unwrap()[1].is_low_stock);
}

#[test]
fn feeding_from_stock_takes_the_bags_off() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, feeding("f1", Some("maize"), None, "2.5"))
        .unwrap();
    assert_eq!(stock(&store, &ctx)[1].1, "7.5");

    let err = store
        .run_mutation(&ctx, feeding("f2", Some("maize"), None, "8"))
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Insufficient stock for Maize (7.5 bags available)"
    );
    let err = store
        .run_mutation(&ctx, feeding("f3", Some("nope"), None, "1"))
        .unwrap_err();
    assert_eq!(err.to_string(), ITEM_NOT_FOUND);

    let logs = views::feeding_logs(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].feed_label, "Maize");
    assert_eq!(logs[0].amount_consumed, "2.5");
    assert_eq!(logs[0].batch_name.as_deref(), Some("Broilers"));
}

#[test]
fn an_item_used_up_drops_off_the_list() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, feeding("f1", Some("soya"), None, "4"))
        .unwrap();
    assert!(stock(&store, &ctx).iter().all(|(n, _, _)| n != "Soya meal"));
}

#[test]
fn a_mix_takes_its_ingredients_from_stock_and_feeds_from_its_own() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, mix("m1", &[("maize", "6"), ("soya", "1.5")]))
        .unwrap();
    assert_eq!(stock(&store, &ctx)[1].1, "4");
    assert_eq!(stock(&store, &ctx)[2].1, "2.5");
    let mixes = views::formulations(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(mixes[0].stock_level, "7.5");
    assert_eq!(mixes[0].kind, "STARTER");
    assert_eq!(mixes[0].ingredients.len(), 2);
    assert_eq!(mixes[0].ingredients[0].item_name, "Maize");

    store
        .run_mutation(&ctx, feeding("f1", None, Some("m1"), "7"))
        .unwrap();
    let err = store
        .run_mutation(&ctx, feeding("f2", None, Some("m1"), "1"))
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Insufficient stock for Starter mix (0.5 bags available)"
    );
    let logs = views::feeding_logs(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(logs[0].feed_label, "Starter mix");
}

#[test]
fn a_mix_needs_enough_of_every_ingredient() {
    let (mut store, ctx) = setup();
    let err = store
        .run_mutation(&ctx, mix("m1", &[("maize", "2"), ("soya", "5")]))
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Insufficient stock for Soya meal (4 available)"
    );
    // Nothing was taken.
    assert_eq!(stock(&store, &ctx)[1].1, "10");
    let err = store
        .run_mutation(&ctx, mix("m2", &[("ghost", "1")]))
        .unwrap_err();
    assert_eq!(err.to_string(), INGREDIENT_NOT_FOUND);
}

#[test]
fn edit_and_delete_leave_stock_alone() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, feeding("f1", Some("maize"), None, "2"))
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::FeedingUpdate(FeedingUpdateArgs {
                id: "f1".into(),
                feed_type_id: Some("maize".into()),
                amount_consumed: q("3"),
                at: AT.into(),
            }),
        )
        .unwrap();
    assert_eq!(
        views::feeding_logs(store.conn(), &ctx.farm_id).unwrap()[0].amount_consumed,
        "3"
    );
    assert_eq!(stock(&store, &ctx)[1].1, "8");

    let del = |reason: &str| {
        Mutation::FeedingDelete(FeedingDeleteArgs {
            id: "f1".into(),
            reason: reason.into(),
            delete_log_id: "d1".into(),
            at: AT.into(),
        })
    };
    assert_eq!(
        store
            .run_mutation(&ctx, del("oops"))
            .unwrap_err()
            .to_string(),
        REASON_REQUIRED
    );
    store.run_mutation(&ctx, del("Logged twice")).unwrap();
    assert!(views::feeding_logs(store.conn(), &ctx.farm_id)
        .unwrap()
        .is_empty());
    let table: String = store
        .conn()
        .query_row(
            "SELECT table_name FROM delete_logs WHERE id = ?1",
            params!["d1"],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(table, "feeding_logs");
    assert_eq!(stock(&store, &ctx)[1].1, "8");
}

#[test]
fn fcr_counts_all_feed_and_the_last_two_weighings() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, feeding("f1", Some("maize"), None, "5"))
        .unwrap();
    let weigh = |id: &str, kg: &str, day: &str| {
        store
            .conn()
            .execute(
                r#"INSERT INTO weight_records (id, "batchId", "averageWeight", "logDate", "farmId", "createdAt")
                   VALUES (?1, 'b1', ?2, ?3, ?4, ?3)"#,
                params![id, kg, day, ctx.farm_id],
            )
            .unwrap();
    };
    weigh("w1", "0.5", "2026-12-10T00:00:00.000Z");
    weigh("w2", "1.0", "2026-12-14T00:00:00.000Z");
    weigh("w3", "1.05", "2026-12-20T00:00:00.000Z");
    let eff = views::feed_efficiency(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(eff.len(), 1);
    // 5 / (0.05 * 100) = 1.00
    assert_eq!(
        (
            eff[0].total_feed.as_str(),
            eff[0].fcr.as_str(),
            eff[0].current_weight.as_str()
        ),
        ("5", "1.00", "1.05")
    );
}

#[test]
fn only_inventory_editors_may_add_stock() {
    let (mut store, mut ctx) = setup();
    ctx.is_farm_owner = false;
    ctx.role = Role::Worker;
    ctx.membership_role = Some(Role::Worker);
    ctx.permissions = Permissions {
        can_edit_feeding: true,
        ..Default::default()
    };
    let err = store
        .run_mutation(&ctx, item("x", "Grower", "1", "FEED"))
        .unwrap_err();
    assert_eq!(err.to_string(), ITEM_UNAUTHORIZED);
    // Feeding has no permission check on the web, so none here either.
    store
        .run_mutation(&ctx, feeding("f1", Some("maize"), None, "1"))
        .unwrap();
}
