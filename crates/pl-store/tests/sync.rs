//! The sync engine's store against a stand-in server: another `Store` that
//! applies what it is sent and keeps a change log, as the web app does.

use std::collections::{BTreeMap, HashMap};

use pl_domain::flock::{FlockCreateArgs, FlockDeleteArgs, FlockRestoreArgs, FlockUpdateArgs};
use pl_domain::house::{HouseArgs, HouseDeleteArgs};
use pl_domain::livestock::LivestockType;
use pl_domain::mortality::{HealthEventArgs, HealthEventType, IsolationDeathArgs};
use pl_domain::Mutation;
use pl_store::profile::{self, Account};
use pl_store::sync::{self, Change, Outcome, PulledPage, Rejection};
use pl_store::{context, outbox, Store};
use serde_json::{json, Map, Value};

const AT: &str = "2026-12-22T09:00:00.000Z";
const FARM: &str = "farm";

type Rows = BTreeMap<(String, String), Map<String, Value>>;

/// Every synced row, by table and id.
fn dump(store: &Store) -> Rows {
    let mut out = Rows::new();
    for (table, columns) in sync::synced_columns(store.conn()).unwrap() {
        let pairs: Vec<_> = columns.iter().map(|c| format!("'{c}', \"{c}\"")).collect();
        let sql = format!(
            "SELECT id, json_object({}) FROM \"{table}\"",
            pairs.join(", ")
        );
        let mut stmt = store.conn().prepare(&sql).unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .unwrap();
        for row in rows {
            let (id, json) = row.unwrap();
            out.insert((table.to_owned(), id), serde_json::from_str(&json).unwrap());
        }
    }
    out
}

struct Server {
    store: Store,
    seen: Rows,
    /// (device, change): None is for everyone, Some only for that device.
    log: Vec<(Option<usize>, Change)>,
    handled: HashMap<String, Outcome>,
}

impl Server {
    fn new() -> Self {
        let mut server = Self {
            store: account_store(false),
            seen: Rows::new(),
            log: Vec::new(),
            handled: HashMap::new(),
        };
        server.note_changes();
        server
    }

    fn note_changes(&mut self) {
        let now = dump(&self.store);
        for ((table, id), row) in &now {
            if self.seen.get(&(table.clone(), id.clone())) != Some(row) {
                self.log.push((
                    None,
                    Change::Upsert {
                        table: table.clone(),
                        row: row.clone(),
                    },
                ));
            }
        }
        for (table, id) in self.seen.keys().filter(|k| !now.contains_key(*k)) {
            self.log.push((
                None,
                Change::Delete {
                    table: table.clone(),
                    id: id.clone(),
                },
            ));
        }
        self.seen = now;
    }

    fn run(&mut self, m: Mutation) -> Result<(), String> {
        let ctx = context::load(self.store.conn(), "ama", FARM).unwrap();
        let result = self.store.run_mutation(&ctx, m).map_err(|e| e.to_string());
        self.note_changes();
        result.map(|_| ())
    }

    fn push(&mut self, device: usize, batch: &[sync::Outgoing]) -> Vec<(String, Outcome)> {
        batch
            .iter()
            .map(|m| {
                if !self.handled.contains_key(&m.mutation_id) {
                    let mutation = Mutation::from_outbox(&m.name, &m.args.to_string()).unwrap();
                    let outcome = match self.run(mutation) {
                        Ok(()) => Outcome::Applied,
                        Err(message) => Outcome::Rejected {
                            error: Rejection {
                                code: "INVALID".into(),
                                message,
                            },
                        },
                    };
                    let row = match serde_json::to_value(&outcome).unwrap() {
                        Value::Object(mut row) => {
                            row.insert("id".into(), json!(m.mutation_id));
                            row
                        }
                        _ => unreachable!(),
                    };
                    self.log.push((
                        Some(device),
                        Change::Upsert {
                            table: "sync_mutations".into(),
                            row,
                        },
                    ));
                    self.handled.insert(m.mutation_id.clone(), outcome);
                }
                (m.mutation_id.clone(), self.handled[&m.mutation_id].clone())
            })
            .collect()
    }

    fn pull(&self, device: usize, cursor: Option<String>, limit: usize) -> PulledPage {
        let from: usize = cursor.map_or(0, |c| c.parse().unwrap());
        let to = (from + limit).min(self.log.len());
        PulledPage {
            changes: self.log[from..to]
                .iter()
                .filter(|(only, _)| only.is_none_or(|d| d == device))
                .map(|(_, c)| c.clone())
                .collect(),
            next_cursor: to.to_string(),
            has_more: to < self.log.len(),
            reset: false,
        }
    }
}

fn account_store(track: bool) -> Store {
    let mut store = Store::open_in_memory().unwrap();
    profile::adopt(
        store.conn_mut(),
        &Account {
            user_id: "ama".into(),
            first_name: Some("Ama".into()),
            farm_id: FARM.into(),
            farm_name: "Ama's farm".into(),
            owner_id: Some("ama".into()),
            role: "OWNER".into(),
            ..Account::default()
        },
    )
    .unwrap();
    // The same start on every side.
    store
        .conn()
        .execute_batch(&format!(
            r#"UPDATE users SET created_at = '{AT}', updated_at = '{AT}';
               UPDATE farms SET "createdAt" = '{AT}', "updatedAt" = '{AT}';"#
        ))
        .unwrap();
    if track {
        store.track_changes().unwrap();
    }
    store
}

fn act(store: &mut Store, m: Mutation) -> bool {
    let ctx = context::load(store.conn(), "ama", FARM).unwrap();
    store.run_mutation(&ctx, m).is_ok()
}

fn pull(store: &mut Store, server: &Server, device: usize, limit: usize) {
    loop {
        let cursor = sync::next_cursor(store.conn(), FARM).unwrap();
        let page = server.pull(device, cursor, limit);
        sync::stage(store.conn_mut(), FARM, &page).unwrap();
        if !page.has_more {
            break;
        }
    }
    store.rebase(FARM).unwrap();
}

fn full_sync(store: &mut Store, server: &mut Server, device: usize) {
    loop {
        let batch = sync::next_batch(store.conn(), FARM, 5).unwrap();
        if batch.is_empty() {
            break;
        }
        let answers = server.push(device, &batch);
        sync::record_outcomes(store.conn_mut(), &answers).unwrap();
    }
    pull(store, server, device, 7);
}

fn house(id: &str, name: &str) -> HouseArgs {
    HouseArgs {
        id: id.into(),
        name: name.into(),
        capacity: 500,
        at: AT.into(),
    }
}
fn flock(id: &str, house: &str) -> Mutation {
    Mutation::FlockCreate(FlockCreateArgs {
        id: id.into(),
        house_id: house.into(),
        batch_name: format!("Flock {id}"),
        kind: LivestockType::PoultryLayer,
        breed_type: "isa_brown".into(),
        initial_count: 100,
        arrival_date: "2026-12-01".into(),
        at: AT.into(),
    })
}
fn deaths(id: &str, flock: &str, count: i64, kind: HealthEventType) -> Mutation {
    Mutation::HealthEventLog(HealthEventArgs {
        id: id.into(),
        batch_id: flock.into(),
        kind,
        count,
        isolation_room_id: None,
        category: "Unknown".into(),
        sub_category: "Unknown cause yet".into(),
        reason: String::new(),
        log_date: None,
        at: AT.into(),
    })
}
fn head_count(store: &Store, id: &str) -> i64 {
    dump(store)[&("batches".to_owned(), id.to_owned())]["currentCount"]
        .as_i64()
        .unwrap()
}
fn waiting(store: &Store) -> (i64, i64, i64) {
    let c = outbox::counts(store.conn(), FARM).unwrap();
    let all = store
        .conn()
        .query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))
        .unwrap();
    (c.pending, c.rejected, all)
}

#[test]
fn a_new_computer_loads_the_farm() {
    let mut server = Server::new();
    server
        .run(Mutation::HouseCreate(house("h1", "House 1")))
        .unwrap();
    server.run(flock("f1", "h1")).unwrap();
    let mut here = account_store(true);
    assert_eq!(sync::state(here.conn(), FARM).unwrap().cursor, None);
    full_sync(&mut here, &mut server, 0);
    assert_eq!(dump(&here), dump(&server.store));
    assert!(sync::state(here.conn(), FARM).unwrap().cursor.is_some());
    // Rows from the server are not changes of ours.
    assert_eq!(waiting(&here), (0, 0, 0));
}

#[test]
fn a_cut_off_load_shows_nothing_and_goes_on_where_it_stopped() {
    let mut server = Server::new();
    for i in 0..10 {
        server
            .run(Mutation::HouseCreate(house(&format!("h{i}"), "H")))
            .unwrap();
    }
    let mut here = account_store(true);
    let first = server.pull(0, None, 4);
    sync::stage(here.conn_mut(), FARM, &first).unwrap();
    // Even if something asks for it now.
    here.rebase(FARM).unwrap();
    let state = sync::state(here.conn(), FARM).unwrap();
    assert_eq!((state.cursor, state.loading), (None, 4));
    assert!(!dump(&here).keys().any(|(t, _)| t == "houses"));
    assert_eq!(
        sync::next_cursor(here.conn(), FARM).unwrap().as_deref(),
        Some("4")
    );
    pull(&mut here, &server, 0, 4);
    assert_eq!(dump(&here), dump(&server.store));
}

#[test]
fn unsent_changes_stay_on_top_of_what_others_did() {
    let mut server = Server::new();
    server
        .run(Mutation::HouseCreate(house("h1", "House 1")))
        .unwrap();
    server.run(flock("f1", "h1")).unwrap();
    let mut here = account_store(true);
    full_sync(&mut here, &mut server, 0);

    assert!(act(&mut here, deaths("d1", "f1", 3, HealthEventType::Dead)));
    assert!(act(&mut here, flock("f2", "h1")));
    server
        .run(deaths("d2", "f1", 5, HealthEventType::Dead))
        .unwrap();
    // Pulled before ours is sent: both count, once, however often we pull.
    for _ in 0..3 {
        pull(&mut here, &server, 0, 100);
        assert_eq!(head_count(&here, "f1"), 92);
        assert_eq!(waiting(&here).0, 2);
    }
    full_sync(&mut here, &mut server, 0);
    assert_eq!(head_count(&here, "f1"), 92);
    assert_eq!(dump(&here), dump(&server.store));
    assert_eq!(waiting(&here), (0, 0, 0));
}

#[test]
fn an_accepted_change_does_not_flicker_before_the_server_shows_it() {
    let mut server = Server::new();
    let mut here = account_store(true);
    full_sync(&mut here, &mut server, 0);
    act(&mut here, Mutation::HouseCreate(house("h1", "House 1")));
    let old = server.log.len();
    let batch = sync::next_batch(here.conn(), FARM, 10).unwrap();
    let answers = server.push(0, &batch);
    sync::record_outcomes(here.conn_mut(), &answers).unwrap();
    // The server cannot show it yet, but sends something else.
    let mut page = server.pull(0, Some(old.to_string()), 0);
    page.changes = vec![Change::Upsert {
        table: "customers".into(),
        row: serde_json::from_value(json!({
            "id": "c1", "farmId": FARM, "name": "Kofi", "createdAt": AT, "updatedAt": AT, "balanceOwed": "12.5",
            "columnFromTheFuture": 1
        }))
        .unwrap(),
    }];
    page.has_more = false;
    sync::stage(here.conn_mut(), FARM, &page).unwrap();
    here.rebase(FARM).unwrap();
    assert!(dump(&here).contains_key(&("houses".into(), "h1".into())));
    assert_eq!(waiting(&here), (0, 0, 1));
    pull(&mut here, &server, 0, 100);
    assert!(dump(&here).contains_key(&("houses".into(), "h1".into())));
    assert_eq!(waiting(&here), (0, 0, 0));
}

#[test]
fn a_refused_change_is_undone_and_listed() {
    let mut server = Server::new();
    server
        .run(Mutation::HouseCreate(house("h1", "House 1")))
        .unwrap();
    let mut here = account_store(true);
    full_sync(&mut here, &mut server, 0);
    // Deleted on the web while a flock is put in it here.
    server
        .run(Mutation::HouseDelete(HouseDeleteArgs { id: "h1".into() }))
        .unwrap();
    assert!(act(&mut here, flock("f1", "h1")));
    assert!(act(
        &mut here,
        Mutation::HouseCreate(house("h2", "House 2"))
    ));
    full_sync(&mut here, &mut server, 0);
    assert_eq!(dump(&here), dump(&server.store));
    assert!(dump(&here).contains_key(&("houses".into(), "h2".into())));
    let issues = sync::issues(here.conn(), FARM).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].name, "flock.create");
    assert!(!issues[0].reason.is_empty());
    sync::dismiss_issue(here.conn(), &issues[0].mutation_id).unwrap();
    assert_eq!(waiting(&here), (0, 0, 0));
}

#[test]
fn a_row_keeps_its_place_when_the_server_sends_it_again() {
    let mut server = Server::new();
    for i in 0..4 {
        server
            .run(Mutation::HouseCreate(house(&format!("h{i}"), "H")))
            .unwrap();
    }
    let mut here = account_store(true);
    full_sync(&mut here, &mut server, 0);
    server
        .run(Mutation::HouseUpdate(house("h1", "Changed")))
        .unwrap();
    full_sync(&mut here, &mut server, 0);
    let order: Vec<String> = here
        .conn()
        .prepare("SELECT id FROM houses ORDER BY rowid")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(order, ["h0", "h1", "h2", "h3"]);
    assert_eq!(dump(&here), dump(&server.store));
}

#[test]
fn a_reset_drops_what_the_person_may_no_longer_see() {
    let mut server = Server::new();
    server
        .run(Mutation::HouseCreate(house("h1", "House 1")))
        .unwrap();
    server.run(flock("f1", "h1")).unwrap();
    let mut here = account_store(true);
    full_sync(&mut here, &mut server, 0);
    act(&mut here, Mutation::HouseCreate(house("h2", "Mine")));
    let mut page = server.pull(0, None, 1000);
    page.changes
        .retain(|c| !matches!(c, Change::Upsert { table, .. } if table == "batches"));
    page.reset = true;
    sync::stage(here.conn_mut(), FARM, &page).unwrap();
    here.rebase(FARM).unwrap();
    let tables: Vec<_> = dump(&here).into_keys().collect();
    assert!(!tables.iter().any(|(t, _)| t == "batches"));
    assert!(tables.contains(&("houses".into(), "h1".into())));
    assert!(tables.contains(&("houses".into(), "h2".into())));
    assert_eq!(waiting(&here).0, 1);
}

#[test]
fn a_record_may_point_to_one_the_person_cannot_see() {
    let mut here = account_store(true);
    let page: PulledPage = serde_json::from_value(json!({
        "changes": [
            { "table": "inventory", "op": "upsert", "row": { "id": "i1", "farmId": FARM, "itemName": "Mash", "stockLevel": "5.5",
              "unit": "bags", "userId": "ama", "createdAt": AT, "updatedAt": AT, "supplierId": "hidden", "is_deleted": false } },
            { "table": "from_a_newer_server", "op": "upsert", "row": { "id": "x" } },
            { "table": "from_a_newer_server", "op": "delete", "id": "y" }
        ],
        "nextCursor": "1.5.9.abc", "hasMore": false, "reset": false
    }))
    .unwrap();
    sync::stage(here.conn_mut(), FARM, &page).unwrap();
    assert!(here.rebase(FARM).unwrap());
    let row = dump(&here)[&("inventory".to_owned(), "i1".to_owned())].clone();
    assert_eq!(
        (&row["supplierId"], &row["is_deleted"]),
        (&json!("hidden"), &json!(0))
    );
    // The rules between records still hold for what is done here.
    let on: i64 = here
        .conn()
        .pragma_query_value(None, "foreign_keys", |r| r.get(0))
        .unwrap();
    assert_eq!(on, 1);
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % sides
    }
}

fn random_change(dice: &mut Dice, n: usize) -> Mutation {
    let h = format!("h{}", dice.roll(6));
    let f = format!("f{}", dice.roll(8));
    match dice.roll(11) {
        0 | 1 => Mutation::HouseCreate(house(&h, &format!("House {n}"))),
        2 => Mutation::HouseUpdate(house(&h, &format!("Renamed {n}"))),
        3 => Mutation::HouseDelete(HouseDeleteArgs { id: h }),
        4 | 5 => flock(&f, &h),
        6 => Mutation::FlockUpdate(FlockUpdateArgs {
            id: f,
            house_id: h,
            batch_name: format!("Changed {n}"),
            kind: LivestockType::PoultryLayer,
            breed_type: "isa_brown".into(),
            growth_target_override: String::new(),
            initial_count: 90 + dice.roll(20) as i64,
            arrival_date: "2026-12-01".into(),
            status: "active".into(),
            at: AT.into(),
        }),
        7 => Mutation::FlockDelete(FlockDeleteArgs {
            id: f,
            reason: "Sold them all".into(),
            delete_log_id: format!("log{n}"),
            at: AT.into(),
        }),
        8 => Mutation::FlockRestore(FlockRestoreArgs {
            id: f,
            at: AT.into(),
        }),
        9 => deaths(
            &format!("d{n}"),
            &f,
            1 + dice.roll(4) as i64,
            if dice.roll(2) == 0 {
                HealthEventType::Dead
            } else {
                HealthEventType::Sick
            },
        ),
        _ => Mutation::IsolationDeath(IsolationDeathArgs {
            id: format!("q{n}"),
            batch_id: f,
            count: 1,
            category: None,
            sub_category: None,
            reason: None,
            log_date: None,
            at: AT.into(),
        }),
    }
}

/// Two computers and the web change the same few records in any order, with
/// answers lost and pulls cut off. Everyone ends up with the same farm.
#[test]
fn everyone_ends_up_with_the_same_farm() {
    for seed in 0..15 {
        let mut dice = Dice(seed * 7919 + 1);
        let mut server = Server::new();
        let mut computers = [account_store(true), account_store(true)];
        for n in 0..120 {
            let who = dice.roll(2) as usize;
            let here = &mut computers[who];
            match dice.roll(12) {
                0..=6 => {
                    act(here, random_change(&mut dice, n));
                }
                7 => {
                    let _ = server.run(random_change(&mut dice, n));
                }
                8 => {
                    let batch = sync::next_batch(here.conn(), FARM, 3).unwrap();
                    let answers = server.push(who, &batch);
                    // Now and then the answer never arrives.
                    if dice.roll(3) > 0 {
                        sync::record_outcomes(here.conn_mut(), &answers).unwrap();
                    }
                }
                9 => {
                    let cursor = sync::next_cursor(here.conn(), FARM).unwrap();
                    let page = server.pull(who, cursor, 1 + dice.roll(5) as usize);
                    sync::stage(here.conn_mut(), FARM, &page).unwrap();
                    here.rebase(FARM).unwrap();
                }
                10 => pull(here, &server, who, 4),
                _ => full_sync(here, &mut server, who),
            }
        }
        // The first round may be behind what the second one sends.
        for _ in 0..2 {
            for (who, here) in computers.iter_mut().enumerate() {
                full_sync(here, &mut server, who);
            }
        }
        let truth = dump(&server.store);
        assert!(truth.len() > 5);
        for here in &computers {
            assert_eq!(dump(here), truth, "seed {seed}");
            let (pending, rejected, all) = waiting(here);
            assert_eq!((pending, all), (0, rejected), "seed {seed}");
        }
    }
}
