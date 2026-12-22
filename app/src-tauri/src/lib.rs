//! Tauri shell. The only crate that knows about Tauri: it owns the runtime,
//! opens the local store, and turns commands into calls on the `pl-*` crates.

mod commands;
mod logging;
mod reminders;

use std::sync::Mutex;

use anyhow::Context;
use tauri::Manager;

pub struct AppState {
    pub store: Mutex<pl_store::Store>,
    pub profile: pl_store::profile::Profile,
    pub data_dir: std::path::PathBuf,
}

/// File name of the local database inside the app data folder. P2 moves to
/// one database per signed-in account.
const DB_FILE: &str = "poultry-ledger.sqlite";

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .context("resolving the app data folder")?;
            std::fs::create_dir_all(&data_dir)
                .with_context(|| format!("creating {}", data_dir.display()))?;
            let guard = logging::init(&data_dir.join("logs"));
            app.manage(guard);

            let mut store = pl_store::Store::open(&data_dir.join(DB_FILE))
                .context("opening the local database")?;
            let profile = pl_store::profile::ensure(store.conn_mut())
                .context("preparing the local profile")?;
            tracing::info!(dir = %data_dir.display(), "local database ready");
            app.manage(AppState {
                store: Mutex::new(store),
                profile,
                data_dir,
            });
            reminders::start(app.handle().clone());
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Poultry Ledger");
}
