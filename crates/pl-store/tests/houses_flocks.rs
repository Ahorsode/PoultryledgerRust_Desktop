//! House and flock mutations against a real SQLite database, checked against
//! the web server actions' behaviour.

use pl_domain::access::AuthContext;
use pl_domain::flock::{FlockCreateArgs, FlockDeleteArgs, FlockRestoreArgs, FlockUpdateArgs};
use pl_domain::house::{HouseArgs, HouseDeleteArgs};
use pl_domain::livestock::LivestockType;
use pl_domain::{DomainError, Mutation, Role};
use pl_store::apply::ApplyError;
use pl_store::{context, outbox, profile, views, Store};

const AT: &str = "2026-12-18T09:00:00.000Z";

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    (store, ctx)
}

fn house(id: &str, name: &str, capacity: i64) -> Mutation {
    Mutation::HouseCreate(HouseArgs {
        id: id.into(),
        name: name.into(),
        capacity,
        at: AT.into(),
    })
}

fn flock(id: &str, house_id: &str, name: &str, count: i64, arrival: &str) -> Mutation {
    Mutation::FlockCreate(FlockCreateArgs {
        id: id.into(),
        house_id: house_id.into(),
        batch_name: name.into(),
        kind: LivestockType::PoultryBroiler,
        breed_type: "Cobb 500".into(),
        initial_count: count,
        arrival_date: arrival.into(),
        at: AT.into(),
    })
}

fn message(e: ApplyError) -> String {
    match e {
        ApplyError::Domain(d) => d.to_string(),
        other => panic!("expected a domain error, got {other:?}"),
    }
}

fn pending(store: &Store, ctx: &AuthContext) -> i64 {
    outbox::counts(store.conn(), &ctx.farm_id).unwrap().pending
}

#[test]
fn local_profile_is_the_farm_owner_and_stable() {
    let (mut store, ctx) = setup();
    assert!(ctx.is_farm_owner);
    assert_eq!(ctx.role, Role::Owner);
    let again = profile::ensure(store.conn_mut()).unwrap();
    assert_eq!(again.farm_id, ctx.farm_id);
    assert_eq!(again.farm_name, "My farm");
}

#[test]
fn creating_a_house_lists_it_and_queues_it() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, house("h1", "House 1", 2000))
        .unwrap();
    let houses = views::houses(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(houses.len(), 1);
    assert_eq!(
        (houses[0].name.as_str(), houses[0].capacity),
        ("House 1", 2000)
    );
    assert_eq!(pending(&store, &ctx), 1);
}

#[test]
fn a_worker_with_house_edit_permission_still_cannot_manage_houses() {
    let (mut store, mut ctx) = setup();
    ctx.is_farm_owner = false;
    ctx.role = Role::Worker;
    ctx.membership_role = Some(Role::Worker);
    ctx.permissions.can_edit_houses = true;
    let err = store
        .run_mutation(&ctx, house("h1", "House 1", 10))
        .unwrap_err();
    assert_eq!(message(err), "Unauthorized");
    // Nothing applied, nothing queued.
    assert!(views::houses(store.conn(), &ctx.farm_id)
        .unwrap()
        .is_empty());
    assert_eq!(pending(&store, &ctx), 0);
}

#[test]
fn house_update_and_delete() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, house("h1", "House 1", 100))
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::HouseUpdate(HouseArgs {
                id: "h1".into(),
                name: "Pen A".into(),
                capacity: 150,
                at: AT.into(),
            }),
        )
        .unwrap();
    let h = &views::houses(store.conn(), &ctx.farm_id).unwrap()[0];
    assert_eq!((h.name.as_str(), h.capacity), ("Pen A", 150));

    let missing = Mutation::HouseUpdate(HouseArgs {
        id: "nope".into(),
        name: "x".into(),
        capacity: 1,
        at: AT.into(),
    });
    assert_eq!(
        message(store.run_mutation(&ctx, missing).unwrap_err()),
        "Failed to update house"
    );

    store
        .run_mutation(
            &ctx,
            Mutation::HouseDelete(HouseDeleteArgs { id: "h1".into() }),
        )
        .unwrap();
    assert!(views::houses(store.conn(), &ctx.farm_id)
        .unwrap()
        .is_empty());
}

#[test]
fn a_house_with_units_cannot_be_deleted() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, house("h1", "House 1", 100))
        .unwrap();
    store
        .run_mutation(&ctx, flock("b1", "h1", "Broilers", 50, "2026-12-01"))
        .unwrap();
    let err = store
        .run_mutation(
            &ctx,
            Mutation::HouseDelete(HouseDeleteArgs { id: "h1".into() }),
        )
        .unwrap_err();
    assert_eq!(message(err), "Failed to delete house");
    assert_eq!(views::houses(store.conn(), &ctx.farm_id).unwrap().len(), 1);
}

#[test]
fn negative_capacity_is_refused() {
    let (mut store, ctx) = setup();
    let err = store
        .run_mutation(&ctx, house("h1", "House 1", -1))
        .unwrap_err();
    assert!(
        matches!(err, ApplyError::Domain(DomainError::Invalid { ref field, .. }) if field == "capacity")
    );
}

#[test]
fn flocks_list_newest_arrival_first_with_labels() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, house("h1", "House 1", 5000))
        .unwrap();
    store
        .run_mutation(&ctx, flock("b1", "h1", "Older", 100, "2026-01-10"))
        .unwrap();
    store
        .run_mutation(&ctx, flock("b2", "h1", "Newer", 200, "2026-02-10"))
        .unwrap();
    let list = views::flocks(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(
        list.iter()
            .map(|f| f.batch_name.as_str())
            .collect::<Vec<_>>(),
        ["Newer", "Older"]
    );
    let f = &list[0];
    assert_eq!(f.type_label, "Poultry Broiler");
    assert_eq!(f.breed_type, "ross_308");
    assert_eq!(f.breed_label, "White Broiler (Cobb 500 / Ross 308)");
    assert_eq!(f.house_name.as_deref(), Some("House 1"));
    assert_eq!(f.arrival_date, "2026-02-10T00:00:00.000Z");
    assert_eq!(
        (f.current_count, f.alive, f.dead, f.start),
        (200, 200, 0, 200)
    );
    assert!(f.is_active);
    assert_eq!(f.recorded_by.as_ref().unwrap().full_name, "Local user");
}

#[test]
fn flock_create_rejects_an_unknown_house() {
    let (mut store, ctx) = setup();
    let err = store
        .run_mutation(&ctx, flock("b1", "missing", "Broilers", 10, "2026-12-01"))
        .unwrap_err();
    assert_eq!(message(err), "Failed to create batch");
}

#[test]
fn editing_the_starting_count_moves_the_current_count() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, house("h1", "House 1", 5000))
        .unwrap();
    store
        .run_mutation(&ctx, flock("b1", "h1", "Broilers", 1000, "2026-12-01"))
        .unwrap();
    store
        .conn()
        .execute(
            r#"UPDATE batches SET "currentCount" = 950 WHERE id = 'b1'"#,
            [],
        )
        .unwrap();
    let update = Mutation::FlockUpdate(FlockUpdateArgs {
        id: "b1".into(),
        house_id: "h1".into(),
        batch_name: "Broilers".into(),
        kind: LivestockType::PoultryBroiler,
        breed_type: "ross_308".into(),
        growth_target_override: String::new(),
        initial_count: 1100,
        arrival_date: "2026-12-01".into(),
        status: "completed".into(),
        at: AT.into(),
    });
    store.run_mutation(&ctx, update).unwrap();
    let f = &views::flocks(store.conn(), &ctx.farm_id).unwrap()[0];
    assert_eq!((f.initial_count, f.current_count, f.dead), (1100, 1050, 50));
    assert!(!f.is_active);
    assert_eq!(f.status_label, "Completed");

    let missing = Mutation::FlockUpdate(FlockUpdateArgs {
        id: "nope".into(),
        house_id: "h1".into(),
        batch_name: "x".into(),
        kind: LivestockType::Other,
        breed_type: String::new(),
        growth_target_override: String::new(),
        initial_count: 1,
        arrival_date: "2026-12-01".into(),
        status: "active".into(),
        at: AT.into(),
    });
    assert_eq!(
        message(store.run_mutation(&ctx, missing).unwrap_err()),
        "Batch not found"
    );
}

#[test]
fn delete_logs_the_row_and_restore_brings_it_back() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, house("h1", "House 1", 5000))
        .unwrap();
    store
        .run_mutation(&ctx, flock("b1", "h1", "Broilers", 10, "2026-12-01"))
        .unwrap();

    let short = Mutation::FlockDelete(FlockDeleteArgs {
        id: "b1".into(),
        reason: "oops".into(),
        delete_log_id: "d1".into(),
        at: AT.into(),
    });
    assert_eq!(
        message(store.run_mutation(&ctx, short).unwrap_err()),
        "A valid reason is required for deletion"
    );

    let del = Mutation::FlockDelete(FlockDeleteArgs {
        id: "b1".into(),
        reason: " entered twice ".into(),
        delete_log_id: "d1".into(),
        at: AT.into(),
    });
    store.run_mutation(&ctx, del).unwrap();
    assert!(views::flocks(store.conn(), &ctx.farm_id)
        .unwrap()
        .is_empty());

    let (table, data, reason): (String, String, String) = store
        .conn()
        .query_row(
            "SELECT table_name, deleted_data_csv, reason FROM delete_logs WHERE id = 'd1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(table, "livestock");
    assert_eq!(reason, "entered twice");
    let row: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(row["batchName"], "Broilers");
    assert_eq!(row["isDeleted"], false);

    store
        .run_mutation(
            &ctx,
            Mutation::FlockRestore(FlockRestoreArgs {
                id: "b1".into(),
                at: AT.into(),
            }),
        )
        .unwrap();
    assert_eq!(views::flocks(store.conn(), &ctx.farm_id).unwrap().len(), 1);
}

#[test]
fn replaying_the_outbox_rebuilds_identical_rows() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(&ctx, house("h1", "House 1", 5000))
        .unwrap();
    store
        .run_mutation(&ctx, flock("b1", "h1", "Broilers", 300, "2026-12-01"))
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::FlockDelete(FlockDeleteArgs {
                id: "b1".into(),
                reason: "a real reason".into(),
                delete_log_id: "d1".into(),
                at: AT.into(),
            }),
        )
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::FlockRestore(FlockRestoreArgs {
                id: "b1".into(),
                at: AT.into(),
            }),
        )
        .unwrap();

    // A second device with the same user and farm replays the queue in order.
    let mut other = Store::open_in_memory().unwrap();
    let (user, farm) = (ctx.user_id.clone(), ctx.farm_id.clone());
    other.conn().execute("INSERT INTO users (id, firstname, surname, role, created_at, updated_at) VALUES (?1, 'Local', 'user', 'OWNER', ?2, ?2)", [&user, AT]).unwrap();
    other.conn().execute(r#"INSERT INTO farms (id, name, capacity, "createdAt", "updatedAt", "userId") VALUES (?1, 'My farm', 0, ?2, ?2, ?3)"#, [&farm, AT, &user]).unwrap();
    for (_, m) in outbox::pending(store.conn(), &farm).unwrap() {
        other.run_mutation(&ctx, m).unwrap();
    }

    let dump = |s: &Store| -> Vec<String> {
        let mut stmt = s.conn().prepare(r#"SELECT json_array(id, "batchName", "currentCount", "arrivalDate", "createdAt", "updatedAt", is_deleted, deleted_at) FROM batches ORDER BY id"#).unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(dump(&store), dump(&other));
    let list = views::flocks(other.conn(), &farm).unwrap();
    assert_eq!(list[0].batch_name, "Broilers");
}

#[test]
fn data_and_queue_survive_a_restart() {
    let dir = std::env::temp_dir().join(format!("pl-store-restart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("restart.sqlite");
    let farm_id;
    {
        let mut store = Store::open(&path).unwrap();
        let p = profile::ensure(store.conn_mut()).unwrap();
        let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
        store
            .run_mutation(&ctx, house("h1", "House 1", 10))
            .unwrap();
        farm_id = ctx.farm_id;
    }
    let mut store = Store::open(&path).unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    assert_eq!(p.farm_id, farm_id);
    assert_eq!(views::houses(store.conn(), &farm_id).unwrap().len(), 1);
    assert_eq!(outbox::counts(store.conn(), &farm_id).unwrap().pending, 1);
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}
