//! When to sync: at start, after signing in, two seconds after something is
//! saved, every minute, when asked, and with growing pauses after a failure.
//! One background thread does it all, so only one sync runs at a time.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use pl_store::Store;
use pl_sync::backoff::Backoff;
use pl_sync::engine::{Closed, Database, SyncError};
use pl_sync::{ApiError, Session};
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;

const EVERY: Duration = Duration::from_secs(60);
const AFTER_CHANGE: Duration = Duration::from_secs(2);

/// Told to the window: something in `sync_status` changed.
const STATUS: &str = "sync-status";
/// Told to the window: records changed underneath it.
const RECORDS: &str = "records-changed";
/// Told to the window: another screen is due (`account_state` says which).
pub const ACCOUNT: &str = "account-changed";

#[derive(Debug, Clone, Default)]
pub struct Now {
    pub online: bool,
    pub syncing: bool,
    pub problem: Option<String>,
    pub needs_sign_in: bool,
}

#[derive(Default)]
pub struct Sync {
    due: Mutex<Option<Instant>>,
    bell: Condvar,
    now: Mutex<Now>,
    /// The signed-in session. The thread takes it out while it talks to the server.
    session: Mutex<Option<(String, Session)>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Sync {
    /// Syncs after this long, or sooner if that was already planned.
    pub fn wake(&self, after: Duration) {
        let at = Instant::now() + after;
        let mut due = lock(&self.due);
        *due = Some(due.map_or(at, |d| d.min(at)));
        self.bell.notify_all();
    }

    pub fn wake_after_change(&self) {
        self.wake(AFTER_CHANGE);
    }

    pub fn now(&self) -> Now {
        lock(&self.now).clone()
    }

    /// Goes on with this person's session from now on; None after signing out.
    pub fn set_session(&self, session: Option<(String, Session)>) {
        *lock(&self.now) = Now::default();
        *lock(&self.session) = session;
        self.wake(Duration::ZERO);
    }

    fn wait(&self) {
        let mut due = lock(&self.due);
        loop {
            let now = Instant::now();
            match *due {
                Some(at) if at <= now => {
                    *due = None;
                    return;
                }
                Some(at) => {
                    due = self
                        .bell
                        .wait_timeout(due, at - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                None => due = self.bell.wait(due).unwrap_or_else(PoisonError::into_inner),
            }
        }
    }
}

/// The database, as long as this account and farm are the open ones.
struct Opened<'a> {
    state: &'a AppState,
    user_id: &'a str,
    farm_id: &'a str,
}

impl Database for Opened<'_> {
    fn with<T>(&self, step: impl FnOnce(&mut Store) -> T) -> Result<T, Closed> {
        let mut guard = self.state.open();
        match guard.as_mut() {
            Some(open)
                if open.account.as_deref() == Some(self.user_id)
                    && open.profile.farm_id == self.farm_id =>
            {
                Ok(step(&mut open.store))
            }
            _ => Err(Closed),
        }
    }
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        state.sync.wake(Duration::ZERO);
        let mut failures = 0;
        loop {
            state.sync.wait();
            match run(&app, &state) {
                Next::Regular => {
                    failures = 0;
                    state.sync.wake(EVERY);
                }
                Next::Retry { cap } => {
                    let backoff = Backoff {
                        cap,
                        ..Backoff::default()
                    };
                    state.sync.wake(backoff.delay(failures, jitter()));
                    failures += 1;
                }
                // Until someone signs in or changes something.
                Next::Rest => failures = 0,
            }
        }
    });
}

fn jitter() -> f64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    f64::from(nanos % 1000) / 1000.0
}

enum Next {
    Regular,
    Retry { cap: Duration },
    Rest,
}

fn run(app: &AppHandle, state: &AppState) -> Next {
    let Some((user_id, farm_id)) = state
        .open()
        .as_ref()
        .and_then(|o| Some((o.account.clone()?, o.profile.farm_id.clone())))
    else {
        return Next::Rest;
    };
    let kept = lock(&state.sync.session).take();
    let mut session = match kept {
        Some((owner, session)) if owner == user_id => session,
        _ => match state.sign_in.resume(&user_id) {
            Some(session) => session,
            None => match state.sign_in.finish_later(&user_id) {
                Some(Ok((session, answer))) => {
                    crate::signin::account_news(state, &user_id, &answer);
                    session
                }
                Some(Err(ApiError::Offline)) => {
                    let offline = ApiError::Offline.to_string();
                    set(app, state, |now| {
                        now.online = false;
                        now.problem = Some(offline);
                    });
                    return Next::Retry { cap: EVERY };
                }
                Some(Err(error)) => {
                    // The password was changed since it was last used here.
                    crate::signin::end_sign_in(app, state, &user_id, &error.to_string());
                    return Next::Rest;
                }
                None => {
                    set(app, state, |now| now.needs_sign_in = true);
                    return Next::Rest;
                }
            },
        },
    };

    set(app, state, |now| now.syncing = true);
    let db = Opened {
        state,
        user_id: &user_id,
        farm_id: &farm_id,
    };
    let report = pl_sync::cycle(&db, state.sign_in.server(), &mut session, &farm_id);
    if let Some(news) = session.news() {
        crate::signin::account_news(state, &user_id, &news);
    }
    {
        // Someone may have signed in again meanwhile: theirs is the newer one.
        let mut slot = lock(&state.sync.session);
        if slot.is_none() {
            *slot = Some((user_id.clone(), session));
        }
    }

    if report.changed {
        let _ = app.emit(RECORDS, ());
    }
    let (next, needs_sign_in) = match &report.error {
        None => (Next::Regular, false),
        Some(SyncError::Closed(_)) => {
            // The account that is open now has its own turn coming.
            state.sync.wake(Duration::ZERO);
            return Next::Rest;
        }
        Some(SyncError::Api(ApiError::Offline)) => (Next::Retry { cap: EVERY }, false),
        Some(SyncError::Api(e)) => match e.code() {
            // The right to these records was withdrawn.
            "PASSWORD_CHANGED" | "DEVICE_DEACTIVATED" | "NO_FARM" | "NO_FARM_ACCESS" => {
                crate::signin::end_sign_in(app, state, &user_id, &e.to_string());
                return Next::Rest;
            }
            // Only run out: the records stay open, syncing waits for the password.
            "SIGNED_OUT" => {
                *lock(&state.sync.session) = None;
                state.sign_in.forget_token(&user_id);
                (Next::Rest, true)
            }
            _ => (
                Next::Retry {
                    cap: Backoff::default().cap,
                },
                false,
            ),
        },
        Some(_) => (
            Next::Retry {
                cap: Backoff::default().cap,
            },
            false,
        ),
    };
    if let Some(error) = &report.error {
        tracing::info!(%error, "sync did not finish");
    }
    set(app, state, |now| {
        now.syncing = false;
        now.online = !matches!(report.error, Some(SyncError::Api(ApiError::Offline)));
        now.problem = report.error.as_ref().map(ToString::to_string);
        now.needs_sign_in = needs_sign_in;
    });
    next
}

fn set(app: &AppHandle, state: &AppState, change: impl FnOnce(&mut Now)) {
    change(&mut lock(&state.sync.now));
    let _ = app.emit(STATUS, ());
}
