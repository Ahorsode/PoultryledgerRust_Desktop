//! Tauri shell. The only crate that knows about Tauri: it owns the runtime,
//! opens the local store, and turns commands into calls on the `pl-*` crates.

mod commands;
mod housekeeping;
mod logging;
mod signin;
mod syncing;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::Context;
use pl_store::{Store, StoreError};
use tauri::Manager;

/// The database people are working in: an account's, or the one without an account.
pub struct Open {
    pub store: Store,
    pub profile: pl_store::profile::Profile,
    dir: PathBuf,
    /// The day of the backup used because the database was damaged at start.
    pub recovered: Option<String>,
    /// The signed-in person's id; None in local mode.
    pub account: Option<String>,
}

impl Open {
    pub fn backups_dir(&self) -> PathBuf {
        self.dir.join("backups")
    }
}

pub struct AppState {
    open: Mutex<Option<Open>>,
    pub data_dir: PathBuf,
    /// The backup file the person picked, until they confirm restoring it.
    pub picked_backup: Mutex<Option<PathBuf>>,
    pub sign_in: signin::SignIn,
    pub sync: syncing::Sync,
}

impl AppState {
    /// The open database, for one command at a time; None on the sign-in
    /// screen. A command that crashed half way has had its transaction undone,
    /// so the next one may go on.
    pub fn open(&self) -> MutexGuard<'_, Option<Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn backups_dir(&self) -> Option<PathBuf> {
        self.open().as_ref().map(Open::backups_dir)
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
}

/// File name of a database, in the app data folder (without an account) or in
/// the account's own folder.
const DB_FILE: &str = "poultry-ledger.sqlite";

/// The app data folder. Development builds can use another one, to try things
/// without touching real records.
fn data_dir(app: &tauri::App) -> tauri::Result<PathBuf> {
    match dev_setting("POULTRY_LEDGER_DATA_DIR") {
        Some(dir) => Ok(dir.into()),
        None => app.path().app_data_dir(),
    }
}

/// An environment variable that only development builds listen to.
pub(crate) fn dev_setting(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    } else {
        None
    }
}

/// Opens a database, from a backup if it is damaged.
fn open_store(dir: PathBuf) -> anyhow::Result<(Store, Option<String>, PathBuf)> {
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let (store, recovered) = Store::open_safely(
        &dir.join(DB_FILE),
        &dir.join("backups"),
        &pl_domain::time::now(),
    )
    .context("opening the local database")?;
    if let Some(r) = &recovered {
        tracing::warn!(backup = %r.backup, damaged = ?r.damaged, "restored a backup");
    }
    tracing::info!(dir = %dir.display(), "local database ready");
    Ok((store, recovered.map(|r| r.backup), dir))
}

pub(crate) fn open_local(dir: PathBuf) -> anyhow::Result<Open> {
    let (mut store, recovered, dir) = open_store(dir)?;
    let profile =
        pl_store::profile::ensure(store.conn_mut()).context("preparing the local profile")?;
    Ok(Open {
        store,
        profile,
        dir,
        recovered,
        account: None,
    })
}

pub(crate) fn open_account(dir: PathBuf, account: &pl_auth::Account) -> anyhow::Result<Open> {
    let (mut store, recovered, dir) = open_store(dir)?;
    let farm = account.farm().context("the account has no farm")?;
    let profile = pl_store::profile::adopt(
        store.conn_mut(),
        &pl_store::profile::Account {
            user_id: account.user_id.clone(),
            first_name: account.first_name.clone(),
            surname: account.surname.clone(),
            farm_id: farm.id.clone(),
            farm_name: farm.name.clone(),
            owner_id: farm.is_owner.then(|| account.user_id.clone()),
            role: farm.role.clone(),
        },
    )
    .context("preparing the account")?;
    store.track_changes().context("preparing to sync")?;
    store.set_read_only(signin::read_only(farm));
    Ok(Open {
        store,
        profile,
        dir,
        recovered,
        account: Some(account.user_id.clone()),
    })
}

fn open(app: &tauri::App) -> anyhow::Result<AppState> {
    let data_dir = data_dir(app).context("resolving the app data folder")?;
    let logs = data_dir.join("logs");
    std::fs::create_dir_all(&logs).with_context(|| format!("creating {}", logs.display()))?;
    app.manage(logging::init(&logs));
    logging::record_crashes(logs);

    let sign_in = signin::SignIn::load(&data_dir);
    let open = {
        let accounts = sign_in.accounts();
        match accounts.active() {
            Some(account) => Some(open_account(accounts.folder(&account.user_id), account)?),
            None if accounts.signed_out() => None,
            None => Some(open_local(data_dir.clone())?),
        }
    };
    Ok(AppState {
        open: Mutex::new(open),
        data_dir,
        picked_backup: Mutex::new(None),
        sign_in,
        sync: syncing::Sync::default(),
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
                    syncing::start(app.handle().clone());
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
            commands::sync_now,
            commands::sync_issues,
            commands::sync_issue_dismiss,
            signin::account_state,
            signin::sign_in,
            signin::sign_in_browser,
            signin::sign_in_browser_cancel,
            signin::choose_password,
            signin::sign_out,
            signin::use_local,
            signin::farm_open,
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
