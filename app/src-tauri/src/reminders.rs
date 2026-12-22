//! The daily reminders of the web's `daily-reminders` job, on this computer: a
//! Windows notification when eggs or feeding are not logged by the time set in
//! Settings. Each shows once a day, while the app is open.

use std::time::Duration;

use pl_domain::time;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

const EVERY: Duration = Duration::from_secs(60);

pub fn start(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(EVERY);
        for (title, message) in due(&app) {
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

fn due(app: &AppHandle) -> Vec<(String, String)> {
    let state = app.state::<AppState>();
    let Ok(store) = state.store.lock() else {
        return Vec::new();
    };
    let conn = store.conn();
    pl_store::context::load(conn, &state.profile.user_id, &state.profile.farm_id)
        .and_then(|ctx| pl_store::admin::take_due_reminders(conn, &ctx, &time::now()))
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "checking the daily reminders failed");
            Vec::new()
        })
}
