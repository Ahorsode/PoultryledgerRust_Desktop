//! Egg collections against a real SQLite database: stored totals, the
//! "Unsorted" category and the egg stock item must come out as
//! `createEggProduction`, `updateEggProduction` and `deleteEggProduction` leave them.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::eggs::*;
use pl_domain::flock::FlockCreateArgs;
use pl_domain::house::HouseArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::{Mutation, Role};
use pl_store::{context, outbox, profile, views, Store};
use rusqlite::params;

const AT: &str = "2026-12-21T09:00:00.000Z";

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::HouseCreate(HouseArgs {
                id: "h1".into(),
                name: "Layer house".into(),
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
                batch_name: "Layers A".into(),
                kind: LivestockType::PoultryLayer,
                breed_type: "isa_brown".into(),
                initial_count: 1000,
                arrival_date: "2026-06-01".into(),
                at: AT.into(),
            }),
        )
        .unwrap();
    (store, ctx)
}

fn counts(good: i64, unusable: i64) -> EggCounts {
    EggCounts {
        eggs_collected: good,
        unusable_count: unusable,
        quality_grade: Some("MEDIUM".into()),
        is_sorted: false,
        small_count: 0,
        medium_count: 0,
        large_count: 0,
        log_date: "2026-12-21".into(),
    }
}

fn create(id: &str, good: i64, unusable: i64) -> Mutation {
    Mutation::EggCreate(EggCreateArgs {
        id: id.into(),
        batch_id: "b1".into(),
        counts: counts(good, unusable),
        new_category_id: format!("cat-{id}"),
        new_inventory_id: format!("inv-{id}"),
        at: AT.into(),
    })
}

fn egg_stock(store: &Store) -> Vec<(String, String, String)> {
    let mut stmt = store
        .conn()
        .prepare(r#"SELECT id, "itemName", "stockLevel" FROM inventory WHERE category = 'EGGS'"#)
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn collections_store_total_laid_and_fill_stock() {
    let (mut store, ctx) = setup();
    store.run_mutation(&ctx, create("e1", 300, 6)).unwrap();
    store.run_mutation(&ctx, create("e2", 45, 0)).unwrap();

    let logs = views::egg_logs(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(logs.len(), 2);
    let e1 = logs.iter().find(|l| l.id == "e1").unwrap();
    assert_eq!(
        (e1.eggs_collected, e1.eggs_remaining, e1.unusable_count),
        (306, 300, 6)
    );
    assert_eq!(e1.log_date, "2026-12-21T00:00:00.000Z");
    assert_eq!(e1.batch_name.as_deref(), Some("Layers A"));

    // One "Unsorted" category and one stock item, made by the first collection.
    let cats: i64 = store
        .conn()
        .query_row(
            "SELECT count(*) FROM egg_categories WHERE name = 'Unsorted'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cats, 1);
    assert_eq!(
        egg_stock(&store),
        vec![("inv-e1".into(), "Eggs (Unsorted)".into(), "345".into())]
    );
}

#[test]
fn no_good_eggs_means_no_stock_item() {
    let (mut store, ctx) = setup();
    store.run_mutation(&ctx, create("e1", 0, 4)).unwrap();
    assert!(egg_stock(&store).is_empty());
}

#[test]
fn edits_change_counts_but_not_stock() {
    let (mut store, ctx) = setup();
    store.run_mutation(&ctx, create("e1", 300, 6)).unwrap();
    let mut c = counts(280, 10);
    c.log_date = "2026-12-20".into();
    store
        .run_mutation(
            &ctx,
            Mutation::EggUpdate(EggUpdateArgs {
                id: "e1".into(),
                counts: c,
                at: AT.into(),
            }),
        )
        .unwrap();
    let e1 = views::egg_logs(store.conn(), &ctx.farm_id)
        .unwrap()
        .remove(0);
    assert_eq!(
        (e1.eggs_collected, e1.eggs_remaining, e1.unusable_count),
        (290, 300, 10)
    );
    assert_eq!(e1.log_date, "2026-12-20T00:00:00.000Z");
    assert_eq!(egg_stock(&store)[0].2, "300");

    let missing = store
        .run_mutation(
            &ctx,
            Mutation::EggUpdate(EggUpdateArgs {
                id: "nope".into(),
                counts: counts(1, 0),
                at: AT.into(),
            }),
        )
        .unwrap_err();
    assert_eq!(missing.to_string(), UPDATE_FAILED);
}

#[test]
fn delete_logs_the_row_and_hides_it() {
    let (mut store, ctx) = setup();
    store.run_mutation(&ctx, create("e1", 300, 6)).unwrap();
    let delete = |reason: &str| {
        Mutation::EggDelete(EggDeleteArgs {
            id: "e1".into(),
            reason: reason.into(),
            delete_log_id: "d1".into(),
            at: AT.into(),
        })
    };
    let err = store.run_mutation(&ctx, delete("typo")).unwrap_err();
    assert_eq!(err.to_string(), REASON_REQUIRED);

    store.run_mutation(&ctx, delete("Entered twice")).unwrap();
    assert!(views::egg_logs(store.conn(), &ctx.farm_id)
        .unwrap()
        .is_empty());
    let (table, reason, data): (String, String, String) = store
        .conn()
        .query_row(
            "SELECT table_name, reason, deleted_data_csv FROM delete_logs WHERE id = ?1",
            params!["d1"],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (table.as_str(), reason.as_str()),
        ("egg_production", "Entered twice")
    );
    let row: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(row["eggsCollected"], 306);
    // The eggs stay in stock, as on the web.
    assert_eq!(egg_stock(&store)[0].2, "300");
}

#[test]
fn a_bad_flock_rolls_everything_back() {
    let (mut store, ctx) = setup();
    let m = Mutation::EggCreate(EggCreateArgs {
        batch_id: "missing".into(),
        ..match create("e1", 30, 0) {
            Mutation::EggCreate(a) => a,
            _ => unreachable!(),
        }
    });
    assert_eq!(
        store.run_mutation(&ctx, m).unwrap_err().to_string(),
        CREATE_FAILED
    );
    let cats: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM egg_categories", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cats, 0);
    assert!(outbox::pending(store.conn(), &ctx.farm_id)
        .unwrap()
        .iter()
        .all(|(_, m)| m.name() != "egg_production.create"));
}

#[test]
fn only_egg_editors_may_log() {
    let (mut store, mut ctx) = setup();
    ctx.is_farm_owner = false;
    ctx.role = Role::Worker;
    ctx.membership_role = Some(Role::Worker);
    ctx.permissions = Permissions {
        can_edit_batches: true,
        ..Default::default()
    };
    let err = store.run_mutation(&ctx, create("e1", 30, 0)).unwrap_err();
    assert_eq!(err.to_string(), UNAUTHORIZED);
    ctx.permissions = Permissions {
        can_edit_eggs: true,
        ..Default::default()
    };
    store.run_mutation(&ctx, create("e1", 30, 0)).unwrap();
}

#[test]
fn settings_default_like_the_web() {
    let (store, ctx) = setup();
    let s = views::egg_settings(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(s.eggs_per_crate, 30);
    assert_eq!(s.default_egg_unit, "crate");
    assert_eq!(s.default_egg_sort_mode, "unsorted");
    assert!(!s.allow_egg_unit_change && !s.allow_egg_sort_mode_change);
}
