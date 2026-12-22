//! Tauri commands. Each has typed request/response structs; ts-rs exports
//! them to `ui/src/bindings` during `cargo test` so the UI can't drift.
//! Commands only translate: rules live in `pl-domain`, storage in `pl-store`.

use pl_domain::access::{Action, AuthContext, Module};
use pl_domain::eggs::{EggCounts, EggCreateArgs, EggDeleteArgs, EggUpdateArgs};
use pl_domain::feed::{
    self, FeedType, FeedingCreateArgs, FeedingDeleteArgs, FeedingUpdateArgs, FormulationCreateArgs,
    IngredientArgs, InventoryCreateArgs,
};
use pl_domain::finance::{
    self, AllocationInput, AllocationMode, BatchFinancialsArgs, ExpenseCreateArgs,
    HealthExpenseRepairArgs, HealthItemCostArgs, LedgerCreateArgs, LedgerDeleteArgs,
    LedgerSettleArgs, OtherCost,
};
use pl_domain::flock::{
    FlockCreateArgs, FlockDeleteArgs, FlockRestoreArgs, FlockUpdateArgs, GROWTH_TARGET_OPTIONS,
    STATUS_OPTIONS,
};
use pl_domain::health::{
    self as health, ItemRegisterArgs, ScheduleDeleteArgs, ScheduleEntry, ScheduleKind,
    SchedulesCreateArgs, StatusArgs,
};
use pl_domain::house::{HouseArgs, HouseDeleteArgs};
use pl_domain::inventory::{InventoryDeleteArgs, InventoryUpdateArgs};
use pl_domain::livestock::{livestock_unit, LivestockType};
use pl_domain::money::{Money, Quantity};
use pl_domain::mortality::{
    self, HealthEventArgs, HealthEventType, IsolationDeathArgs, IsolationReturnArgs,
    IsolationRoomArgs, MORTALITY_REASONS,
};
use pl_domain::partner::{PartnerCreateArgs, PartnerKind};
use pl_domain::sale::{
    DiscountType, EggUnit, OrderCreateArgs, OrderStatusArgs, PaymentRecordArgs, SaleItemArgs,
};
use pl_domain::settings::{
    FarmCountryArgs, FarmSettingsArgs, FarmUpdateArgs, ProfileUpdateArgs, ReorderLevelArgs,
    RestoreArgs, SalesSettingsArgs,
};
use pl_domain::weight::WeightLogArgs;
use pl_domain::{new_id, time, Decimal, DomainError, Mutation};
use pl_store::admin::TrashItem;
use pl_store::apply::ApplyError;
use pl_store::inventory::{InventoryPageView, InventoryUsageView};
use pl_store::outbox::OutboxCounts;
use pl_store::partners::{PartnerStatView, StatementView};
use pl_store::rusqlite::OptionalExtension;
use pl_store::views::{
    self, EggLogView, EggSettingsView, FeedEfficiencyView, FeedingLogView, FlockView,
    FormulationView, HealthInventoryView, HealthSchedulesView, HouseView, IsolationRoomView,
    MortalityLogView, StockItemView,
};
use pl_store::StoreError;
use serde::{Deserialize, Serialize};
use tauri::State;
use ts_rs::TS;

use crate::AppState;

// ---------------------------------------------------------------- errors

/// Error returned to the UI. `field` names the form field when one is at fault.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CommandError {
    pub message: String,
    pub field: Option<String>,
}

impl CommandError {
    pub fn msg(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            field: None,
        }
    }
}

impl From<ApplyError> for CommandError {
    fn from(e: ApplyError) -> Self {
        match e {
            ApplyError::Domain(DomainError::Invalid { field, message }) => Self {
                message,
                field: Some(field),
            },
            ApplyError::Domain(d) => Self::msg(d.to_string()),
            ApplyError::Sqlite(e) => {
                tracing::error!(error = %e, "local database error");
                Self::msg("Something went wrong saving on this computer. Try again.")
            }
        }
    }
}

impl From<StoreError> for CommandError {
    fn from(e: StoreError) -> Self {
        // These are written for people.
        if matches!(
            e,
            StoreError::NotABackup | StoreError::TooNew | StoreError::Busy
        ) {
            return Self::msg(e.to_string());
        }
        tracing::error!(error = %e, "local database error");
        Self::msg("Something went wrong reading this computer's data.")
    }
}

pub type Res<T> = Result<T, CommandError>;

fn with_store<T>(
    state: &State<'_, AppState>,
    f: impl FnOnce(&mut pl_store::Store, &AuthContext) -> Res<T>,
) -> Res<T> {
    let mut guard = state.open();
    let open = guard.as_mut().ok_or_else(signed_out)?;
    let ctx = pl_store::context::load(
        open.store.conn(),
        &open.profile.user_id,
        &open.profile.farm_id,
    )?;
    let before = open.store.conn().total_changes();
    let result = f(&mut open.store, &ctx);
    if open.account.is_some() && open.store.conn().total_changes() != before {
        state.sync.wake_after_change();
    }
    result
}

fn signed_out() -> CommandError {
    CommandError::msg("You are signed out. Sign in again.")
}

/// Runs one mutation whose result the UI does not need.
fn run(state: &State<'_, AppState>, mutation: Mutation) -> Res<()> {
    with_store(state, |store, ctx| {
        store.run_mutation(ctx, mutation)?;
        Ok(())
    })
}

// ---------------------------------------------------------------- app

/// Basic facts about this installation.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    #[ts(type = "number")]
    pub schema_version: i64,
    /// Set when the database was damaged at start and this day's backup is in use.
    pub recovered_from: Option<String>,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> Res<AppInfo> {
    let recovered_from = state.open().as_ref().and_then(|o| o.recovered.clone());
    with_store(&state, |store, _| {
        Ok(AppInfo {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            data_dir: state.data_dir.display().to_string(),
            schema_version: store.schema_version()?,
            recovered_from,
        })
    })
}

/// Who is using the app and what they may see and do (the page gates).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Session {
    /// Used without an account: records stay on this computer.
    pub local_only: bool,
    pub farm_name: String,
    pub user_name: String,
    pub role: String,
    pub can_view_houses: bool,
    /// `checkWorkerPermissions('houses', 'edit')`: shows the edit buttons.
    pub can_edit_houses: bool,
    /// Owner or MANAGER membership: what the house actions really require.
    pub can_manage_houses: bool,
    pub can_view_flocks: bool,
    pub can_edit_flocks: bool,
    pub can_view_mortality: bool,
    pub can_edit_mortality: bool,
    pub can_view_eggs: bool,
    pub can_edit_eggs: bool,
    pub can_view_feeding: bool,
    pub can_edit_feeding: bool,
    pub can_view_inventory: bool,
    pub can_edit_inventory: bool,
    pub can_view_health: bool,
    pub can_edit_health: bool,
    pub can_view_customers: bool,
    pub can_edit_customers: bool,
    pub can_view_finance: bool,
    pub can_edit_finance: bool,
    pub can_view_sales: bool,
    pub can_edit_sales: bool,
    pub can_view_team: bool,
    /// `farms.country`: when set, it decides the currency (`getFarmMoney`).
    pub farm_country: Option<String>,
    /// `farm_settings.currency`, used when the farm has no country.
    pub settings_currency: Option<String>,
}

#[tauri::command]
pub fn session(state: State<'_, AppState>) -> Res<Session> {
    let local_only = state.open().as_ref().is_none_or(|o| o.account.is_none());
    with_store(&state, |store, ctx| {
        let user_name: String = store
            .conn()
            .query_row(
                "SELECT trim(coalesce(firstname, '') || ' ' || coalesce(surname, '')) FROM users WHERE id = ?1",
                [&ctx.user_id],
                |r| r.get(0),
            )
            .map_err(StoreError::from)?;
        let (farm_name, farm_country): (String, Option<String>) = store
            .conn()
            .query_row(
                "SELECT name, country FROM farms WHERE id = ?1",
                [&ctx.farm_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(StoreError::from)?;
        let settings_currency: Option<String> = store
            .conn()
            .query_row(
                r#"SELECT currency FROM farm_settings WHERE "farmId" = ?1"#,
                [&ctx.farm_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(StoreError::from)?;
        Ok(Session {
            local_only,
            farm_name,
            user_name,
            role: ctx.role.to_string(),
            can_view_houses: ctx.can(Module::Houses, Action::View),
            can_edit_houses: ctx.can(Module::Houses, Action::Edit),
            can_manage_houses: ctx.can_manage_houses(),
            can_view_flocks: ctx.can(Module::Batches, Action::View),
            can_edit_flocks: ctx.can(Module::Batches, Action::Edit),
            can_view_mortality: ctx.can(Module::Mortality, Action::View),
            can_edit_mortality: ctx.can(Module::Mortality, Action::Edit),
            can_view_eggs: ctx.can(Module::Eggs, Action::View),
            can_edit_eggs: ctx.can(Module::Eggs, Action::Edit),
            can_view_feeding: ctx.can(Module::Feeding, Action::View),
            can_edit_feeding: ctx.can(Module::Feeding, Action::Edit),
            can_view_inventory: ctx.can(Module::Inventory, Action::View),
            can_edit_inventory: ctx.can(Module::Inventory, Action::Edit),
            can_view_health: ctx.can(Module::Health, Action::View),
            can_edit_health: ctx.can(Module::Health, Action::Edit),
            can_view_customers: ctx.can(Module::Customers, Action::View),
            can_edit_customers: ctx.can(Module::Customers, Action::Edit),
            can_view_finance: ctx.can(Module::Finance, Action::View),
            can_edit_finance: ctx.can(Module::Finance, Action::Edit),
            can_view_sales: ctx.can(Module::Sales, Action::View),
            can_edit_sales: ctx.can(Module::Sales, Action::Edit),
            can_view_team: ctx.can(Module::Team, Action::View),
            farm_country,
            settings_currency,
        })
    })
}

/// Sync status for the status bar.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SyncStatus {
    /// The last try reached the server.
    pub online: bool,
    pub syncing: bool,
    pub outbox: OutboxCounts,
    pub last_synced_at: Option<String>,
    /// Why the last try did not finish.
    pub problem: Option<String>,
    /// The server is up, but this sign-in has run out: the password is needed again.
    pub needs_sign_in: bool,
    /// Some changes wait for the website to learn how to take them.
    pub waiting_for_update: bool,
    /// False until the farm has come from the server for the first time.
    pub loaded: bool,
    /// Records fetched so far during the first load.
    #[ts(type = "number")]
    pub loading: i64,
    /// Why records cannot be changed now.
    pub read_only: Option<String>,
}

#[tauri::command]
pub fn sync_status(state: State<'_, AppState>) -> Res<SyncStatus> {
    let now = state.sync.now();
    let local = state.open().as_ref().is_none_or(|o| o.account.is_none());
    with_store(&state, |store, ctx| {
        let kept = pl_store::sync::state(store.conn(), &ctx.farm_id)?;
        Ok(SyncStatus {
            online: now.online,
            syncing: now.syncing,
            outbox: pl_store::outbox::counts(store.conn(), &ctx.farm_id)?,
            last_synced_at: kept.last_synced_at,
            problem: now.problem,
            needs_sign_in: now.needs_sign_in,
            waiting_for_update: kept.blocked_by.is_some(),
            loaded: local || kept.cursor.is_some(),
            loading: kept.loading,
            read_only: store.read_only().map(str::to_owned),
        })
    })
}

#[tauri::command]
pub fn sync_now(state: State<'_, AppState>) {
    state.sync.wake(std::time::Duration::ZERO);
}

/// The changes the server refused, newest first.
#[tauri::command]
pub fn sync_issues(state: State<'_, AppState>) -> Res<Vec<pl_store::sync::SyncIssue>> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::sync::issues(store.conn(), &ctx.farm_id)?)
    })
}

#[tauri::command]
pub fn sync_issue_dismiss(state: State<'_, AppState>, mutation_id: String) -> Res<()> {
    with_store(&state, |store, _| {
        Ok(pl_store::sync::dismiss_issue(store.conn(), &mutation_id)?)
    })
}

// ---------------------------------------------------------------- houses

#[tauri::command]
pub fn houses_list(state: State<'_, AppState>) -> Res<Vec<HouseView>> {
    with_store(&state, |store, ctx| {
        Ok(views::houses(store.conn(), &ctx.farm_id)?)
    })
}

/// Add (no `id`) or edit a house.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HouseInput {
    pub id: Option<String>,
    pub name: String,
    #[ts(type = "number")]
    pub capacity: i64,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct Saved {
    pub id: String,
}

#[tauri::command]
pub fn house_save(state: State<'_, AppState>, input: HouseInput) -> Res<Saved> {
    with_store(&state, |store, ctx| {
        let (id, update) = match input.id {
            Some(id) => (id, true),
            None => (new_id(), false),
        };
        let args = HouseArgs {
            id: id.clone(),
            name: input.name,
            capacity: input.capacity,
            at: time::now(),
        };
        let m = if update {
            Mutation::HouseUpdate(args)
        } else {
            Mutation::HouseCreate(args)
        };
        store.run_mutation(ctx, m)?;
        Ok(Saved { id })
    })
}

#[tauri::command]
pub fn house_delete(state: State<'_, AppState>, id: String) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(ctx, Mutation::HouseDelete(HouseDeleteArgs { id }))?;
        Ok(())
    })
}

// ---------------------------------------------------------------- flocks

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct Choice {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LivestockCategory {
    pub value: String,
    pub label: String,
    /// Plural unit for count fields, e.g. "broilers".
    pub unit: String,
    pub breeds: Vec<Choice>,
}

/// The option lists the flock forms use (`LIVESTOCK_CATEGORY_OPTIONS`, breeds, ...).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LivestockCatalog {
    pub categories: Vec<LivestockCategory>,
    pub growth_targets: Vec<Choice>,
    pub statuses: Vec<Choice>,
}

fn choices(pairs: &[(&str, &str)]) -> Vec<Choice> {
    pairs
        .iter()
        .map(|(l, v)| Choice {
            label: (*l).into(),
            value: (*v).into(),
        })
        .collect()
}

#[tauri::command]
pub fn livestock_catalog() -> LivestockCatalog {
    LivestockCatalog {
        categories: LivestockType::ALL
            .iter()
            .map(|t| LivestockCategory {
                value: t.as_str().into(),
                label: t.category_label().into(),
                unit: livestock_unit(t.as_str()).into(),
                breeds: choices(t.breeds()),
            })
            .collect(),
        growth_targets: choices(&GROWTH_TARGET_OPTIONS),
        statuses: choices(&STATUS_OPTIONS),
    }
}

#[tauri::command]
pub fn flocks_list(state: State<'_, AppState>) -> Res<Vec<FlockView>> {
    with_store(&state, |store, ctx| {
        Ok(views::flocks(store.conn(), &ctx.farm_id)?)
    })
}

fn parse_type(value: &str) -> Res<LivestockType> {
    LivestockType::parse(value).ok_or_else(|| CommandError {
        message: "Choose the kind of livestock".into(),
        field: Some("type".into()),
    })
}

/// The "Add a flock" form.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FlockCreateInput {
    pub house_id: String,
    pub batch_name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub breed_type: String,
    #[ts(type = "number")]
    pub initial_count: i64,
    /// `YYYY-MM-DD`.
    pub arrival_date: String,
}

#[tauri::command]
pub fn flock_create(state: State<'_, AppState>, input: FlockCreateInput) -> Res<Saved> {
    let kind = parse_type(&input.kind)?;
    with_store(&state, |store, ctx| {
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::FlockCreate(FlockCreateArgs {
                id: id.clone(),
                house_id: input.house_id,
                batch_name: input.batch_name,
                kind,
                breed_type: input.breed_type,
                initial_count: input.initial_count,
                arrival_date: input.arrival_date,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

/// The "Edit unit" form.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FlockUpdateInput {
    pub id: String,
    pub house_id: String,
    pub batch_name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub breed_type: String,
    pub growth_target_override: String,
    #[ts(type = "number")]
    pub initial_count: i64,
    pub arrival_date: String,
    pub status: String,
}

#[tauri::command]
pub fn flock_update(state: State<'_, AppState>, input: FlockUpdateInput) -> Res<()> {
    let kind = parse_type(&input.kind)?;
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::FlockUpdate(FlockUpdateArgs {
                id: input.id,
                house_id: input.house_id,
                batch_name: input.batch_name,
                kind,
                breed_type: input.breed_type,
                growth_target_override: input.growth_target_override,
                initial_count: input.initial_count,
                arrival_date: input.arrival_date,
                status: input.status,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn flock_delete(state: State<'_, AppState>, id: String, reason: String) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::FlockDelete(FlockDeleteArgs {
                id,
                reason,
                delete_log_id: new_id(),
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

// ---------------------------------------------------------------- mortality, isolation

/// A cause and its details, for the "Why" selects.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MortalityReason {
    pub category: String,
    pub details: Vec<String>,
}

#[tauri::command]
pub fn mortality_reasons() -> Vec<MortalityReason> {
    MORTALITY_REASONS
        .iter()
        .map(|(category, details)| MortalityReason {
            category: (*category).into(),
            details: details.iter().map(|d| (*d).into()).collect(),
        })
        .collect()
}

#[tauri::command]
pub fn mortality_list(state: State<'_, AppState>) -> Res<Vec<MortalityLogView>> {
    with_store(&state, |store, ctx| {
        Ok(views::mortality_logs(store.conn(), &ctx.farm_id)?)
    })
}

#[tauri::command]
pub fn isolation_rooms_list(state: State<'_, AppState>) -> Res<Vec<IsolationRoomView>> {
    with_store(&state, |store, ctx| {
        Ok(views::isolation_rooms(store.conn(), &ctx.farm_id)?)
    })
}

/// "Log deaths" / "Isolate birds".
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthEventInput {
    pub batch_id: String,
    #[serde(rename = "type")]
    #[ts(type = "\"SICK\" | \"DEAD\"")]
    pub kind: String,
    #[ts(type = "number")]
    pub count: i64,
    pub isolation_room_id: Option<String>,
    pub category: String,
    pub sub_category: String,
    pub reason: String,
    /// `YYYY-MM-DD`; the flock page's quick log sends one, the other forms log now.
    #[serde(default)]
    #[ts(optional)]
    pub log_date: Option<String>,
}

fn head_counts(store: &pl_store::Store, ctx: &AuthContext, batch_id: &str) -> Res<(i64, i64)> {
    views::counts(store.conn(), &ctx.farm_id, batch_id)?
        .ok_or_else(|| CommandError::msg(mortality::BATCH_NOT_FOUND))
}

#[tauri::command]
pub fn health_event_log(state: State<'_, AppState>, input: HealthEventInput) -> Res<Saved> {
    let kind = HealthEventType::parse(&input.kind)
        .ok_or_else(|| CommandError::msg(mortality::LOG_FAILED))?;
    with_store(&state, |store, ctx| {
        let (current, _) = head_counts(store, ctx, &input.batch_id)?;
        let id = new_id();
        let args = HealthEventArgs {
            id: id.clone(),
            batch_id: input.batch_id,
            kind,
            count: input.count,
            isolation_room_id: input.isolation_room_id,
            category: input.category,
            sub_category: input.sub_category,
            reason: input.reason,
            log_date: input.log_date,
            at: time::now(),
        }
        .with_form_defaults();
        args.validate_form(current).map_err(ApplyError::from)?;
        store.run_mutation(ctx, Mutation::HealthEventLog(args))?;
        Ok(Saved { id })
    })
}

#[tauri::command]
pub fn isolation_return(state: State<'_, AppState>, batch_id: String, count: i64) -> Res<()> {
    with_store(&state, |store, ctx| {
        let (_, isolated) = head_counts(store, ctx, &batch_id)?;
        mortality::validate_isolation_count(count, isolated).map_err(ApplyError::from)?;
        store.run_mutation(
            ctx,
            Mutation::IsolationReturn(IsolationReturnArgs {
                batch_id,
                count,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn isolation_death(state: State<'_, AppState>, batch_id: String, count: i64) -> Res<()> {
    with_store(&state, |store, ctx| {
        let (_, isolated) = head_counts(store, ctx, &batch_id)?;
        mortality::validate_isolation_count(count, isolated).map_err(ApplyError::from)?;
        store.run_mutation(
            ctx,
            Mutation::IsolationDeath(IsolationDeathArgs {
                id: new_id(),
                batch_id,
                count,
                category: None,
                sub_category: None,
                reason: None,
                log_date: None,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

/// "Where did they die?" answered with Quarantine: the same details as
/// `health_event_log`, taken off the isolated birds.
#[tauri::command]
pub fn quarantine_death_log(state: State<'_, AppState>, input: HealthEventInput) -> Res<Saved> {
    with_store(&state, |store, ctx| {
        let (_, isolated) = head_counts(store, ctx, &input.batch_id)?;
        mortality::validate_isolation_count(input.count, isolated).map_err(ApplyError::from)?;
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::IsolationDeath(IsolationDeathArgs {
                id: id.clone(),
                batch_id: input.batch_id,
                count: input.count,
                category: Some(input.category),
                sub_category: Some(input.sub_category),
                reason: Some(input.reason),
                log_date: input.log_date,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

#[tauri::command]
pub fn isolation_room_create(
    state: State<'_, AppState>,
    name: String,
    capacity: i64,
) -> Res<Saved> {
    with_store(&state, |store, ctx| {
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::IsolationRoomCreate(IsolationRoomArgs {
                id: id.clone(),
                name,
                capacity,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

// ---------------------------------------------------------------- eggs

#[tauri::command]
pub fn egg_settings(state: State<'_, AppState>) -> Res<EggSettingsView> {
    with_store(&state, |store, ctx| {
        Ok(views::egg_settings(store.conn(), &ctx.farm_id)?)
    })
}

#[tauri::command]
pub fn egg_list(state: State<'_, AppState>) -> Res<Vec<EggLogView>> {
    with_store(&state, |store, ctx| {
        Ok(views::egg_logs(store.conn(), &ctx.farm_id)?)
    })
}

#[tauri::command]
pub fn egg_sales(state: State<'_, AppState>) -> Res<Vec<pl_store::sales::EggSaleView>> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::sales::egg_sales(store.conn(), &ctx.farm_id)?)
    })
}

/// What `EggForm` sends. `eggsCollected` is the good eggs.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EggInput {
    #[ts(type = "number")]
    pub eggs_collected: i64,
    #[ts(type = "number")]
    pub unusable_count: i64,
    pub quality_grade: Option<String>,
    pub is_sorted: bool,
    #[ts(type = "number")]
    pub small_count: i64,
    #[ts(type = "number")]
    pub medium_count: i64,
    #[ts(type = "number")]
    pub large_count: i64,
    /// `YYYY-MM-DD`.
    pub log_date: String,
}

impl From<EggInput> for EggCounts {
    fn from(i: EggInput) -> Self {
        EggCounts {
            eggs_collected: i.eggs_collected,
            unusable_count: i.unusable_count,
            quality_grade: i.quality_grade,
            is_sorted: i.is_sorted,
            small_count: i.small_count,
            medium_count: i.medium_count,
            large_count: i.large_count,
            log_date: i.log_date,
        }
    }
}

#[tauri::command]
pub fn egg_create(state: State<'_, AppState>, batch_id: String, input: EggInput) -> Res<Saved> {
    let counts = EggCounts::from(input);
    counts.validate_form().map_err(ApplyError::from)?;
    with_store(&state, |store, ctx| {
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::EggCreate(EggCreateArgs {
                id: id.clone(),
                batch_id,
                counts,
                new_category_id: new_id(),
                new_inventory_id: new_id(),
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

#[tauri::command]
pub fn egg_update(state: State<'_, AppState>, id: String, input: EggInput) -> Res<()> {
    let counts = EggCounts::from(input);
    counts.validate_form().map_err(ApplyError::from)?;
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::EggUpdate(EggUpdateArgs {
                id,
                counts,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn egg_delete(state: State<'_, AppState>, id: String, reason: String) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::EggDelete(EggDeleteArgs {
                id,
                reason,
                delete_log_id: new_id(),
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

// ---------------------------------------------------------------- feed

/// Everything the feed screen shows (`getFeedPageData`).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeedData {
    pub formulations: Vec<FormulationView>,
    /// Items with stock left, every category (the screen picks the feed ones).
    pub stock: Vec<StockItemView>,
    pub logs: Vec<FeedingLogView>,
    pub efficiency: Vec<FeedEfficiencyView>,
    /// Feed stages for a new mix.
    pub feed_types: Vec<Choice>,
}

#[tauri::command]
pub fn feed_data(state: State<'_, AppState>) -> Res<FeedData> {
    with_store(&state, |store, ctx| {
        let conn = store.conn();
        Ok(FeedData {
            formulations: views::formulations(conn, &ctx.farm_id)?,
            stock: views::stock_items(conn, &ctx.farm_id)?,
            logs: views::feeding_logs(conn, &ctx.farm_id)?,
            efficiency: views::feed_efficiency(conn, &ctx.farm_id)?,
            feed_types: FeedType::ALL
                .iter()
                .map(|t| Choice {
                    label: t.label().into(),
                    value: t.as_str().into(),
                })
                .collect(),
        })
    })
}

/// A decimal typed in a number field; anything unreadable counts as zero (`Number('')`).
fn quantity(text: &str) -> Quantity {
    Quantity::from_db_text(text.trim()).unwrap_or(Quantity::ZERO)
}

/// A stock item, from the stock screen's form or the feed screen's "Add
/// inventory item" form (which sends only the first four fields).
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StockItemInput {
    pub item_name: String,
    pub stock_level: String,
    pub unit: String,
    pub category: String,
    #[ts(optional)]
    #[serde(default)]
    pub cost_per_unit: Option<String>,
    #[ts(optional)]
    #[serde(default)]
    pub supplier_id: Option<String>,
    #[ts(optional)]
    #[serde(default)]
    pub usage_type: Option<String>,
    /// "full", "installments" or "none"; only when adding.
    #[ts(optional)]
    #[serde(default)]
    pub payment_plan: Option<String>,
    #[ts(optional)]
    #[serde(default)]
    pub amount_paid: Option<String>,
}

fn opt_quantity(text: Option<String>) -> Option<Quantity> {
    text.filter(|t| !t.trim().is_empty()).map(|t| quantity(&t))
}

#[tauri::command]
pub fn inventory_create(state: State<'_, AppState>, input: StockItemInput) -> Res<Saved> {
    with_store(&state, |store, ctx| {
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::InventoryCreate(InventoryCreateArgs {
                id: id.clone(),
                item_name: input.item_name,
                stock_level: quantity(&input.stock_level),
                unit: input.unit,
                category: Some(input.category),
                at: time::now(),
                cost_per_unit: opt_quantity(input.cost_per_unit),
                supplier_id: input.supplier_id.filter(|s| !s.is_empty()),
                usage_type: input.usage_type,
                payment_plan: input.payment_plan,
                amount_paid: opt_quantity(input.amount_paid),
                expense_id: Some(new_id()),
            }),
        )?;
        Ok(Saved { id })
    })
}

#[tauri::command]
pub fn inventory_update(state: State<'_, AppState>, id: String, input: StockItemInput) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::InventoryUpdate(InventoryUpdateArgs {
                id,
                item_name: input.item_name,
                stock_level: quantity(&input.stock_level),
                unit: input.unit,
                category: Some(input.category),
                cost_per_unit: opt_quantity(input.cost_per_unit),
                supplier_id: input.supplier_id.filter(|s| !s.is_empty()),
                usage_type: input.usage_type,
                expense_id: new_id(),
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn inventory_delete(state: State<'_, AppState>, id: String, reason: String) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::InventoryDelete(InventoryDeleteArgs {
                id,
                reason,
                delete_log_id: new_id(),
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

/// `getInventoryPageData('active' | 'used_up')`.
#[tauri::command]
pub fn inventory_page(state: State<'_, AppState>, used_up: bool) -> Res<InventoryPageView> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::inventory::inventory_page(
            store.conn(),
            &ctx.farm_id,
            used_up,
        )?)
    })
}

/// `getInventoryItemWithUsage`; nothing when the item is gone.
#[tauri::command]
pub fn inventory_usage(state: State<'_, AppState>, id: String) -> Res<Option<InventoryUsageView>> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::inventory::inventory_usage(
            store.conn(),
            &ctx.farm_id,
            &id,
        )?)
    })
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct IngredientInput {
    pub inventory_id: String,
    pub bags: String,
}

/// `FeedFormulationForm`.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FormulationInput {
    pub name: String,
    #[serde(rename = "type")]
    #[ts(type = "string")]
    pub kind: FeedType,
    pub ingredients: Vec<IngredientInput>,
}

#[tauri::command]
pub fn formulation_create(state: State<'_, AppState>, input: FormulationInput) -> Res<Saved> {
    let id = new_id();
    let args = FormulationCreateArgs {
        id: id.clone(),
        name: input.name,
        kind: input.kind,
        target_livestock: Some(LivestockType::PoultryBroiler.as_str().into()),
        ingredients: input
            .ingredients
            .into_iter()
            .map(|i| IngredientArgs {
                id: new_id(),
                inventory_id: i.inventory_id,
                quantity: quantity(&i.bags),
            })
            .collect(),
        at: time::now(),
    };
    args.validate_form().map_err(ApplyError::from)?;
    with_store(&state, |store, ctx| {
        store.run_mutation(ctx, Mutation::FormulationCreate(args))?;
        Ok(Saved { id })
    })
}

/// `FeedForm`: the source is a stock item or a mix.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeedingInput {
    pub batch_id: String,
    pub feed_type_id: Option<String>,
    pub formulation_id: Option<String>,
    pub amount_consumed: String,
    /// `YYYY-MM-DD`.
    pub log_date: String,
}

#[tauri::command]
pub fn feeding_create(state: State<'_, AppState>, input: FeedingInput) -> Res<Saved> {
    let amount = quantity(&input.amount_consumed);
    feed::validate_feeding_form(
        &input.batch_id,
        &input.feed_type_id,
        &input.formulation_id,
        amount,
    )
    .map_err(ApplyError::from)?;
    with_store(&state, |store, ctx| {
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::FeedingCreate(FeedingCreateArgs {
                id: id.clone(),
                batch_id: input.batch_id,
                feed_type_id: input.feed_type_id,
                formulation_id: input.formulation_id,
                amount_consumed: amount,
                log_date: input.log_date,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

#[tauri::command]
pub fn feeding_update(state: State<'_, AppState>, id: String, input: FeedingInput) -> Res<()> {
    let amount = quantity(&input.amount_consumed);
    feed::validate_feeding_form(
        &input.batch_id,
        &input.feed_type_id,
        &input.formulation_id,
        amount,
    )
    .map_err(ApplyError::from)?;
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::FeedingUpdate(FeedingUpdateArgs {
                id,
                feed_type_id: input.feed_type_id.filter(|s| !s.is_empty()),
                amount_consumed: amount,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn feeding_delete(state: State<'_, AppState>, id: String, reason: String) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::FeedingDelete(FeedingDeleteArgs {
                id,
                reason,
                delete_log_id: new_id(),
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

// ---------------------------------------------------------------- health schedules

/// Everything the health screen shows.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthData {
    pub schedules: HealthSchedulesView,
    pub inventory: HealthInventoryView,
}

#[tauri::command]
pub fn health_data(state: State<'_, AppState>) -> Res<HealthData> {
    with_store(&state, |store, ctx| {
        Ok(HealthData {
            schedules: views::health_schedules(store.conn(), &ctx.farm_id)?,
            inventory: views::health_inventory(store.conn(), &ctx.farm_id)?,
        })
    })
}

fn optional_quantity(text: &Option<String>) -> Option<Quantity> {
    text.as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .and_then(|t| Quantity::from_db_text(t).ok())
}

/// One staged row of `HealthScheduleManager` (`HealthScheduleInput`).
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthScheduleInput {
    #[serde(rename = "type")]
    #[ts(type = "\"VACCINATION\" | \"MEDICATION\"")]
    pub kind: ScheduleKind,
    pub batch_id: String,
    pub name: String,
    pub is_new_item: bool,
    /// `YYYY-MM-DD`.
    pub scheduled_date: String,
    pub status: String,
    pub usage_type: String,
    pub quantity: Option<String>,
    pub unit: Option<String>,
    pub notes: Option<String>,
}

#[tauri::command]
pub fn health_schedules_create(
    state: State<'_, AppState>,
    entries: Vec<HealthScheduleInput>,
) -> Res<()> {
    let entries = entries
        .into_iter()
        .map(|e| ScheduleEntry {
            id: new_id(),
            kind: e.kind,
            batch_id: e.batch_id,
            name: e.name,
            is_new_item: e.is_new_item,
            new_inventory_id: new_id(),
            scheduled_date: e.scheduled_date,
            status: e.status,
            usage_type: e.usage_type,
            quantity: optional_quantity(&e.quantity),
            unit: e.unit,
            notes: e.notes,
        })
        .collect();
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::HealthSchedulesCreate(SchedulesCreateArgs {
                entries,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

/// "Save to stock" on the health form.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthItemInput {
    #[serde(rename = "type")]
    #[ts(type = "\"VACCINATION\" | \"MEDICATION\"")]
    pub kind: ScheduleKind,
    pub name: String,
    pub usage_type: String,
    pub quantity: Option<String>,
    pub unit: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthItemSaved {
    /// The name as it is in stock, to select in the list.
    pub item_name: String,
    pub message: String,
}

#[tauri::command]
pub fn health_item_register(
    state: State<'_, AppState>,
    input: HealthItemInput,
) -> Res<HealthItemSaved> {
    let args = ItemRegisterArgs {
        id: new_id(),
        kind: input.kind,
        name: input.name,
        usage_type: input.usage_type,
        quantity: optional_quantity(&input.quantity),
        unit: input.unit,
        at: time::now(),
    };
    with_store(&state, |store, ctx| {
        // The same checks, in the same order, as the action before it looks for the name.
        health::authorize(ctx).map_err(ApplyError::from)?;
        let args = args.validate().map_err(ApplyError::from)?;
        if let Some(existing) = views::health_item_name(store.conn(), &ctx.farm_id, &args.name)? {
            return Ok(HealthItemSaved {
                message: health::item_exists(&existing),
                item_name: existing,
            });
        }
        let name = args.name.clone();
        store.run_mutation(ctx, Mutation::HealthItemRegister(args))?;
        Ok(HealthItemSaved {
            message: health::item_added(&name),
            item_name: name,
        })
    })
}

#[tauri::command]
pub fn health_schedule_status(
    state: State<'_, AppState>,
    kind: ScheduleKind,
    id: String,
    status: String,
) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::HealthScheduleStatus(StatusArgs {
                kind,
                id,
                status,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn health_schedule_delete(
    state: State<'_, AppState>,
    kind: ScheduleKind,
    id: String,
) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::HealthScheduleDelete(ScheduleDeleteArgs {
                kind,
                id,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

// ---------------------------------------------------------------- flock page

#[tauri::command(async)]
pub fn flock_detail(
    state: State<'_, AppState>,
    id: String,
) -> Res<Option<pl_store::detail::FlockDetailView>> {
    with_store(&state, |store, ctx| {
        let access = pl_store::detail::DetailAccess {
            edit_health: ctx.can(Module::Health, Action::Edit),
            view_finance: ctx.can(Module::Finance, Action::View),
            edit_finance: ctx.can(Module::Finance, Action::Edit),
        };
        Ok(pl_store::detail::flock_detail(
            store.conn(),
            &ctx.farm_id,
            &id,
            &time::now(),
            access,
        )?)
    })
}

/// Quick log: expense (`createExpense` with its shares in percent).
#[tauri::command]
pub fn expense_quick_log(state: State<'_, AppState>, input: ExpenseQuickInput) -> Res<Saved> {
    with_store(&state, |store, ctx| {
        let id = new_id();
        let allocations = allocation_inputs(input.allocations);
        store.run_mutation(
            ctx,
            Mutation::ExpenseCreate(ExpenseCreateArgs {
                id: id.clone(),
                amount: decimal_or_zero(&input.amount),
                category: input.category,
                description: Some(input.description).filter(|d| !d.is_empty()),
                reference: None,
                expense_date: Some(input.expense_date),
                supplier_id: None,
                allocation_mode: Some(AllocationMode::Percentage),
                allocation_ids: allocations.iter().map(|_| new_id()).collect(),
                allocations,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExpenseQuickInput {
    pub amount: String,
    pub category: String,
    pub description: String,
    /// The `datetime-local` value.
    pub expense_date: String,
    pub allocations: Vec<AllocationShare>,
}

/// Quick log: weight (`logWeight`).
#[tauri::command]
pub fn weight_log(
    state: State<'_, AppState>,
    batch_id: String,
    average_weight: String,
    log_date: String,
) -> Res<Saved> {
    let weight = Quantity::from_db_text(average_weight.trim())
        .map_err(|_| CommandError::msg(pl_domain::weight::LOG_FAILED))?;
    with_store(&state, |store, ctx| {
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::WeightLog(WeightLogArgs {
                id: id.clone(),
                batch_id,
                average_weight: weight,
                log_date,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

/// Quick log: deaths or sick birds. The web's quick form calls `logHealthEvent`
/// with no form checks of its own, so only the action's rules apply.
#[tauri::command]
pub fn health_event_quick_log(state: State<'_, AppState>, input: HealthEventInput) -> Res<Saved> {
    let kind = HealthEventType::parse(&input.kind)
        .ok_or_else(|| CommandError::msg(mortality::LOG_FAILED))?;
    with_store(&state, |store, ctx| {
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::HealthEventLog(HealthEventArgs {
                id: id.clone(),
                batch_id: input.batch_id,
                kind,
                count: input.count,
                isolation_room_id: input.isolation_room_id,
                category: input.category,
                sub_category: input.sub_category,
                reason: input.reason,
                log_date: input.log_date,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

/// Quick log: feeding from a stock item. Calls `createFeedingLog` straight, so
/// only the action's checks and messages apply.
#[tauri::command]
pub fn feeding_quick_log(
    state: State<'_, AppState>,
    batch_id: String,
    feed_type_id: String,
    amount_consumed: String,
    log_date: String,
) -> Res<Saved> {
    with_store(&state, |store, ctx| {
        let id = new_id();
        store.run_mutation(
            ctx,
            Mutation::FeedingCreate(FeedingCreateArgs {
                id: id.clone(),
                batch_id,
                feed_type_id: Some(feed_type_id),
                formulation_id: None,
                amount_consumed: quantity(&amount_consumed),
                log_date,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

// ---------------------------------------------------------------- customers and suppliers

fn partner_kind(kind: &str) -> Res<PartnerKind> {
    match kind {
        "CUSTOMER" => Ok(PartnerKind::Customer),
        "SUPPLIER" => Ok(PartnerKind::Supplier),
        _ => Err(CommandError::msg("Unknown partner type")),
    }
}

/// The cards: `getCustomerStats` or `getSupplierStats`.
#[tauri::command]
pub fn partners_list(state: State<'_, AppState>, kind: String) -> Res<Vec<PartnerStatView>> {
    let kind = partner_kind(&kind)?;
    with_store(&state, |store, ctx| {
        Ok(match kind {
            PartnerKind::Customer => {
                pl_store::partners::customer_stats(store.conn(), &ctx.farm_id)?
            }
            // `getSupplierStats` returns nothing without `customers.view`.
            PartnerKind::Supplier if !ctx.can(Module::Customers, Action::View) => Vec::new(),
            PartnerKind::Supplier => {
                pl_store::partners::supplier_stats(store.conn(), &ctx.farm_id)?
            }
        })
    })
}

#[tauri::command]
pub fn partner_statement(
    state: State<'_, AppState>,
    kind: String,
    id: String,
) -> Res<Option<StatementView>> {
    let kind = partner_kind(&kind)?;
    with_store(&state, |store, ctx| {
        Ok(match kind {
            PartnerKind::Customer => {
                pl_store::partners::customer_statement(store.conn(), &ctx.farm_id, &id)?
            }
            PartnerKind::Supplier => {
                pl_store::partners::supplier_statement(store.conn(), &ctx.farm_id, &id)?
            }
        })
    })
}

/// `PartnerForm`: every field as typed.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PartnerInput {
    pub name: String,
    pub phone: String,
    pub email: String,
    pub address: String,
    /// As typed; `Number(x) || 0`.
    pub balance_owed: String,
}

#[tauri::command]
pub fn partner_create(state: State<'_, AppState>, kind: String, input: PartnerInput) -> Res<Saved> {
    let kind = partner_kind(&kind)?;
    let balance = Money::from_db_text(input.balance_owed.trim()).unwrap_or(Money::ZERO);
    with_store(&state, |store, ctx| {
        let id = new_id();
        let args = PartnerCreateArgs {
            id: id.clone(),
            name: input.name,
            phone: input.phone,
            email: input.email,
            address: input.address,
            balance_owed: balance,
            at: time::now(),
        };
        let m = match kind {
            PartnerKind::Customer => Mutation::CustomerCreate(args),
            PartnerKind::Supplier => Mutation::SupplierCreate(args),
        };
        store.run_mutation(ctx, m)?;
        Ok(Saved { id })
    })
}

// ---------------------------------------------------------------- finance

/// Everything the Finance hub shows (finance `page.tsx`).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FinanceData {
    pub ledger: Vec<pl_store::finance::LedgerEntryView>,
    /// Asked about only when the person can edit finance.
    pub missing_cost_batches: Vec<pl_store::finance::MissingCostBatchView>,
    pub missing_health_costs: Vec<pl_store::finance::MissingCostHealthItemView>,
    /// For "Split across flocks" (`getActiveExpenseAllocationBatches`).
    pub allocation_batches: Vec<pl_store::finance::AllocationBatchView>,
}

/// The hub's data. Like the web page, it first backfills the purchase expense
/// of priced health stock that has none (`repairMissingHealthStockExpenses`).
#[tauri::command]
pub fn finance_data(state: State<'_, AppState>) -> Res<FinanceData> {
    with_store(&state, |store, ctx| {
        let can_edit = ctx.can(Module::Finance, Action::Edit);
        if can_edit {
            let todo =
                pl_store::finance::health_expense_repair_candidates(store.conn(), &ctx.farm_id)?;
            if !todo.is_empty() {
                store.run_mutation(
                    ctx,
                    Mutation::HealthExpenseRepair(HealthExpenseRepairArgs {
                        items: todo.into_iter().map(|id| (id, new_id())).collect(),
                        at: time::now(),
                    }),
                )?;
            }
        }
        let conn = store.conn();
        let farm = &ctx.farm_id;
        Ok(FinanceData {
            ledger: if ctx.can(Module::Finance, Action::View) {
                pl_store::finance::ledger(conn, farm)?
            } else {
                Vec::new()
            },
            missing_cost_batches: if can_edit {
                pl_store::finance::missing_cost_batches(conn, farm)?
            } else {
                Vec::new()
            },
            missing_health_costs: if can_edit {
                pl_store::finance::health_items_missing_cost(conn, farm)?
            } else {
                Vec::new()
            },
            allocation_batches: if can_edit {
                pl_store::finance::allocation_batches(conn, farm)?
            } else {
                Vec::new()
            },
        })
    })
}

/// One flock's share, as the split dialog sends it.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AllocationShare {
    pub batch_id: String,
    #[serde(default)]
    #[ts(optional)]
    pub percentage: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub amount: Option<String>,
}

fn decimal_or_zero(text: &str) -> Money {
    Money::from_db_text(text.trim()).unwrap_or(Money::ZERO)
}

fn allocation_inputs(rows: Vec<AllocationShare>) -> Vec<AllocationInput> {
    rows.into_iter()
        .map(|r| AllocationInput {
            batch_id: r.batch_id,
            percentage: r.percentage.as_deref().map(decimal_or_zero),
            amount: r.amount.as_deref().map(decimal_or_zero),
        })
        .collect()
}

fn allocation_mode(mode: Option<&str>) -> Option<AllocationMode> {
    match mode {
        Some("PERCENTAGE") => Some(AllocationMode::Percentage),
        Some("AMOUNT") => Some(AllocationMode::Amount),
        _ => None,
    }
}

/// The hub's "Add money in or out" form.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LedgerInput {
    /// REVENUE or EXPENSE.
    #[serde(rename = "type")]
    pub kind: String,
    pub category: String,
    pub amount: String,
    pub payment_status: String,
    pub payment_method: String,
    pub reference_num: String,
    /// The `datetime-local` value.
    pub transaction_date: String,
    pub description: String,
    #[serde(default)]
    #[ts(optional)]
    pub allocation_mode: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub allocations: Option<Vec<AllocationShare>>,
    /// The farm's currency, for the audit note.
    pub currency: String,
}

/// `createFinancialTransaction`: money out split across flocks becomes an
/// expense (`createExpense`); everything else is a ledger entry.
#[tauri::command]
pub fn ledger_create(state: State<'_, AppState>, input: LedgerInput) -> Res<Saved> {
    let amount = decimal_or_zero(&input.amount);
    let allocations = allocation_inputs(input.allocations.unwrap_or_default());
    let mode = allocation_mode(input.allocation_mode.as_deref());
    with_store(&state, |store, ctx| {
        if !ctx.can(Module::Finance, Action::Edit) {
            return Err(CommandError::msg(finance::LEDGER_UNAUTHORIZED));
        }
        if amount.0 <= Decimal::ZERO {
            return Err(CommandError::msg(finance::AMOUNT_POSITIVE));
        }
        if !allocations.is_empty() && mode.is_none() {
            return Err(CommandError::msg(finance::CHOOSE_LEDGER_MODE));
        }
        let id = new_id();
        let at = time::now();
        let optional = |s: &str| (!s.is_empty()).then(|| s.to_string());
        if !allocations.is_empty() && input.kind == "EXPENSE" {
            let payment_note = format!(
                "Payment: {} · {}",
                input.payment_method, input.payment_status
            );
            let description = [input.description.trim(), payment_note.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            let args = ExpenseCreateArgs {
                id: id.clone(),
                amount,
                category: finance::ledger_category_to_expense(&input.category).into(),
                description: Some(description),
                reference: optional(&input.reference_num),
                expense_date: optional(&input.transaction_date),
                supplier_id: None,
                allocation_mode: mode,
                allocation_ids: allocations.iter().map(|_| new_id()).collect(),
                allocations,
                at,
            };
            store.run_mutation(ctx, Mutation::ExpenseCreate(args))?;
            return Ok(Saved { id });
        }
        store.run_mutation(
            ctx,
            Mutation::LedgerCreate(LedgerCreateArgs {
                id: id.clone(),
                kind: input.kind,
                category: input.category,
                amount,
                payment_status: input.payment_status,
                payment_method: input.payment_method,
                reference_num: optional(&input.reference_num),
                transaction_date: optional(&input.transaction_date),
                description: optional(&input.description),
                allocation_mode: mode,
                allocations,
                currency: input.currency,
                audit_id: new_id(),
                at,
            }),
        )?;
        Ok(Saved { id })
    })
}

#[tauri::command]
pub fn ledger_settle(
    state: State<'_, AppState>,
    id: String,
    reference_num: String,
    currency: String,
) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::LedgerSettle(LedgerSettleArgs {
                id,
                reference_num: (!reference_num.is_empty()).then_some(reference_num),
                currency,
                audit_id: new_id(),
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn ledger_delete(state: State<'_, AppState>, id: String, reason: String) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::LedgerDelete(LedgerDeleteArgs {
                id,
                reason,
                delete_log_id: new_id(),
                audit_id: new_id(),
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

/// One "Other costs" line.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OtherCostInput {
    pub label: String,
    pub amount: String,
}

/// `MissingCostPrompt` → `updateBatchFinancials`.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BatchFinancialsInput {
    pub batch_id: String,
    /// Price for one × head count, as the prompt works it out.
    pub actual_cost: String,
    pub carriage_inward: String,
    pub other_expenses: Vec<OtherCostInput>,
}

#[tauri::command]
pub fn batch_financials(state: State<'_, AppState>, input: BatchFinancialsInput) -> Res<()> {
    let other: Vec<OtherCost> = input
        .other_expenses
        .into_iter()
        .map(|o| OtherCost {
            label: o.label,
            amount: decimal_or_zero(&o.amount),
        })
        .collect();
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::BatchFinancials(BatchFinancialsArgs {
                id: input.batch_id,
                actual_cost: decimal_or_zero(&input.actual_cost),
                carriage_inward: decimal_or_zero(&input.carriage_inward),
                expense_ids: (0..other.len() + 2).map(|_| new_id()).collect(),
                other_expenses: other,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

/// `setHealthItemCost`. As on the web, a price with nothing to bill is saved
/// but reported as an error.
#[tauri::command]
pub fn health_item_cost(
    state: State<'_, AppState>,
    inventory_id: String,
    cost_per_unit: String,
) -> Res<()> {
    let Ok(cost) = Money::from_db_text(cost_per_unit.trim()) else {
        return Err(CommandError::msg(finance::VALID_COST));
    };
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::HealthItemCost(HealthItemCostArgs {
                inventory_id: inventory_id.clone(),
                cost_per_unit: cost,
                expense_id: new_id(),
                at: time::now(),
            }),
        )?;
        if cost.0 > Decimal::ZERO {
            let (name, stock): (String, Option<String>) = store
                .conn()
                .query_row(
                    r#"SELECT "itemName", "stockLevel" FROM inventory WHERE id = ?1"#,
                    [&inventory_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(StoreError::from)?;
            let stock = stock
                .and_then(|s| Money::from_db_text(&s).ok())
                .unwrap_or(Money::ZERO);
            let qty = pl_store::apply_finance::health_billable_quantity(
                store.conn(),
                &ctx.farm_id,
                &name,
                stock.0,
            )
            .map_err(StoreError::from)?;
            if cost.0 * qty <= Decimal::ZERO {
                return Err(CommandError::msg(format!(
                    "Could not log expense for \"{name}\" — no stock or scheduled doses to price."
                )));
            }
        }
        Ok(())
    })
}

// ---------------------------------------------------------------- sales

/// Everything the sales screen shows (sales `page.tsx`).
#[tauri::command]
pub fn sales_data(state: State<'_, AppState>) -> Res<pl_store::sales::SalesPageView> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::sales::sales_page(store.conn(), ctx)?)
    })
}

/// One line of `SalesForm`, free units included in the quantity.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SaleItemInput {
    pub description: String,
    /// Crates for eggs.
    pub quantity: String,
    pub unit_price: String,
    #[serde(default)]
    #[ts(optional)]
    pub inventory_id: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub livestock_id: Option<String>,
    /// "fifo" or "batch".
    #[serde(default)]
    #[ts(optional)]
    pub egg_allocation_mode: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub egg_batch_id: Option<String>,
    pub line_discount_amount: String,
    /// "flat", "percent" or "item".
    pub line_discount_type: String,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OrderInput {
    #[serde(default)]
    #[ts(optional)]
    pub customer_id: Option<String>,
    pub discount_amount: String,
    pub total_cash_received: String,
    /// The `datetime-local` value.
    pub order_date: String,
    pub payment_method: String,
    pub payment_reference: String,
    pub payment_account_name: String,
    #[serde(default)]
    #[ts(optional)]
    pub complete_now: Option<bool>,
    pub currency: String,
    pub items: Vec<SaleItemInput>,
}

#[tauri::command]
pub fn order_create(state: State<'_, AppState>, input: OrderInput) -> Res<Saved> {
    with_store(&state, |store, ctx| {
        let id = new_id();
        let items = input
            .items
            .into_iter()
            .map(|i| SaleItemArgs {
                id: new_id(),
                description: i.description,
                quantity: decimal_or_zero(&i.quantity),
                unit_price: decimal_or_zero(&i.unit_price),
                inventory_id: i.inventory_id,
                livestock_id: i.livestock_id,
                egg_allocation_mode: i.egg_allocation_mode,
                egg_batch_id: i.egg_batch_id,
                egg_quantity_unit: EggUnit::Crate,
                line_discount_amount: decimal_or_zero(&i.line_discount_amount),
                line_discount_type: match i.line_discount_type.as_str() {
                    "percent" => DiscountType::Percent,
                    "item" => DiscountType::Item,
                    _ => DiscountType::Flat,
                },
            })
            .collect();
        store.run_mutation(
            ctx,
            Mutation::OrderCreate(OrderCreateArgs {
                id: id.clone(),
                audit_id: new_id(),
                customer_id: input.customer_id,
                discount_amount: decimal_or_zero(&input.discount_amount),
                total_cash_received: Some(decimal_or_zero(&input.total_cash_received)),
                order_date: Some(input.order_date),
                payment_method: input.payment_method,
                payment_reference: Some(input.payment_reference),
                payment_account_name: Some(input.payment_account_name),
                complete_now: input.complete_now,
                currency: input.currency,
                items,
                at: time::now(),
            }),
        )?;
        Ok(Saved { id })
    })
}

/// "Mark as completed" and "Cancel order".
#[tauri::command]
pub fn order_status(state: State<'_, AppState>, id: String, status: String) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::OrderStatus(OrderStatusArgs {
                id,
                status,
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn payment_record(
    state: State<'_, AppState>,
    customer_id: String,
    order_id: String,
    amount: String,
    payment_date: String,
) -> Res<()> {
    with_store(&state, |store, ctx| {
        store.run_mutation(
            ctx,
            Mutation::PaymentRecord(PaymentRecordArgs {
                customer_id,
                amount: decimal_or_zero(&amount),
                order_id: Some(order_id),
                payment_date: Some(payment_date),
                at: time::now(),
            }),
        )?;
        Ok(())
    })
}

/// The file a download is saved as: never outside `dir`, and never over
/// another file ("name (1).pdf", as a browser does).
fn free_path(dir: &std::path::Path, name: &str, ext: &str) -> std::path::PathBuf {
    let stem: String = name
        .strip_suffix(ext)
        .and_then(|n| n.strip_suffix('.'))
        .unwrap_or(name)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    path
}

/// The kind of file a report may be saved as, from its name. Nothing the
/// computer would run can be written this way.
fn report_extension(file_name: &str, data: &[u8]) -> Option<&'static str> {
    let ext = ["pdf", "doc", "csv"]
        .into_iter()
        .find(|ext| file_name.ends_with(&format!(".{ext}")))?;
    (ext != "pdf" || data.starts_with(b"%PDF-")).then_some(ext)
}

/// Saves a file the UI made (an invoice, a report) into the Downloads folder
/// and says where.
#[tauri::command]
pub fn download_save(app: tauri::AppHandle, file_name: String, data: Vec<u8>) -> Res<String> {
    use tauri::Manager;
    let failed = |e: String| {
        tracing::error!(error = %e, "saving a download failed");
        CommandError::msg("The file could not be saved to your Downloads folder.")
    };
    let ext = report_extension(&file_name, &data)
        .ok_or_else(|| failed("not a PDF, Word or CSV file".into()))?;
    let dir = app
        .path()
        .download_dir()
        .map_err(|e| failed(e.to_string()))?;
    let path = free_path(&dir, &file_name, ext);
    std::fs::write(&path, data).map_err(|e| failed(e.to_string()))?;
    Ok(path.display().to_string())
}

const WHATSAPP_SEND: &str = "https://web.whatsapp.com/send?";

/// Opens WhatsApp Web in the person's own browser. Only that address: the
/// window must not be able to open anything else.
#[tauri::command]
pub fn whatsapp_open(app: tauri::AppHandle, url: String) -> Res<()> {
    use tauri_plugin_opener::OpenerExt;
    if !url.starts_with(WHATSAPP_SEND) {
        return Err(CommandError::msg("That link cannot be opened."));
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| {
        tracing::error!(error = %e, "opening WhatsApp Web failed");
        CommandError::msg("Your browser could not be opened.")
    })
}

// ---------------------------------------------------------------- insight

/// The dashboard (`getDashboardStats`).
#[tauri::command(async)]
pub fn dashboard_data(state: State<'_, AppState>) -> Res<pl_store::dashboard::DashboardView> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::dashboard::dashboard(
            store.conn(),
            ctx,
            &time::now(),
        )?)
    })
}

/// Every flock's performance, for the reports and comparison pages.
#[tauri::command(async)]
pub fn batch_reports(state: State<'_, AppState>) -> Res<pl_store::analytics::BatchReportsView> {
    with_store(&state, |store, ctx| {
        if !ctx.can(Module::Batches, Action::View) {
            return Err(CommandError::msg("Unauthorized"));
        }
        Ok(pl_store::analytics::batch_reports(
            store.conn(),
            &ctx.farm_id,
            &time::now(),
            ctx.can(Module::Finance, Action::View),
        )?)
    })
}

#[tauri::command]
pub fn egg_stats(state: State<'_, AppState>) -> Res<pl_store::analytics::EggStatsView> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::analytics::egg_stats(store.conn(), &ctx.farm_id)?)
    })
}

#[tauri::command]
pub fn feed_stats(state: State<'_, AppState>) -> Res<pl_store::analytics::FeedStatsView> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::analytics::feed_stats(store.conn(), &ctx.farm_id)?)
    })
}

/// Every live order, newest first, for sales analytics.
#[tauri::command(async)]
pub fn sales_history(state: State<'_, AppState>) -> Res<Vec<pl_store::sales::OrderView>> {
    with_store(&state, |store, ctx| {
        if !ctx.can(Module::Sales, Action::View) {
            return Err(CommandError::msg("Unauthorized"));
        }
        Ok(pl_store::sales::orders(store.conn(), &ctx.farm_id, None)?)
    })
}

/// The farm's figures for a period. Both dates are `YYYY-MM-DD`, inclusive.
#[tauri::command(async)]
pub fn farm_report(
    state: State<'_, AppState>,
    start_date: String,
    end_date: String,
) -> Res<pl_store::reports::FarmReportView> {
    with_store(&state, |store, ctx| {
        if !ctx.can(Module::Finance, Action::View) {
            return Err(CommandError::msg("Unauthorized"));
        }
        let (Some(start), Some(end)) = (
            time::date_input_to_timestamp(&start_date),
            time::date_input_to_timestamp(&end_date),
        ) else {
            return Err(CommandError::msg("Pick a start and an end date."));
        };
        Ok(pl_store::reports::farm_report(
            store.conn(),
            &ctx.farm_id,
            &start,
            &end,
        )?)
    })
}

// ---------------------------------------------------------------- settings and records

fn owners_and_managers(ctx: &AuthContext) -> Res<()> {
    if pl_store::admin::can_open_audit(ctx) {
        Ok(())
    } else {
        Err(CommandError::msg("Unauthorized"))
    }
}

#[tauri::command]
pub fn settings_data(state: State<'_, AppState>) -> Res<pl_store::admin::SettingsView> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::admin::settings(store.conn(), ctx)?)
    })
}

#[tauri::command]
pub fn farm_update(
    state: State<'_, AppState>,
    name: String,
    location: String,
    capacity: i64,
) -> Res<()> {
    run(
        &state,
        Mutation::FarmUpdate(FarmUpdateArgs {
            name,
            location,
            capacity,
            at: time::now(),
        }),
    )
}

/// The UI holds the country list, so it sends the country's currency along.
#[tauri::command]
pub fn farm_country(state: State<'_, AppState>, country: String, currency: String) -> Res<()> {
    run(
        &state,
        Mutation::FarmCountry(FarmCountryArgs {
            country,
            currency,
            settings_id: new_id(),
            at: time::now(),
        }),
    )
}

/// One section of the farm's settings; what is left out stays as it is.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FarmSettingsInput {
    #[ts(optional)]
    #[serde(default)]
    pub egg_record_reminder_time: Option<String>,
    #[ts(optional)]
    #[serde(default)]
    pub feed_record_reminder_time: Option<String>,
    #[ts(optional)]
    #[serde(default)]
    pub default_egg_unit: Option<String>,
    #[ts(optional)]
    #[serde(default)]
    pub allow_egg_unit_change: Option<bool>,
    #[ts(optional)]
    #[serde(default)]
    pub default_egg_sort_mode: Option<String>,
    #[ts(optional)]
    #[serde(default)]
    pub allow_egg_sort_mode_change: Option<bool>,
}

#[tauri::command]
pub fn farm_settings_update(state: State<'_, AppState>, input: FarmSettingsInput) -> Res<()> {
    run(
        &state,
        Mutation::FarmSettings(FarmSettingsArgs {
            settings_id: new_id(),
            egg_record_reminder_time: input.egg_record_reminder_time,
            feed_record_reminder_time: input.feed_record_reminder_time,
            default_egg_unit: input.default_egg_unit,
            allow_egg_unit_change: input.allow_egg_unit_change,
            default_egg_sort_mode: input.default_egg_sort_mode,
            allow_egg_sort_mode_change: input.allow_egg_sort_mode_change,
            at: time::now(),
        }),
    )
}

#[tauri::command]
pub fn sales_settings_update(
    state: State<'_, AppState>,
    allow_batch_override: bool,
    allow_worker_discounts: bool,
    default_discount_type: String,
) -> Res<()> {
    run(
        &state,
        Mutation::SalesSettings(SalesSettingsArgs {
            settings_id: new_id(),
            allow_batch_override,
            allow_worker_discounts,
            default_discount_type: DiscountType::from_setting(Some(&default_discount_type)),
            at: time::now(),
        }),
    )
}

#[tauri::command]
pub fn reorder_level_update(
    state: State<'_, AppState>,
    id: String,
    reorder_level: String,
) -> Res<()> {
    run(
        &state,
        Mutation::ReorderLevel(ReorderLevelArgs {
            id,
            reorder_level: decimal_or_zero(&reorder_level),
            at: time::now(),
        }),
    )
}

#[tauri::command]
pub fn trash_list(state: State<'_, AppState>) -> Res<Vec<TrashItem>> {
    with_store(&state, |store, ctx| {
        owners_and_managers(ctx)?;
        Ok(pl_store::admin::trash(store.conn(), &ctx.farm_id)?)
    })
}

/// Takes a record out of the trash. Deaths stay deleted, as on the web.
#[tauri::command]
pub fn trash_restore(state: State<'_, AppState>, kind: RestoreKind, id: String) -> Res<()> {
    let at = time::now();
    let args = RestoreArgs {
        id: id.clone(),
        at: at.clone(),
    };
    run(
        &state,
        match kind {
            RestoreKind::Batches => Mutation::FlockRestore(FlockRestoreArgs { id, at }),
            RestoreKind::EggProduction => Mutation::EggRestore(args),
            RestoreKind::FeedingLogs => Mutation::FeedingRestore(args),
            RestoreKind::Expenses => Mutation::ExpenseRestore(args),
            RestoreKind::Orders => Mutation::OrderRestore(args),
            RestoreKind::Inventory => Mutation::InventoryRestore(args),
        },
    )
}

/// The kinds of record that can be restored.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RestoreKind {
    Batches,
    EggProduction,
    FeedingLogs,
    Expenses,
    Orders,
    Inventory,
}

#[tauri::command]
pub fn audit_data(state: State<'_, AppState>) -> Res<pl_store::admin::AuditView> {
    with_store(&state, |store, ctx| {
        owners_and_managers(ctx)?;
        Ok(pl_store::admin::audit(store.conn(), &ctx.farm_id)?)
    })
}

#[tauri::command]
pub fn profile_data(state: State<'_, AppState>) -> Res<pl_store::admin::ProfileView> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::admin::profile(store.conn(), ctx)?)
    })
}

#[tauri::command]
pub fn profile_update(
    state: State<'_, AppState>,
    firstname: String,
    middle_name: String,
    surname: String,
) -> Res<()> {
    run(
        &state,
        Mutation::ProfileUpdate(ProfileUpdateArgs {
            firstname,
            middle_name,
            surname,
            at: time::now(),
        }),
    )
}

#[tauri::command]
pub fn team_list(state: State<'_, AppState>) -> Res<Vec<pl_store::admin::TeamMemberView>> {
    with_store(&state, |store, ctx| {
        if !ctx.can(Module::Team, Action::View) {
            return Err(CommandError::msg("Unauthorized"));
        }
        Ok(pl_store::admin::team(store.conn(), &ctx.farm_id)?)
    })
}

#[tauri::command]
pub fn inbox_data(state: State<'_, AppState>) -> Res<pl_store::admin::InboxView> {
    with_store(&state, |store, ctx| {
        Ok(pl_store::admin::alerts(store.conn(), ctx, &time::now())?)
    })
}

/// "Download my data": a JSON file in the Downloads folder.
#[tauri::command(async)]
pub fn data_export(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<String> {
    use tauri::Manager;
    let failed = |e: String| {
        tracing::error!(error = %e, "exporting the data failed");
        CommandError::msg("Your data could not be saved to your Downloads folder.")
    };
    let now = time::now();
    let data = with_store(&state, |store, ctx| {
        Ok(pl_store::admin::export(store.conn(), ctx, &now)?)
    })?;
    let dir = app
        .path()
        .download_dir()
        .map_err(|e| failed(e.to_string()))?;
    let name = format!("poultry-ledger-export-{}", time::day_key(&now));
    let path = free_path(&dir, &name, "json");
    std::fs::write(&path, format!("{data:#}")).map_err(|e| failed(e.to_string()))?;
    Ok(path.display().to_string())
}

// ---------------------------------------------------------------- backups and problems

/// A backup holds every record of the farm, so only its owner handles them.
fn farm_owner(state: &State<'_, AppState>) -> Res<()> {
    with_store(state, |_, ctx| {
        if ctx.is_farm_owner {
            Ok(())
        } else {
            Err(CommandError::msg("Only the farm owner can do this."))
        }
    })
}

#[tauri::command]
pub fn backups_list(state: State<'_, AppState>) -> Res<Vec<pl_store::backup::BackupFile>> {
    farm_owner(&state)?;
    Ok(pl_store::backup::list(
        &state.backups_dir().ok_or_else(signed_out)?,
    ))
}

fn backup_dialog(app: &tauri::AppHandle) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog()
        .file()
        .add_filter("Poultry Ledger backup", &["sqlite"])
}

/// Asks where, and saves a full copy there. None when the person cancels.
/// Async, so the file window does not freeze the app.
#[tauri::command(async)]
pub fn backup_save(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<Option<String>> {
    farm_owner(&state)?;
    let name = format!(
        "poultry-ledger-backup-{}.sqlite",
        time::day_key(&time::now())
    );
    let Some(path) = backup_dialog(&app)
        .set_title("Save a backup")
        .set_file_name(name)
        .blocking_save_file()
        .and_then(|p| p.into_path().ok())
    else {
        return Ok(None);
    };
    if path.starts_with(&state.data_dir) {
        return Err(CommandError::msg(
            "Choose another folder, such as a USB drive. This one belongs to the app.",
        ));
    }
    with_store(&state, |store, _| {
        pl_store::backup::copy_to(store.conn(), &path).map_err(|e| {
            tracing::error!(error = %e, "saving a backup failed");
            CommandError::msg("The backup could not be saved there. Try another folder.")
        })
    })?;
    Ok(Some(path.display().to_string()))
}

/// A backup file the person chose, before they decide to restore it.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PickedBackup {
    pub file: String,
    pub contents: pl_store::backup::BackupContents,
}

#[tauri::command(async)]
pub fn backup_pick(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<Option<PickedBackup>> {
    farm_owner(&state)?;
    let Some(path) = backup_dialog(&app)
        .set_title("Choose a backup")
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
    else {
        return Ok(None);
    };
    let contents = pl_store::backup::inspect(&path, &state.backups_dir().ok_or_else(signed_out)?)?;
    let account = state.open().as_ref().and_then(|o| o.account.clone());
    if account.is_some() && account != contents.user_id {
        return Err(CommandError::msg(
            "This backup belongs to another account, or was made without one.",
        ));
    }
    let file = path.display().to_string();
    *picked(&state) = Some(path);
    Ok(Some(PickedBackup { file, contents }))
}

fn picked<'a>(
    state: &'a State<'_, AppState>,
) -> std::sync::MutexGuard<'a, Option<std::path::PathBuf>> {
    state
        .picked_backup
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Replaces everything with a backup: one of the automatic copies by name, or
/// the file just picked. The app must be restarted afterwards.
#[tauri::command(async)]
pub fn backup_restore(state: State<'_, AppState>, name: Option<String>) -> Res<()> {
    farm_owner(&state)?;
    let dir = state.backups_dir().ok_or_else(signed_out)?;
    let source = match name {
        Some(name) => pl_store::backup::listed(&dir, &name),
        None => picked(&state).take(),
    }
    .ok_or_else(|| CommandError::msg("That backup is no longer there."))?;
    with_store(&state, |store, _| {
        store
            .restore(&source, &dir, &time::now())
            .map_err(|e| match e {
                StoreError::NotABackup | StoreError::TooNew => CommandError::from(e),
                e => {
                    tracing::error!(error = %e, "restoring a backup failed");
                    CommandError::msg(
                        "The backup could not be restored. Your records are unchanged.",
                    )
                }
            })
    })?;
    tracing::info!(source = %source.display(), "restored a backup");
    Ok(())
}

#[tauri::command]
pub fn app_restart(app: tauri::AppHandle) {
    app.restart();
}

/// Shows the folder with the log and crash files.
#[tauri::command]
pub fn logs_open(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(state.logs_dir().display().to_string(), None::<&str>)
        .map_err(|e| {
            tracing::error!(error = %e, "opening the log folder failed");
            CommandError::msg("The folder could not be opened.")
        })
}

/// An error in the window, for the log file.
#[tauri::command]
pub fn ui_error_log(message: String) {
    let short: String = message.chars().take(4000).collect();
    tracing::error!(target: "ui", "{short}");
}

#[cfg(test)]
mod tests {
    use super::{free_path, report_extension};

    #[test]
    fn downloads_stay_in_the_folder_and_keep_older_files() {
        let dir = std::env::temp_dir().join(format!("pl-download-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = free_path(&dir, "HL-2026-000123_Ama.pdf", "pdf");
        assert_eq!(first, dir.join("HL-2026-000123_Ama.pdf"));
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(
            free_path(&dir, "HL-2026-000123_Ama.pdf", "pdf"),
            dir.join("HL-2026-000123_Ama (1).pdf")
        );
        assert_eq!(
            free_path(&dir, "egg-sales-2026-12-22.csv", "csv"),
            dir.join("egg-sales-2026-12-22.csv")
        );
        let odd = free_path(&dir, "..\\..\\evil/../x.exe", "pdf");
        assert_eq!(odd.parent(), Some(dir.as_path()));
        assert_eq!(odd.extension().unwrap(), "pdf");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_documents_can_be_saved() {
        assert_eq!(report_extension("a.pdf", b"%PDF-1.3"), Some("pdf"));
        assert_eq!(report_extension("a.pdf", b"MZ"), None);
        assert_eq!(report_extension("a.csv", b"Date"), Some("csv"));
        assert_eq!(report_extension("a.doc", b"<html>"), Some("doc"));
        assert_eq!(report_extension("a.exe", b"MZ"), None);
        assert_eq!(report_extension("a.csv.bat", b"x"), None);
    }
}
