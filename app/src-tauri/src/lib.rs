//! Tauri shell. The only crate that knows about Tauri: it owns the runtime,
//! opens the local store, and turns commands into calls on the `pl-*` crates.

mod commands;
mod housekeeping;
mod logging;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::Context;
use pl_store::{Store, StoreError};
use tauri::Manager;

pub struct AppState {
    store: Mutex<Store>,
    pub profile: pl_store::profile::Profile,
    pub data_dir: PathBuf,
    /// The day of the backup used because the database was damaged at start.
    pub recovered: Option<String>,
    /// The backup file the person picked, until they confirm restoring it.
    pub picked_backup: Mutex<Option<PathBuf>>,
}

impl AppState {
    /// The database, for one command at a time. A command that crashed half way
    /// has had its transaction undone, so the next one may go on.
    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
}

/// File name of the local database inside the app data folder. P2 moves to
/// one database per signed-in account.
const DB_FILE: &str = "poultry-ledger.sqlite";

/// The app data folder. Development builds can use another one, to try things
/// without touching real records.
fn data_dir(app: &tauri::App) -> tauri::Result<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("POULTRY_LEDGER_DATA_DIR") {
        return Ok(dir.into());
    }
    app.path().app_data_dir()
}

fn open(app: &tauri::App) -> anyhow::Result<AppState> {
    let data_dir = data_dir(app).context("resolving the app data folder")?;
    let logs = data_dir.join("logs");
    std::fs::create_dir_all(&logs).with_context(|| format!("creating {}", logs.display()))?;
    app.manage(logging::init(&logs));
    logging::record_crashes(logs);

    let (mut store, recovered) = Store::open_safely(
        &data_dir.join(DB_FILE),
        &data_dir.join("backups"),
        &pl_domain::time::now(),
    )
    .context("opening the local database")?;
    let profile =
        pl_store::profile::ensure(store.conn_mut()).context("preparing the local profile")?;
    if let Some(r) = &recovered {
        tracing::warn!(backup = %r.backup, damaged = ?r.damaged, "restored a backup");
    }
    tracing::info!(dir = %data_dir.display(), "local database ready");
    Ok(AppState {
        store: Mutex::new(store),
        profile,
        data_dir,
        recovered: recovered.map(|r| r.backup),
        picked_backup: Mutex::new(None),
    })
}

/// Says why the app cannot start, instead of closing without a word.
fn explain(app: &tauri::App, error: &anyhow::Error) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    tracing::error!(error = %format!("{error:#}"), "the app could not start");
    let reason = match error.downcast_ref::<StoreError>() {
        Some(e @ StoreError::TooNew) => e.to_string(),
        _ => format!(
            "Your records could not be opened. They have not been changed or deleted.\n\nDetails: {error:#}"
        ),
    };
    let handle = app.handle().clone();
    app.dialog()
        .message(reason)
        .title("Poultry Ledger")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            match open(app) {
                Ok(state) => {
                    app.manage(state);
                    housekeeping::start(app.handle().clone());
                }
                Err(error) => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    explain(app, &error);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::session,
            commands::sync_status,
            commands::houses_list,
            commands::house_save,
            commands::house_delete,
            commands::livestock_catalog,
            commands::flocks_list,
            commands::flock_create,
            commands::flock_update,
            commands::flock_delete,
            commands::mortality_reasons,
            commands::mortality_list,
            commands::isolation_rooms_list,
            commands::health_event_log,
            commands::isolation_return,
            commands::isolation_death,
            commands::quarantine_death_log,
            commands::isolation_room_create,
            commands::egg_settings,
            commands::egg_list,
            commands::egg_sales,
            commands::egg_create,
            commands::egg_update,
            commands::egg_delete,
            commands::feed_data,
            commands::inventory_create,
            commands::inventory_update,
            commands::inventory_delete,
            commands::inventory_page,
            commands::inventory_usage,
            commands::formulation_create,
            commands::feeding_create,
            commands::feeding_update,
            commands::feeding_delete,
            commands::health_data,
            commands::health_schedules_create,
            commands::health_item_register,
            commands::health_schedule_status,
            commands::health_schedule_delete,
            commands::flock_detail,
            commands::expense_quick_log,
            commands::weight_log,
            commands::health_event_quick_log,
            commands::feeding_quick_log,
            commands::partners_list,
            commands::partner_statement,
            commands::partner_create,
            commands::finance_data,
            commands::ledger_create,
            commands::ledger_settle,
            commands::ledger_delete,
            commands::batch_financials,
            commands::health_item_cost,
            commands::sales_data,
            commands::order_create,
            commands::order_status,
            commands::payment_record,
            commands::download_save,
            commands::whatsapp_open,
            commands::dashboard_data,
            commands::batch_reports,
            commands::egg_stats,
            commands::feed_stats,
            commands::sales_history,
            commands::farm_report,
            commands::settings_data,
            commands::farm_update,
            commands::farm_country,
            commands::farm_settings_update,
            commands::sales_settings_update,
            commands::reorder_level_update,
            commands::trash_list,
            commands::trash_restore,
            commands::audit_data,
            commands::profile_data,
            commands::profile_update,
            commands::team_list,
            commands::inbox_data,
            commands::data_export,
            commands::backups_list,
            commands::backup_save,
            commands::backup_pick,
            commands::backup_restore,
            commands::app_restart,
            commands::logs_open,
            commands::ui_error_log,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Poultry Ledger");
}
