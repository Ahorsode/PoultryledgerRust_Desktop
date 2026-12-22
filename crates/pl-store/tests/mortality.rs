//! Deaths, isolation and recovery against a real SQLite database: head counts
//! must move exactly as `logHealthEvent`, `returnFromIsolation` and
//! `logMortalityInIsolation` move them on the web.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::flock::FlockCreateArgs;
use pl_domain::house::HouseArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::mortality::*;
use pl_domain::{Mutation, Role};
use pl_store::{context, outbox, profile, views, Store};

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
                batch_name: "Broilers".into(),
                kind: LivestockType::PoultryBroiler,
                breed_type: "ross_308".into(),
                initial_count: 1000,
                arrival_date: "2026-12-01".into(),
                at: AT.into(),
            }),
        )
        .unwrap();
    (store, ctx)
}

fn event(id: &str, kind: HealthEventType, count: i64, room: Option<&str>) -> Mutation {
    Mutation::HealthEventLog(HealthEventArgs {
        id: id.into(),
        batch_id: "b1".into(),
        kind,
        count,
        isolation_room_id: room.map(Into::into),
        category: "Disease".into(),
        sub_category: "Gumboro".into(),
        reason: "Found near the drinkers".into(),
        log_date: None,
        at: AT.into(),
    })
}

fn give_back(count: i64) -> Mutation {
    Mutation::IsolationReturn(IsolationReturnArgs {
        batch_id: "b1".into(),
        count,
        at: AT.into(),
    })
}

fn die_isolated(id: &str, count: i64) -> Mutation {
    Mutation::IsolationDeath(IsolationDeathArgs {
        id: id.into(),
        batch_id: "b1".into(),
        count,
        category: None,
        sub_category: None,
        reason: None,
        log_date: None,
        at: AT.into(),
    })
}

fn room(id: &str) -> Mutation {
    Mutation::IsolationRoomCreate(IsolationRoomArgs {
        id: id.into(),
        name: "Sick bay A".into(),
        capacity: 50,
        at: AT.into(),
    })
}

/// (current, isolated)
fn counts(store: &Store, ctx: &AuthContext) -> (i64, i64) {
    views::counts(store.conn(), &ctx.farm_id, "b1")
        .unwrap()
        .unwrap()
}

#[test]
fn deaths_leave_the_flock_and_show_in_the_history() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, event("e1", HealthEventType::Dead, 12, None))
        .unwrap();
    assert_eq!(counts(&store, &ctx), (988, 0));
    let logs = views::mortality_logs(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].count, 12);
    assert_eq!(logs[0].batch_name, "Broilers");
    assert_eq!(logs[0].category.as_deref(), Some("Disease"));
    let flock = &views::flocks(store.conn(), &ctx.farm_id).unwrap()[0];
    assert_eq!((flock.alive, flock.dead, flock.start), (988, 12, 1000));
}

#[test]
fn a_full_isolation_round_trip_keeps_every_bird_counted() {
    let (mut store, ctx) = setup();
    store.run_mutation(&ctx, room("r1")).unwrap();
    store
        .run_mutation(&ctx, event("e1", HealthEventType::Sick, 30, Some("r1")))
        .unwrap();
    assert_eq!(counts(&store, &ctx), (970, 30));
    // Sick birds are not deaths, so the history stays empty.
    assert!(views::mortality_logs(store.conn(), &ctx.farm_id)
        .unwrap()
        .is_empty());

    store.run_mutation(&ctx, give_back(20)).unwrap();
    assert_eq!(counts(&store, &ctx), (990, 10));

    store.run_mutation(&ctx, die_isolated("e2", 4)).unwrap();
    assert_eq!(counts(&store, &ctx), (990, 6));
    let flock = &views::flocks(store.conn(), &ctx.farm_id).unwrap()[0];
    assert_eq!(
        (flock.alive, flock.isolation_count, flock.dead),
        (990, 6, 4)
    );
    let logs = views::mortality_logs(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(logs[0].sub_category.as_deref(), Some(UNKNOWN_CAUSE));
}

#[test]
fn isolation_cannot_give_back_or_lose_more_than_it_holds() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, event("e1", HealthEventType::Sick, 5, None))
        .unwrap();
    let queued = outbox::counts(store.conn(), &ctx.farm_id).unwrap().pending;
    let err = store.run_mutation(&ctx, give_back(6)).unwrap_err();
    assert_eq!(err.to_string(), NOT_ENOUGH_TO_RETURN);
    let err = store.run_mutation(&ctx, die_isolated("e2", 6)).unwrap_err();
    assert_eq!(err.to_string(), NOT_ENOUGH_ISOLATED);
    assert_eq!(counts(&store, &ctx), (995, 5));
    assert_eq!(
        outbox::counts(store.conn(), &ctx.farm_id).unwrap().pending,
        queued
    );
}

#[test]
fn a_failed_event_leaves_nothing_behind() {
    let (mut store, ctx) = setup();
    // Unknown room: the foreign key refuses and the whole change rolls back.
    let err = store
        .run_mutation(&ctx, event("e1", HealthEventType::Sick, 5, Some("nope")))
        .unwrap_err();
    assert_eq!(err.to_string(), LOG_FAILED);
    assert_eq!(counts(&store, &ctx), (1000, 0));
}

#[test]
fn permissions_match_the_web() {
    let (mut store, mut ctx) = setup();
    ctx.is_farm_owner = false;
    ctx.role = Role::Worker;
    ctx.membership_role = Some(Role::Worker);
    ctx.permissions = Permissions {
        can_edit_batches: true,
        ..Default::default()
    };
    // Flock editors may add rooms but not log deaths.
    store.run_mutation(&ctx, room("r1")).unwrap();
    let err = store
        .run_mutation(&ctx, event("e1", HealthEventType::Dead, 1, None))
        .unwrap_err();
    assert_eq!(err.to_string(), UNAUTHORIZED);

    ctx.permissions = Permissions {
        can_edit_mortality: true,
        ..Default::default()
    };
    store
        .run_mutation(&ctx, event("e1", HealthEventType::Dead, 1, None))
        .unwrap();
    store.run_mutation(&ctx, room("r2")).unwrap();
}

#[test]
fn queued_events_round_trip_through_the_outbox() {
    let (mut store, ctx) = setup();
    let m = event("e1", HealthEventType::Sick, 5, None);
    store.run_mutation(&ctx, m.clone()).unwrap();
    let (_, last) = outbox::pending(store.conn(), &ctx.farm_id)
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(last, m);
}

#[test]
fn deaths_in_quarantine_keep_the_cause_notes_and_date() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, event("s1", HealthEventType::Sick, 10, None))
        .unwrap();
    let before = counts(&store, &ctx);
    store
        .run_mutation(
            &ctx,
            Mutation::IsolationDeath(IsolationDeathArgs {
                id: "q1".into(),
                batch_id: "b1".into(),
                count: 4,
                category: Some("Disease".into()),
                sub_category: Some("Gumboro".into()),
                reason: Some(String::new()),
                log_date: Some("2026-12-18".into()),
                at: AT.into(),
            }),
        )
        .unwrap();
    // Only the quarantine count drops; those birds had already left the flock.
    assert_eq!(counts(&store, &ctx), (before.0, before.1 - 4));
    let row: (String, String, String, String, String) = store
        .conn()
        .query_row(
            r#"SELECT type, category, sub_category, reason, "logDate" FROM mortality WHERE id = 'q1'"#,
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(
        (
            row.0.as_str(),
            row.1.as_str(),
            row.2.as_str(),
            row.3.as_str(),
            row.4.as_str()
        ),
        (
            "DEAD",
            "Disease",
            "Gumboro",
            "Mortality while in isolation",
            "2026-12-18T00:00:00.000Z"
        )
    );
}
