//! The flock page's data (`getFlockDeepDive`) and weighings (`logWeight`)
//! against a real SQLite database.

use pl_domain::access::AuthContext;
use pl_domain::eggs::{EggCounts, EggCreateArgs};
use pl_domain::feed::{FeedingCreateArgs, FeedingDeleteArgs, InventoryCreateArgs};
use pl_domain::flock::FlockCreateArgs;
use pl_domain::house::HouseArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::money::Quantity;
use pl_domain::mortality::{HealthEventArgs, HealthEventType};
use pl_domain::weight::{WeightLogArgs, LOG_FAILED};
use pl_domain::Mutation;
use pl_store::detail::{flock_detail, DetailAccess};
use pl_store::{context, profile, Store};

const HEALTH: DetailAccess = DetailAccess {
    edit_health: true,
    view_finance: false,
    edit_finance: false,
};
const AT: &str = "2026-12-21T09:00:00.000Z";
const NOW: &str = "2026-12-21T12:00:00.000Z";

fn q(s: &str) -> Quantity {
    Quantity::from_db_text(s).unwrap()
}

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    let mut run = |m| store.run_mutation(&ctx, m).unwrap();
    run(Mutation::HouseCreate(HouseArgs {
        id: "h1".into(),
        name: "House 1".into(),
        capacity: 2000,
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
    run(Mutation::InventoryCreate(InventoryCreateArgs {
        id: "maize".into(),
        item_name: "Layer mash".into(),
        stock_level: q("50"),
        unit: "bags".into(),
        category: Some("FEED".into()),
        at: AT.into(),
        ..Default::default()
    }));
    (store, ctx)
}

fn weigh(id: &str, kg: &str, day: &str) -> Mutation {
    Mutation::WeightLog(WeightLogArgs {
        id: id.into(),
        batch_id: "b1".into(),
        average_weight: q(kg),
        log_date: day.into(),
        at: AT.into(),
    })
}

fn feed(id: &str, bags: &str, day: &str) -> Mutation {
    Mutation::FeedingCreate(FeedingCreateArgs {
        id: id.into(),
        batch_id: "b1".into(),
        feed_type_id: Some("maize".into()),
        formulation_id: None,
        amount_consumed: q(bags),
        log_date: day.into(),
        at: AT.into(),
    })
}

fn eggs(id: &str, n: i64, day: &str) -> Mutation {
    Mutation::EggCreate(EggCreateArgs {
        id: id.into(),
        batch_id: "b1".into(),
        counts: EggCounts {
            eggs_collected: n,
            unusable_count: 0,
            quality_grade: None,
            is_sorted: false,
            small_count: 0,
            medium_count: 0,
            large_count: 0,
            log_date: day.into(),
        },
        new_category_id: format!("cat-{id}"),
        new_inventory_id: format!("inv-{id}"),
        at: AT.into(),
    })
}

fn died(id: &str, n: i64, day: Option<&str>, kind: HealthEventType) -> Mutation {
    Mutation::HealthEventLog(HealthEventArgs {
        id: id.into(),
        batch_id: "b1".into(),
        kind,
        count: n,
        isolation_room_id: None,
        category: "Unknown".into(),
        sub_category: "Unknown cause yet".into(),
        reason: String::new(),
        log_date: day.map(Into::into),
        at: AT.into(),
    })
}

#[test]
fn weighings_are_kept_to_three_decimals() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, weigh("w1", "1.23456", "2026-12-10"))
        .unwrap();
    let d = flock_detail(
        store.conn(),
        &ctx.farm_id,
        "b1",
        NOW,
        DetailAccess::default(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(d.logs.weight_records[0].average_weight, "1.235");
    assert_eq!(
        d.logs.weight_records[0].log_date,
        "2026-12-10T00:00:00.000Z"
    );
    assert_eq!(
        d.logs.weight_records[0]
            .user
            .as_ref()
            .map(|u| u.role.as_str()),
        Some("OWNER")
    );

    let mut missing = weigh("w2", "1", "2026-12-10");
    if let Mutation::WeightLog(a) = &mut missing {
        a.batch_id = "ghost".into();
    }
    assert_eq!(
        store.run_mutation(&ctx, missing).unwrap_err().to_string(),
        LOG_FAILED
    );
}

#[test]
fn metrics_and_series_follow_the_web() {
    let (mut store, ctx) = setup();
    for m in [
        feed("f1", "10", "2026-12-10"),
        feed("f2", "5.5", "2026-12-12"),
        eggs("e1", 300, "2026-12-11"),
        eggs("e2", 200, "2026-12-11"),
        eggs("e3", 250, "2026-12-12"),
        died("m1", 10, Some("2026-12-05"), HealthEventType::Dead),
        died("m2", 5, Some("2026-12-07"), HealthEventType::Dead),
        died("m3", 20, Some("2026-12-07"), HealthEventType::Sick),
        weigh("w1", "1.5", "2026-12-08"),
        weigh("w2", "1.6", "2026-12-15"),
    ] {
        store.run_mutation(&ctx, m).unwrap();
    }
    // A deleted feeding still counts, as `getFlockDeepDive` reads every log.
    store
        .run_mutation(
            &ctx,
            Mutation::FeedingDelete(FeedingDeleteArgs {
                id: "f2".into(),
                reason: "Logged twice".into(),
                delete_log_id: "d1".into(),
                at: AT.into(),
            }),
        )
        .unwrap();

    let d = flock_detail(store.conn(), &ctx.farm_id, "b1", NOW, HEALTH)
        .unwrap()
        .unwrap();
    let m = &d.metrics;
    assert_eq!(m.age_in_days, 20);
    assert_eq!(m.total_feed, 15.5);
    assert_eq!(m.total_eggs, 750);
    assert_eq!(m.total_mortality, 15);
    assert_eq!(m.mortality_rate, 1.5);
    assert_eq!(m.latest_weight, 1.6);
    // 15.5 / (965 * 1.6) = 0.01003…
    assert_eq!(m.fcr, 0.01);
    assert!(m.is_layer);

    assert_eq!(d.batch.current_count, 965);
    let labels: Vec<_> = d
        .egg_daily
        .iter()
        .map(|p| (p.label.as_str(), p.eggs))
        .collect();
    assert_eq!(labels, vec![("Dec 11", 500), ("Dec 12", 250)]);
    let deaths: Vec<_> = d
        .mortality_daily
        .iter()
        .map(|p| (p.label.as_str(), p.deaths, p.rate))
        .collect();
    assert_eq!(deaths, vec![("Dec 5", 10, 1.0), ("Dec 7", 5, 1.5)]);

    // Newest first.
    assert_eq!(d.logs.feeding_logs[0].id, "f2");
    assert_eq!(
        d.logs.feeding_logs[0].item_name.as_deref(),
        Some("Layer mash")
    );
    assert_eq!(d.logs.mortality_records.len(), 3);
    assert_eq!(d.feed_inventory.len(), 1);
    assert_eq!(d.feed_inventory[0].stock_level, "34.5");
}

#[test]
fn an_unknown_flock_has_no_page() {
    let (store, ctx) = setup();
    assert!(
        flock_detail(store.conn(), &ctx.farm_id, "ghost", NOW, HEALTH)
            .unwrap()
            .is_none()
    );
}
