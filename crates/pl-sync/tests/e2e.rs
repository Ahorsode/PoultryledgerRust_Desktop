//! Two computers and a real server: the web app's branch running locally on a
//! throwaway database. Skipped unless these are set (README, "End to end"):
//!
//! - `PL_E2E_URL`: the local web app, e.g. `http://127.0.0.1:3105`
//! - `PL_E2E_FARM`: a JSON file with `owner`, `worker`, `farm` and `house`
//! - `PL_E2E_PSQL`, `PL_E2E_DB`: psql and the database, for what "the web" does

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use pl_domain::flock::FlockCreateArgs;
use pl_domain::house::{HouseArgs, HouseDeleteArgs};
use pl_domain::livestock::LivestockType;
use pl_domain::money::Quantity;
use pl_domain::weight::WeightLogArgs;
use pl_domain::{new_id, time, Mutation};
use pl_store::profile::{self, Account};
use pl_store::{context, outbox, sync, Store};
use pl_sync::engine::{Closed, Database};
use pl_sync::{cycle, HttpServer, Server, Session};
use serde_json::Value;

const PASSWORD: &str = "Hens-and-eggs-42";

struct Farm {
    url: String,
    data: Value,
}

impl Farm {
    fn get(&self, key: &str) -> &str {
        self.data[key].as_str().unwrap()
    }
    fn server(&self) -> HttpServer {
        HttpServer::new(&self.url)
    }
    /// Something done on the web.
    fn sql(&self, sql: &str) -> String {
        let out = std::process::Command::new(std::env::var("PL_E2E_PSQL").unwrap())
            .args([
                &std::env::var("PL_E2E_DB").unwrap(),
                "-At",
                "-v",
                "ON_ERROR_STOP=1",
                "-c",
                sql,
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }
}

fn farm() -> Option<Farm> {
    let url = std::env::var("PL_E2E_URL").ok()?;
    let file = std::env::var("PL_E2E_FARM").unwrap();
    let data = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    Some(Farm { url, data })
}

struct Computer {
    name: String,
    file: PathBuf,
    store: Mutex<Store>,
    server: HttpServer,
    session: Session,
    user_id: String,
    farm_id: String,
}

impl Database for Computer {
    fn with<T>(&self, step: impl FnOnce(&mut Store) -> T) -> Result<T, Closed> {
        Ok(step(&mut self.store.lock().unwrap()))
    }
}

impl Computer {
    fn sign_in(farm: &Farm, who: &str) -> Self {
        let server = farm.server();
        let name = format!("PC-{}", new_id());
        let answer = server
            .login(farm.get(who), PASSWORD, &name, "Test")
            .unwrap();
        let access = &answer.farms[0];
        let file = std::env::temp_dir().join(format!("pl-e2e-{name}.sqlite"));
        let mut store = Store::open(&file).unwrap();
        profile::adopt(
            store.conn_mut(),
            &Account {
                user_id: answer.user.id.clone(),
                first_name: answer.user.firstname.clone(),
                farm_id: access.id.clone(),
                farm_name: access.name.clone(),
                owner_id: access.is_owner.then(|| answer.user.id.clone()),
                role: access.role.clone(),
                ..Account::default()
            },
        )
        .unwrap();
        store.track_changes().unwrap();
        Self {
            name,
            file,
            store: Mutex::new(store),
            session: Session::start(&answer.tokens, Box::new(|_| Ok(()))).unwrap(),
            server,
            user_id: answer.user.id,
            farm_id: access.id.clone(),
        }
    }

    /// Closed and started again: only what is on disk is left.
    fn restart(&mut self) {
        *self.store.lock().unwrap() = Store::open_in_memory().unwrap();
        let mut store = Store::open(&self.file).unwrap();
        store.track_changes().unwrap();
        *self.store.lock().unwrap() = store;
        let token = self.session.refresh_token().to_owned();
        self.session = Session::resume(token, Box::new(|_| Ok(())));
    }

    fn act(&self, m: Mutation) {
        let mut store = self.store.lock().unwrap();
        let ctx = context::load(store.conn(), &self.user_id, &self.farm_id).unwrap();
        store.run_mutation(&ctx, m).unwrap();
    }

    fn try_sync(&mut self) -> Option<String> {
        let mut session = Session::resume(String::new(), Box::new(|_| Ok(())));
        std::mem::swap(&mut session, &mut self.session);
        let report = cycle(self, &self.server, &mut session, &self.farm_id);
        self.session = session;
        report.error.map(|e| e.to_string())
    }

    fn sync(&mut self) {
        assert_eq!(self.try_sync(), None);
    }

    fn waiting(&self) -> (i64, i64) {
        let store = self.store.lock().unwrap();
        let c = outbox::counts(store.conn(), &self.farm_id).unwrap();
        (c.pending, c.rejected)
    }

    fn records(&self) -> BTreeMap<String, Value> {
        let store = self.store.lock().unwrap();
        let mut out = BTreeMap::new();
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
            for (id, row) in rows.map(Result::unwrap) {
                out.insert(format!("{table}/{id}"), serde_json::from_str(&row).unwrap());
            }
        }
        out
    }

    fn count(&self, table: &str) -> usize {
        let start = format!("{table}/");
        self.records()
            .keys()
            .filter(|k| k.starts_with(&start))
            .count()
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        if let Ok(mut store) = self.store.lock() {
            *store = Store::open_in_memory().unwrap();
        }
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", self.file.display()));
        }
    }
}

fn house(id: &str, name: &str) -> Mutation {
    Mutation::HouseCreate(HouseArgs {
        id: id.into(),
        name: name.into(),
        capacity: 500,
        at: time::now(),
    })
}

fn flock(id: &str, house_id: &str) -> Mutation {
    Mutation::FlockCreate(FlockCreateArgs {
        id: id.into(),
        house_id: house_id.into(),
        batch_name: "Made offline".into(),
        kind: LivestockType::PoultryBroiler,
        breed_type: "ross_308".into(),
        initial_count: 200,
        arrival_date: "2026-12-10".into(),
        at: time::now(),
    })
}

#[test]
fn two_computers_and_the_web_agree() {
    let Some(farm) = farm() else { return };
    let mut a = Computer::sign_in(&farm, "owner");
    a.sync();
    // The first load takes more than one page.
    assert_eq!(a.count("customers"), 1500);
    let mut b = Computer::sign_in(&farm, "owner");
    b.sync();
    assert_eq!(a.records(), b.records());

    // Made without internet, then the app is closed and opened again.
    let (h, f) = (new_id(), new_id());
    a.act(house(&h, "Built offline"));
    a.act(flock(&f, &h));
    a.restart();
    assert_eq!(a.waiting(), (2, 0));
    assert!(a.records().contains_key(&format!("batches/{f}")));
    a.sync();
    assert_eq!(a.waiting(), (0, 0));
    b.sync();
    assert!(b.records().contains_key(&format!("batches/{f}")));
    assert_eq!(
        farm.sql(&format!(
            "SELECT \"batchName\", \"currentCount\" FROM batches WHERE id = '{f}'"
        )),
        "Made offline|200"
    );

    // The answer to a push is lost: the app is killed before it is written down.
    let twice = new_id();
    a.act(house(&twice, "Sent twice"));
    let batch = sync::next_batch(a.store.lock().unwrap().conn(), &a.farm_id, 10).unwrap();
    let farm_id = a.farm_id.clone();
    let server = farm.server();
    a.session
        .call(&server, |token| server.push(token, &farm_id, &batch))
        .unwrap();
    a.restart();
    assert_eq!(a.waiting(), (1, 0));
    a.sync();
    assert_eq!(a.waiting(), (0, 0));
    assert_eq!(
        farm.sql(&format!(
            "SELECT count(*) FROM houses WHERE name = 'Sent twice' AND \"farmId\" = '{farm_id}'"
        )),
        "1"
    );

    // Changed on the web: here after the next sync.
    farm.sql(&format!(
        "UPDATE batches SET \"batchName\" = 'Renamed on the web' WHERE id = '{f}'"
    ));
    a.sync();
    assert_eq!(
        a.records()[&format!("batches/{f}")]["batchName"],
        "Renamed on the web"
    );

    b.sync();

    // Deleted on the web while a flock is put into it here.
    farm.sql(&format!("DELETE FROM houses WHERE id = '{twice}'"));
    let orphan = new_id();
    a.act(flock(&orphan, &twice));
    b.act(Mutation::HouseDelete(HouseDeleteArgs { id: twice.clone() }));
    a.sync();
    b.sync();
    assert_eq!((a.waiting(), b.waiting()), ((0, 1), (0, 1)));
    let issues = sync::issues(a.store.lock().unwrap().conn(), &a.farm_id).unwrap();
    assert_eq!(issues[0].reason, "The house was deleted on another device");
    assert!(!a.records().contains_key(&format!("batches/{orphan}")));

    a.sync();
    b.sync();
    assert_eq!(a.records(), b.records());
}

#[test]
fn a_change_the_server_does_not_know_waits_without_stopping_the_rest_from_arriving() {
    let Some(farm) = farm() else { return };
    let mut a = Computer::sign_in(&farm, "owner");
    a.sync();
    let flock_id = farm.sql(&format!(
        "SELECT id FROM batches WHERE \"batchName\" = 'Web layers' AND \"farmId\" = '{}'",
        a.farm_id
    ));
    let weighed = new_id();
    a.act(Mutation::WeightLog(WeightLogArgs {
        id: weighed.clone(),
        batch_id: flock_id,
        average_weight: Quantity::from_db_text("1.5").unwrap(),
        log_date: "2026-12-22".into(),
        at: time::now(),
    }));
    let customer = farm.sql(&format!("UPDATE customers SET phone = '0240000000' WHERE id = (SELECT id FROM customers WHERE \"farmId\" = '{}' LIMIT 1) RETURNING id", a.farm_id));
    let customer = customer.lines().next().unwrap();
    a.sync();
    assert_eq!(a.waiting(), (1, 0));
    let records = a.records();
    assert!(records.contains_key(&format!("weight_records/{weighed}")));
    assert_eq!(
        records[&format!("customers/{customer}")]["phone"],
        "0240000000"
    );
    let state = sync::state(a.store.lock().unwrap().conn(), &a.farm_id).unwrap();
    assert_eq!(state.blocked_by.as_deref(), Some("weight.log"));
}

#[test]
fn staff_get_only_what_they_may_see_and_do() {
    let Some(farm) = farm() else { return };
    let mut kofi = Computer::sign_in(&farm, "worker");
    kofi.sync();
    for hidden in [
        "expenses",
        "financial_transactions",
        "customers",
        "orders",
        "audit_logs",
    ] {
        assert_eq!(kofi.count(hidden), 0, "{hidden}");
    }
    assert!(kofi.count("batches") > 0);
    let layers = kofi
        .records()
        .into_values()
        .find(|r| r["batchName"] == "Web layers")
        .unwrap();
    assert_eq!(layers["initialCostActual"], Value::Null);

    // The app refuses it too; this is someone who got around the app.
    let farm_id = kofi.farm_id.clone();
    let server = farm.server();
    let sneaky = [sync::Outgoing {
        mutation_id: new_id(),
        name: "house.create".into(),
        args: serde_json::json!({ "id": new_id(), "name": "Mine", "capacity": 1 }),
        client_created_at: time::now(),
    }];
    let answer = kofi
        .session
        .call(&server, |t| server.push(t, &farm_id, &sneaky))
        .unwrap();
    assert!(
        matches!(&answer.results[0].outcome, sync::Outcome::Rejected { error } if error.code == "FORBIDDEN")
    );
}

#[test]
fn a_switched_off_computer_stops_and_a_closed_app_signs_on_again() {
    let Some(farm) = farm() else { return };
    let mut a = Computer::sign_in(&farm, "owner");
    a.sync();
    // Days later: the short token is long gone, the kept one still works.
    a.restart();
    a.sync();
    farm.sql(&format!(
        "UPDATE device_registrations SET \"isActive\" = false WHERE hardware_id = '{}'",
        a.name.to_uppercase()
    ));
    a.act(house(&new_id(), "Not sent"));
    let error = a.try_sync().unwrap();
    assert!(error.contains("switched off"), "{error}");
    assert_eq!(a.waiting(), (1, 0));
}

#[test]
fn without_a_server_everything_waits() {
    let Some(farm) = farm() else { return };
    let mut a = Computer::sign_in(&farm, "owner");
    a.sync();
    a.server = HttpServer::new("http://127.0.0.1:9");
    let h = new_id();
    a.act(house(&h, "Later"));
    assert!(a.try_sync().unwrap().contains("could not be reached"));
    assert!(a.records().contains_key(&format!("houses/{h}")));
    a.server = farm.server();
    a.sync();
    assert_eq!(a.waiting(), (0, 0));
}
