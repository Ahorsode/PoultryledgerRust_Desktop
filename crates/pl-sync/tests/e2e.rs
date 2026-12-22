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
    // As if this app were newer than the website.
    a.act(house(&new_id(), "For later"));
    a.store
        .lock()
        .unwrap()
        .conn()
        .execute("UPDATE outbox SET name = 'house.paint'", [])
        .unwrap();
    let customer = farm.sql(&format!("UPDATE customers SET phone = '0240000000' WHERE id = (SELECT id FROM customers WHERE \"farmId\" = '{}' LIMIT 1) RETURNING id", a.farm_id));
    let customer = customer.lines().next().unwrap();
    a.sync();
    assert_eq!(a.waiting(), (1, 0));
    let records = a.records();
    assert_eq!(
        records[&format!("customers/{customer}")]["phone"],
        "0240000000"
    );
    let state = sync::state(a.store.lock().unwrap().conn(), &a.farm_id).unwrap();
    assert_eq!(state.blocked_by.as_deref(), Some("house.paint"));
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

/// Every kind of change there is, as the outbox holds it, on a farm of its own making.
fn every_kind(flock_at_least: &str) -> Vec<(&'static str, Value)> {
    use serde_json::json;
    let ids: std::collections::HashMap<&str, String> = [
        "house", "house2", "layers", "broilers", "gone", "room", "supplier", "customer", "feed",
        "maize", "extra", "recipe", "ing1", "ing2", "fed1", "fed2", "eggs1", "eggs2", "category",
        "eggstock", "vaccine", "vaccine2", "shot", "pill", "dropped", "expense", "sale1", "sale2",
        "sale3", "item1", "item2", "item3", "money1", "money2",
    ]
    .into_iter()
    .map(|k| (k, new_id()))
    .collect();
    let id = |k: &str| ids[k].clone();
    // Yesterday: the records must keep that date, not the day they are sent.
    let at = flock_at_least;
    let day = &at[..10];
    let eggs = |n: i64, bad: i64| json!({ "eggsCollected": n, "unusableCount": bad, "qualityGrade": null, "isSorted": false, "smallCount": 0, "mediumCount": 0, "largeCount": 0, "logDate": day });
    let with = |mut base: Value, more: Value| {
        base.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        base
    };
    let flock = |key: &str, kind: &str, count: i64| json!({ "id": id(key), "houseId": id("house"), "batchName": format!("Flock {key}"), "type": kind, "breedType": "isa_brown", "initialCount": count, "arrivalDate": "2026-11-01", "at": at });
    let item = |key: &str, name: &str, stock: &str, more: Value| {
        with(
            json!({ "id": id(key), "itemName": name, "stockLevel": stock, "unit": "bags", "category": "FEED", "at": at }),
            more,
        )
    };
    let line = |key: &str, more: Value| {
        with(
            json!({ "id": id(key), "description": "", "inventoryId": null, "livestockId": null, "eggAllocationMode": null, "eggBatchId": null, "eggQuantityUnit": "crate", "lineDiscountAmount": "0", "lineDiscountType": "flat" }),
            more,
        )
    };
    let order = |key: &str, more: Value| {
        with(
            json!({ "id": id(key), "auditId": new_id(), "customerId": null, "discountAmount": "0", "totalCashReceived": null, "orderDate": null, "paymentMethod": "CASH", "paymentReference": null, "paymentAccountName": null, "completeNow": null, "currency": "GHS", "at": at }),
            more,
        )
    };
    let entry = |key: &str, more: Value| {
        with(
            json!({ "id": id(key), "type": "REVENUE", "category": "Manure sales", "amount": "100", "paymentStatus": "UNPAID", "paymentMethod": "CASH", "referenceNum": null, "transactionDate": null, "description": "Manure", "allocationMode": null, "allocations": [], "currency": "GHS", "auditId": new_id(), "at": at }),
            more,
        )
    };

    vec![
        (
            "house.create",
            json!({ "id": id("house"), "name": "North", "capacity": 900, "at": at }),
        ),
        (
            "house.create",
            json!({ "id": id("house2"), "name": "Spare", "capacity": 10, "at": at }),
        ),
        (
            "house.update",
            json!({ "id": id("house"), "name": "North house", "capacity": 950, "at": at }),
        ),
        ("house.delete", json!({ "id": id("house2") })),
        ("flock.create", flock("layers", "POULTRY_LAYER", 300)),
        ("flock.create", flock("broilers", "POULTRY_BROILER", 400)),
        ("flock.create", flock("gone", "POULTRY_BROILER", 5)),
        (
            "flock.update",
            with(
                flock("broilers", "POULTRY_BROILER", 410),
                json!({ "batchName": "Broilers A", "status": "active", "growthTargetOverride": "" }),
            ),
        ),
        (
            "flock.delete",
            json!({ "id": id("gone"), "reason": "Entered twice", "deleteLogId": new_id(), "at": at }),
        ),
        ("flock.restore", json!({ "id": id("gone"), "at": at })),
        (
            "isolation_room.create",
            json!({ "id": id("room"), "name": "Sick bay", "capacity": 20, "at": at }),
        ),
        (
            "health_event.log",
            json!({ "id": new_id(), "batchId": id("broilers"), "type": "SICK", "count": 10, "isolationRoomId": id("room"), "category": "Disease", "subCategory": "Gumboro", "reason": "Weak", "at": at }),
        ),
        (
            "health_event.log",
            json!({ "id": new_id(), "batchId": id("layers"), "type": "DEAD", "count": 4, "isolationRoomId": null, "category": "Unknown", "subCategory": "Unknown cause yet", "reason": "", "logDate": day, "at": at }),
        ),
        (
            "isolation.return",
            json!({ "batchId": id("broilers"), "count": 3, "at": at }),
        ),
        (
            "isolation.death",
            json!({ "id": new_id(), "batchId": id("broilers"), "count": 2, "at": at }),
        ),
        (
            "weight.log",
            json!({ "id": new_id(), "batchId": id("broilers"), "averageWeight": "1.235", "logDate": day, "at": at }),
        ),
        (
            "supplier.create",
            json!({ "id": id("supplier"), "name": "Agro Ltd", "phone": "0241234567", "email": "", "address": "", "balanceOwed": "15.50", "at": at }),
        ),
        (
            "customer.create",
            json!({ "id": id("customer"), "name": "Yaa", "phone": "", "email": "", "address": "Kumasi", "balanceOwed": "0", "at": at }),
        ),
        (
            "inventory.create",
            item(
                "feed",
                "Layer mash",
                "60",
                json!({ "costPerUnit": "120.50", "supplierId": id("supplier"), "paymentPlan": "installments", "amountPaid": "1000", "expenseId": new_id() }),
            ),
        ),
        (
            "inventory.create",
            item(
                "maize",
                "Maize",
                "40",
                json!({ "costPerUnit": "80", "paymentPlan": "full", "expenseId": new_id() }),
            ),
        ),
        (
            "inventory.create",
            item("extra", "Old feed", "3", json!({})),
        ),
        (
            "inventory.update",
            json!({ "id": id("maize"), "itemName": "Yellow maize", "stockLevel": "42.5", "unit": "bags", "category": "FEED", "costPerUnit": "81", "supplierId": null, "usageType": null, "expenseId": new_id(), "at": at }),
        ),
        (
            "inventory.reorder_level",
            json!({ "id": id("maize"), "reorderLevel": "12", "at": at }),
        ),
        (
            "inventory.delete",
            json!({ "id": id("extra"), "reason": "Went bad", "deleteLogId": new_id(), "at": at }),
        ),
        ("inventory.restore", json!({ "id": id("extra"), "at": at })),
        (
            "feed_formulation.create",
            json!({ "id": id("recipe"), "name": "Own mix", "type": "GROWER", "targetLivestock": "POULTRY_LAYER", "ingredients": [{ "id": id("ing1"), "inventoryId": id("feed"), "quantity": "10" }, { "id": id("ing2"), "inventoryId": id("maize"), "quantity": "5.5" }], "at": at }),
        ),
        (
            "feeding.create",
            json!({ "id": id("fed1"), "batchId": id("layers"), "feedTypeId": id("feed"), "formulationId": null, "amountConsumed": "2.5", "logDate": day, "at": at }),
        ),
        (
            "feeding.create",
            json!({ "id": id("fed2"), "batchId": id("broilers"), "feedTypeId": null, "formulationId": id("recipe"), "amountConsumed": "4", "logDate": day, "at": at }),
        ),
        (
            "feeding.update",
            json!({ "id": id("fed1"), "feedTypeId": id("feed"), "amountConsumed": "3", "at": at }),
        ),
        (
            "feeding.delete",
            json!({ "id": id("fed1"), "reason": "Wrong flock", "deleteLogId": new_id(), "at": at }),
        ),
        ("feeding.restore", json!({ "id": id("fed1"), "at": at })),
        (
            "egg_production.create",
            with(
                eggs(240, 6),
                json!({ "id": id("eggs1"), "batchId": id("layers"), "newCategoryId": id("category"), "newInventoryId": id("eggstock"), "at": at }),
            ),
        ),
        (
            "egg_production.create",
            with(
                eggs(90, 0),
                json!({ "id": id("eggs2"), "batchId": id("layers"), "newCategoryId": new_id(), "newInventoryId": new_id(), "at": at }),
            ),
        ),
        (
            "egg_production.update",
            with(eggs(240, 8), json!({ "id": id("eggs1"), "at": at })),
        ),
        (
            "egg_production.delete",
            json!({ "id": id("eggs2"), "reason": "Counted twice", "deleteLogId": new_id(), "at": at }),
        ),
        (
            "egg_production.restore",
            json!({ "id": id("eggs2"), "at": at }),
        ),
        (
            "health_item.register",
            json!({ "id": id("vaccine"), "type": "VACCINATION", "name": "Lasota", "usageType": "QUANTITY", "quantity": "500", "unit": "doses", "at": at }),
        ),
        (
            "health_schedule.create",
            json!({ "at": at, "entries": [
            { "id": id("shot"), "type": "VACCINATION", "batchId": id("layers"), "name": "Lasota", "isNewItem": false, "newInventoryId": new_id(), "scheduledDate": day, "status": "COMPLETED", "usageType": "QUANTITY", "quantity": "300", "unit": "doses", "notes": "In water" },
            { "id": id("pill"), "type": "MEDICATION", "batchId": id("broilers"), "name": "Vitamin mix", "isNewItem": true, "newInventoryId": id("vaccine2"), "scheduledDate": day, "status": "PENDING", "usageType": "ONE_TIME", "quantity": null, "unit": null, "notes": null },
            { "id": id("dropped"), "type": "VACCINATION", "batchId": id("layers"), "name": "Lasota", "isNewItem": false, "newInventoryId": new_id(), "scheduledDate": day, "status": "PENDING", "usageType": "QUANTITY", "quantity": "10", "unit": "doses", "notes": null }
        ] }),
        ),
        (
            "health_schedule.status",
            json!({ "type": "MEDICATION", "id": id("pill"), "status": "COMPLETED", "at": at }),
        ),
        (
            "health_schedule.delete",
            json!({ "type": "VACCINATION", "id": id("dropped"), "at": at }),
        ),
        (
            "health_item.cost",
            json!({ "inventoryId": id("vaccine"), "costPerUnit": "0.35", "expenseId": new_id(), "at": at }),
        ),
        (
            "health_stock_expense.repair",
            json!({ "items": [], "at": at }),
        ),
        (
            "expense.create",
            json!({ "id": id("expense"), "amount": "100.01", "category": "UTILITIES", "description": "Power", "reference": "R-7", "expenseDate": null, "supplierId": null, "allocationMode": "PERCENTAGE", "allocations": [{ "batchId": id("layers"), "percentage": "33.33", "amount": null }, { "batchId": id("broilers"), "percentage": "66.67", "amount": null }], "allocationIds": [new_id(), new_id()], "at": at }),
        ),
        ("expense.restore", json!({ "id": id("expense"), "at": at })),
        (
            "financial_transaction.create",
            entry(
                "money1",
                json!({ "allocationMode": "AMOUNT", "allocations": [{ "batchId": id("layers"), "percentage": null, "amount": "60" }, { "batchId": id("broilers"), "percentage": null, "amount": "40" }] }),
            ),
        ),
        (
            "financial_transaction.create",
            entry(
                "money2",
                json!({ "type": "EXPENSE", "category": "Utilities", "transactionDate": format!("{day}T08:30"), "paymentStatus": "PAID" }),
            ),
        ),
        (
            "financial_transaction.settle",
            json!({ "id": id("money1"), "referenceNum": "MM-1", "currency": "GHS", "auditId": new_id(), "at": at }),
        ),
        (
            "financial_transaction.delete",
            json!({ "id": id("money2"), "reason": "Entered twice", "deleteLogId": new_id(), "auditId": new_id(), "at": at }),
        ),
        (
            "batch.financials",
            json!({ "id": id("broilers"), "actualCost": "2050", "carriageInward": "50.25", "otherExpenses": [{ "label": "Boxes", "amount": "12" }], "expenseIds": [new_id(), new_id(), new_id()], "at": at }),
        ),
        (
            "order.create",
            order(
                "sale1",
                json!({ "totalCashReceived": "135", "items": [line("item1", json!({ "inventoryId": id("eggstock"), "eggAllocationMode": "fifo", "quantity": "3", "unitPrice": "45" }))] }),
            ),
        ),
        (
            "order.create",
            order(
                "sale2",
                json!({ "customerId": id("customer"), "paymentMethod": "CREDIT", "totalCashReceived": "100", "discountAmount": "5", "items": [line("item2", json!({ "livestockId": id("broilers"), "description": "Broilers A", "quantity": "20", "unitPrice": "30" }))] }),
            ),
        ),
        (
            "order.create",
            order(
                "sale3",
                json!({ "customerId": id("customer"), "paymentMethod": "CREDIT", "totalCashReceived": "0", "orderDate": format!("{day}T07:00"), "items": [line("item3", json!({ "description": "Manure bags", "quantity": "2", "unitPrice": "10" }))] }),
            ),
        ),
        (
            "payment.record",
            json!({ "customerId": id("customer"), "amount": "200", "orderId": id("sale2"), "paymentDate": null, "at": at }),
        ),
        (
            "order.status",
            json!({ "id": id("sale2"), "status": "COMPLETED", "at": at }),
        ),
        (
            "order.status",
            json!({ "id": id("sale3"), "status": "CANCELLED", "at": at }),
        ),
        ("order.restore", json!({ "id": id("sale3"), "at": at })),
        (
            "farm.update",
            json!({ "name": "Sunrise Farm Ltd", "location": "Ejisu", "capacity": 6000, "at": at }),
        ),
        (
            "farm.country",
            json!({ "country": "GH", "currency": "GHS", "settingsId": new_id(), "at": at }),
        ),
        (
            "farm_settings.update",
            json!({ "settingsId": new_id(), "eggRecordReminderTime": "17:30", "allowEggUnitChange": true, "at": at }),
        ),
        (
            "sales_settings.update",
            json!({ "settingsId": new_id(), "allowBatchOverride": true, "allowWorkerDiscounts": false, "defaultDiscountType": "percent", "at": at }),
        ),
        (
            "profile.update",
            json!({ "firstname": "Ama", "middleName": "Serwaa", "surname": "Owusu", "at": at }),
        ),
    ]
}

/// Columns the server fills from its own clock or numbering.
const SERVERS_OWN: [&str; 9] = [
    "createdAt",
    "updatedAt",
    "created_at",
    "updated_at",
    "deleted_at",
    "invoice_number",
    "settled_at",
    "paid_at",
    "deleted_data_csv",
];

/// "5.50" and "5.5" are the same amount.
fn plain(value: &Value) -> String {
    match value {
        Value::String(s) if s.parse::<f64>().is_ok() && !s.starts_with('+') => {
            s.parse::<f64>().unwrap().to_string()
        }
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(json @ (Value::Array(_) | Value::Object(_))) => {
                json.to_string().replace(['"', ' '], "")
            }
            _ => s.clone(),
        },
        other => other.to_string(),
    }
}

/// What the desktop works out by itself while offline must be what the website
/// makes of it: anything else would change under people's hands after a sync.
#[test]
fn every_kind_of_change_comes_out_the_same_on_the_website() {
    let Some(farm) = farm() else { return };
    let mut a = Computer::sign_in(&farm, "solo");
    a.sync();
    let yesterday = time::add_days(&time::now(), -1).unwrap();
    let changes = every_kind(&yesterday);
    let mut kinds: Vec<_> = changes.iter().map(|c| c.0).collect();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds.len(), 49);
    for (name, args) in &changes {
        let mutation = Mutation::from_outbox(name, &args.to_string())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut store = a.store.lock().unwrap();
        let ctx = context::load(store.conn(), &a.user_id, &a.farm_id).unwrap();
        store
            .run_mutation(&ctx, mutation)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let mine = a.records();
    let error = a.try_sync();
    let issues = sync::issues(a.store.lock().unwrap().conn(), &a.farm_id).unwrap();
    assert!(issues.is_empty(), "{issues:#?}");
    assert_eq!((error, a.waiting()), (None, (0, 0)));

    let theirs = a.records();
    let mut different = Vec::new();
    let same = |here: &Value, there: &Value| -> Vec<String> {
        let row = here.as_object().unwrap();
        row.iter()
            .filter(|(column, value)| {
                // The audit log keeps a copy of the record as text; the record itself is compared.
                let copy = row.contains_key("action_type")
                    && ["new_value", "metadata"].contains(&column.as_str());
                !copy
                    && !SERVERS_OWN.contains(&column.as_str())
                    && plain(value) != plain(&there[column.as_str()])
            })
            .map(|(column, value)| format!("{column}: here {value}, there {}", there[column]))
            .collect()
    };
    let mut only_theirs: Vec<_> = theirs
        .iter()
        .filter(|(k, _)| !mine.contains_key(*k))
        .collect();
    for (key, row) in &mine {
        if let Some(other) = theirs.get(key) {
            different.extend(same(row, other).into_iter().map(|d| format!("{key} {d}")));
            continue;
        }
        // Records nobody refers to get their id from the website; everything else must match.
        let table = key.split('/').next().unwrap();
        let twin = only_theirs.iter().position(|(k, other)| {
            k.starts_with(&format!("{table}/"))
                && same(row, other).iter().all(|d| d.starts_with("id:"))
        });
        match twin {
            Some(i) if key.contains(':') => drop(only_theirs.remove(i)),
            _ => different.push(format!("{key} is not on the website: {row}")),
        }
    }
    different.extend(
        only_theirs
            .iter()
            .map(|(k, row)| format!("{k} is only on the website: {row}")),
    );
    assert!(different.is_empty(), "{}", different.join("\n"));
}

/// Two computers sell the same eggs without internet: the second one to come
/// back is told, and the stock is right on both.
#[test]
fn stock_is_not_sold_twice() {
    use serde_json::json;
    let Some(farm) = farm() else { return };
    let mut a = Computer::sign_in(&farm, "seller");
    let mut b = Computer::sign_in(&farm, "seller");
    let at = time::now();
    let (h, f, stock) = (new_id(), new_id(), new_id());
    a.sync();
    a.act(house(&h, "Eggs"));
    let change = |name: &str, args: Value| Mutation::from_outbox(name, &args.to_string()).unwrap();
    // Only layers have eggs to sell.
    a.act(change("flock.create", json!({ "id": f, "houseId": h, "batchName": "Layers", "type": "POULTRY_LAYER", "breedType": "isa_brown", "initialCount": 120, "arrivalDate": "2026-06-01", "at": at })));
    a.act(change("egg_production.create", json!({ "id": new_id(), "batchId": f, "eggsCollected": 100, "unusableCount": 0, "qualityGrade": null, "isSorted": false, "smallCount": 0, "mediumCount": 0, "largeCount": 0, "logDate": "2026-12-20", "newCategoryId": new_id(), "newInventoryId": stock, "at": at })));
    a.sync();
    b.sync();
    let sell = || {
        change(
            "order.create",
            json!({ "id": new_id(), "auditId": new_id(), "customerId": null, "discountAmount": "0", "totalCashReceived": "80", "orderDate": null, "paymentMethod": "CASH", "paymentReference": null, "paymentAccountName": null, "completeNow": null, "currency": "GHS", "at": at,
        "items": [{ "id": new_id(), "description": "", "quantity": "80", "unitPrice": "1", "inventoryId": stock, "livestockId": null, "eggAllocationMode": "fifo", "eggBatchId": null, "eggQuantityUnit": "egg", "lineDiscountAmount": "0", "lineDiscountType": "flat" }] }),
        )
    };
    a.act(sell());
    b.act(sell());
    a.sync();
    b.sync();
    assert_eq!((a.waiting(), b.waiting()), ((0, 0), (0, 1)));
    let issues = sync::issues(b.store.lock().unwrap().conn(), &b.farm_id).unwrap();
    assert!(
        issues[0].reason.starts_with("Not enough stock"),
        "{}",
        issues[0].reason
    );
    assert_eq!(b.count("orders"), 1);
    a.sync();
    assert_eq!(a.records(), b.records());
    assert_eq!(
        plain(&a.records()[&format!("inventory/{stock}")]["stockLevel"]),
        "20"
    );
}
