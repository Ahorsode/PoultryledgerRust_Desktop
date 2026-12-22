//! One cycle: send the waiting changes in order, fetch what is new, rebase.

use pl_store::sync::{self, Outcome};
use pl_store::{Store, StoreError};

use crate::api::{ApiError, Server};
use crate::session::Session;

const BATCH: usize = 200;

/// The database, held only for as long as each step needs it: never while
/// waiting for the server, so the app stays usable.
pub trait Database {
    /// Runs the step, or answers [`Closed`] when this account is no longer the
    /// open one: a cycle must never write into another account's records.
    fn with<T>(&self, step: impl FnOnce(&mut Store) -> T) -> Result<T, Closed>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Another account was opened")]
pub struct Closed;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error(transparent)]
    Api(#[from] ApiError),
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The server had trouble with a change; it is tried again later.
    #[error("{0}")]
    Later(String),
    #[error(transparent)]
    Closed(#[from] Closed),
}

#[derive(Debug, Default)]
pub struct CycleReport {
    /// Records on this computer changed: the screens should read again.
    pub changed: bool,
    /// Why the cycle did not finish.
    pub error: Option<SyncError>,
}

/// Sends, fetches and rebases. Trouble with sending does not keep new records
/// from coming in, unless the server cannot be reached or refuses the person.
pub fn cycle(
    db: &impl Database,
    server: &dyn Server,
    session: &mut Session,
    farm_id: &str,
) -> CycleReport {
    let mut report = CycleReport::default();
    let pushed = push(db, server, session, farm_id);
    let go_on = match &pushed {
        Ok(()) | Err(SyncError::Later(_)) => true,
        // The plan has ended or the site is being worked on: reading still works.
        Err(SyncError::Api(e)) => matches!(e.code(), "FARM_LOCKED" | "MAINTENANCE"),
        Err(SyncError::Store(_) | SyncError::Closed(_)) => false,
    };
    let pulled = if go_on {
        pull(db, server, session, farm_id)
    } else {
        Ok(false)
    };
    match pulled {
        Ok(changed) => report.changed = changed,
        Err(e) => report.error = Some(e),
    }
    if let Err(e) = pushed {
        report.error.get_or_insert(e);
    }
    let text = report.error.as_ref().map(ToString::to_string);
    let noted = db.with(|store| match &text {
        None => store.synced(farm_id),
        Some(text) => sync::set_error(store.conn(), farm_id, Some(text)),
    });
    match noted {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            report.error.get_or_insert(e.into());
        }
        Err(closed) => report.error = Some(closed.into()),
    }
    report
}

fn push(
    db: &impl Database,
    server: &dyn Server,
    session: &mut Session,
    farm_id: &str,
) -> Result<(), SyncError> {
    loop {
        let batch = db.with(|s| sync::next_batch(s.conn(), farm_id, BATCH))??;
        if batch.is_empty() {
            return Ok(());
        }
        let answer = session.call(server, |token| server.push(token, farm_id, &batch))?;
        let outcomes: Vec<(String, Outcome)> = answer
            .results
            .into_iter()
            .map(|r| (r.mutation_id, r.outcome))
            .collect();
        db.with(|s| sync::record_outcomes(s.conn_mut(), &outcomes))??;

        let blocked = answer.stopped.as_ref().filter(|s| s.code == "UNSUPPORTED");
        let name = blocked.and_then(|b| batch.iter().find(|m| m.mutation_id == b.mutation_id));
        db.with(|s| sync::set_blocked(s.conn(), farm_id, name.map(|m| m.name.as_str())))??;
        match answer.stopped {
            None if outcomes.is_empty() => {
                return Err(SyncError::Later(
                    "The server did not take the changes".into(),
                ));
            }
            None => {}
            // Not a fault: the server learns this kind of change in an update.
            Some(s) if s.code == "UNSUPPORTED" => return Ok(()),
            Some(s) => {
                db.with(|store| sync::note_retry(store.conn(), &s.mutation_id))??;
                return Err(SyncError::Later(s.message));
            }
        }
    }
}

fn pull(
    db: &impl Database,
    server: &dyn Server,
    session: &mut Session,
    farm_id: &str,
) -> Result<bool, SyncError> {
    loop {
        let cursor = db.with(|s| sync::next_cursor(s.conn(), farm_id))??;
        let page = session.call(server, |token| {
            server.pull(token, farm_id, cursor.as_deref())
        })?;
        db.with(|s| sync::stage(s.conn_mut(), farm_id, &page))??;
        if !page.has_more {
            return Ok(db.with(|s| s.rebase(farm_id))??);
        }
    }
}
