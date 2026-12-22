//! What the app does by itself while it is open, checked once a minute:
//!
//! - today's backup, for people who leave the app open for days;
//! - the daily reminders of the web's `daily-reminders` job, as Windows
//!   notifications when eggs or feeding are not logged by the time set in
//!   Settings. Each shows once a day.

use std::time::Duration;

use pl_domain::time;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

const EVERY: Duration = Duration::from_secs(60);

pub fn start(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(EVERY);
        for (title, message) in check(&app.state::<AppState>()) {
            if let Err(e) = app
                .notification()
                .builder()
                .title(title)
                .body(message)
                .show()
            {
                tracing::warn!(error = %e, "showing a reminder failed");
            }
        }
    });
}

/// Backs up if today has no copy yet; returns the reminders to show.
fn check(state: &AppState) -> Vec<(String, String)> {
    let guard = state.open();
    let Some(open) = guard.as_ref() else {
        return Vec::new();
    };
    let conn = open.store.conn();
    let now = time::now();
    if let Err(e) = pl_store::backup::daily(conn, &open.backups_dir(), &now) {
        tracing::error!(error = %e, "today's backup failed");
    }
    pl_store::context::load(conn, &open.profile.user_id, &open.profile.farm_id)
        .and_then(|ctx| pl_store::admin::take_due_reminders(conn, &ctx, &now))
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "checking the daily reminders failed");
            Vec::new()
        })
}
