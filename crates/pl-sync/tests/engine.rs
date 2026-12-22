//! The cycle with a scripted server: what it does when things go wrong half way.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use pl_domain::house::HouseArgs;
use pl_domain::Mutation;
use pl_store::profile::{self, Account};
use pl_store::sync::{Change, Outcome, Outgoing, PulledPage};
use pl_store::{context, outbox, sync, Store};
use pl_sync::api::{ApiError, Person, Pushed, PushedOne, Result, SignedIn, Stopped, Tokens};
use pl_sync::engine::{Closed, Database, SyncError};
use pl_sync::{cycle, Server, Session};
use serde_json::json;

const AT: &str = "2026-12-22T09:00:00.000Z";

fn refused(status: u16, code: &str) -> ApiError {
    ApiError::Refused {
        status,
        code: code.into(),
        message: code.to_lowercase(),
    }
}

fn tokens(n: usize) -> Tokens {
    Tokens {
        access_token: format!("access-{n}"),
        expires_in: 900,
        refresh_token: format!("refresh-{n}"),
    }
}

type PushAnswer = Box<dyn Fn(&str, &[Outgoing]) -> Result<Pushed> + Send + Sync>;

/// Answers `push` with what the test says; `pull` brings one customer.
struct Script {
    push: PushAnswer,
    refreshes: AtomicUsize,
    pulls: AtomicUsize,
}

impl Script {
    fn new(push: impl Fn(&str, &[Outgoing]) -> Result<Pushed> + Send + Sync + 'static) -> Self {
        Self {
            push: Box::new(push),
            refreshes: AtomicUsize::new(0),
            pulls: AtomicUsize::new(0),
        }
    }
}

impl Server for Script {
    fn login(&self, _: &str, _: &str, _: &str, _: &str) -> Result<SignedIn> {
        unreachable!()
    }
    fn exchange(&self, _: &str, _: &str, _: &str, _: &str) -> Result<SignedIn> {
        unreachable!()
    }
    fn refresh(&self, _: &str) -> Result<SignedIn> {
        let n = self.refreshes.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(SignedIn {
            tokens: tokens(n),
            user: Person {
                id: "ama".into(),
                firstname: None,
                surname: None,
                name: None,
                email: None,
                phone_number: None,
                must_change_password: false,
            },
            farms: Vec::new(),
        })
    }
    fn logout(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn change_password(&self, _: &str, _: &str) -> Result<Tokens> {
        unreachable!()
    }
    fn pull(&self, _: &str, farm: &str, _: Option<&str>) -> Result<PulledPage> {
        self.pulls.fetch_add(1, Ordering::SeqCst);
        let row = json!({ "id": "c1", "farmId": farm, "name": "Kofi", "createdAt": AT, "updatedAt": AT, "balanceOwed": "0" });
        Ok(PulledPage {
            changes: vec![Change::Upsert {
                table: "customers".into(),
                row: serde_json::from_value(row).unwrap(),
            }],
            next_cursor: "1".into(),
            has_more: false,
            reset: false,
        })
    }
    fn push(&self, token: &str, _: &str, batch: &[Outgoing]) -> Result<Pushed> {
        (self.push)(token, batch)
    }
}

/// Opened for this many steps, then another account takes its place.
struct Db {
    store: Mutex<Store>,
    steps_left: AtomicUsize,
}

impl Database for Db {
    fn with<T>(&self, step: impl FnOnce(&mut Store) -> T) -> std::result::Result<T, Closed> {
        let left = self.steps_left.load(Ordering::SeqCst);
        if left == 0 {
            return Err(Closed);
        }
        self.steps_left.store(left - 1, Ordering::SeqCst);
        Ok(step(&mut self.store.lock().unwrap()))
    }
}

fn db_with_one_change(steps: usize) -> Db {
    let mut store = Store::open_in_memory().unwrap();
    profile::adopt(
        store.conn_mut(),
        &Account {
            user_id: "ama".into(),
            farm_id: "farm".into(),
            farm_name: "Farm".into(),
            owner_id: Some("ama".into()),
            role: "OWNER".into(),
            ..Account::default()
        },
    )
    .unwrap();
    store.track_changes().unwrap();
    let ctx = context::load(store.conn(), "ama", "farm").unwrap();
    let house = HouseArgs {
        id: "h1".into(),
        name: "House 1".into(),
        capacity: 5,
        at: AT.into(),
    };
    store
        .run_mutation(&ctx, Mutation::HouseCreate(house))
        .unwrap();
    Db {
        store: Mutex::new(store),
        steps_left: AtomicUsize::new(steps),
    }
}

fn session() -> Session {
    Session::start(&tokens(0), Box::new(|_| Ok(()))).unwrap()
}

fn all_applied(batch: &[Outgoing]) -> Pushed {
    Pushed {
        results: batch
            .iter()
            .map(|m| PushedOne {
                mutation_id: m.mutation_id.clone(),
                outcome: Outcome::Applied,
            })
            .collect(),
        stopped: None,
    }
}

fn pending(db: &Db) -> i64 {
    outbox::counts(db.store.lock().unwrap().conn(), "farm")
        .unwrap()
        .pending
}

fn customers(db: &Db) -> i64 {
    let store = db.store.lock().unwrap();
    store
        .conn()
        .query_row("SELECT count(*) FROM customers", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn an_expired_token_is_renewed_once_and_the_request_made_again() {
    let server = Script::new(|token, batch| {
        if token == "access-0" {
            Err(refused(401, "TOKEN_EXPIRED"))
        } else {
            Ok(all_applied(batch))
        }
    });
    let db = db_with_one_change(100);
    let mut session = session();
    let report = cycle(&db, &server, &mut session, "farm");
    assert!(report.error.is_none() && report.changed);
    assert_eq!(server.refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(session.refresh_token(), "refresh-1");
    assert_eq!((pending(&db), customers(&db)), (0, 1));
}

#[test]
fn an_ended_plan_or_a_failing_change_does_not_stop_records_from_arriving() {
    for (push, expected) in [
        (
            Script::new(|_, _| Err(refused(402, "FARM_LOCKED"))),
            "farm_locked",
        ),
        (
            Script::new(|_, batch| {
                Ok(Pushed {
                    results: Vec::new(),
                    stopped: Some(Stopped {
                        mutation_id: batch[0].mutation_id.clone(),
                        code: "RETRY".into(),
                        message: "Busy".into(),
                    }),
                })
            }),
            "Busy",
        ),
        // Must not go round for ever.
        (
            Script::new(|_, _| {
                Ok(Pushed {
                    results: Vec::new(),
                    stopped: None,
                })
            }),
            "The server did not take the changes",
        ),
    ] {
        let db = db_with_one_change(100);
        let report = cycle(&db, &push, &mut session(), "farm");
        assert_eq!(report.error.unwrap().to_string(), expected);
        assert_eq!((pending(&db), customers(&db)), (1, 1));
        let state = sync::state(db.store.lock().unwrap().conn(), "farm").unwrap();
        assert_eq!(state.last_error.as_deref(), Some(expected));
    }
}

#[test]
fn someone_who_lost_their_rights_gets_nothing_more() {
    let server = Script::new(|_, _| Err(refused(403, "DEVICE_DEACTIVATED")));
    let db = db_with_one_change(100);
    let report = cycle(&db, &server, &mut session(), "farm");
    assert!(matches!(report.error, Some(SyncError::Api(e)) if e.code() == "DEVICE_DEACTIVATED"));
    assert_eq!(server.pulls.load(Ordering::SeqCst), 0);
    assert_eq!((pending(&db), customers(&db)), (1, 0));
}

/// Whenever another account is opened, nothing more is written, and nothing is lost.
#[test]
fn opening_another_account_stops_the_cycle_at_any_step() {
    let mut finished = false;
    for steps in 0..20 {
        let server = Script::new(|_, batch| Ok(all_applied(batch)));
        let db = db_with_one_change(steps);
        let report = cycle(&db, &server, &mut session(), "farm");
        match report.error {
            Some(SyncError::Closed(_)) => {
                let kept: i64 = db
                    .store
                    .lock()
                    .unwrap()
                    .conn()
                    .query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))
                    .unwrap();
                assert_eq!(kept, 1);
            }
            None => finished = true,
            other => panic!("{other:?}"),
        }
    }
    assert!(finished);
}
