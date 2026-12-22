//! Applies a mutation to the local tables. Deterministic: ids and timestamps
//! come from the args, so replaying a pending mutation after a pull gives the
//! same rows. Rules and messages follow the web server actions.

use crate::apply_admin as adm;
use crate::apply_finance as fin;
use crate::apply_inventory as inv;
use crate::apply_sales as sales;
use crate::health;
use pl_domain::access::AuthContext;
use pl_domain::eggs::{self, EggCreateArgs, EggDeleteArgs, EggUpdateArgs};
use pl_domain::feed::{
    self, FeedingCreateArgs, FeedingDeleteArgs, FeedingUpdateArgs, FormulationCreateArgs,
};
use pl_domain::flock::{self, FlockCreateArgs, FlockDeleteArgs, FlockRestoreArgs, FlockUpdateArgs};
use pl_domain::health::{
    self as health_rules, ItemRegisterArgs, ScheduleDeleteArgs, SchedulesCreateArgs, StatusArgs,
};
use pl_domain::house::{self, HouseArgs, HouseDeleteArgs};
use pl_domain::mortality::{
    self, HealthEventArgs, HealthEventType, IsolationDeathArgs, IsolationReturnArgs,
    IsolationRoomArgs,
};
use pl_domain::partner::{self, PartnerCreateArgs, PartnerKind};
use pl_domain::settings::Restorable;
use pl_domain::weight::{self, WeightLogArgs};
use pl_domain::{time, DomainError, Money, Mutation};
use rusqlite::{params, OptionalExtension, Transaction};
use serde_json::{json, Value};

/// Why a mutation could not be applied.
#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, ApplyError>;

/// Runs SQL; any database error becomes the web's generic message for that action.
pub(crate) fn or_fail<T>(r: rusqlite::Result<T>, message: &str) -> Result<T> {
    r.map_err(|e| {
        tracing::warn!(error = %e, "{message}");
        DomainError::failed(message).into()
    })
}

/// Validates, checks permission and applies. Returns the mutation as it
/// should be stored (normalised args).
pub fn apply(tx: &Transaction<'_>, ctx: &AuthContext, m: Mutation) -> Result<Mutation> {
    Ok(match m {
        Mutation::HouseCreate(a) => Mutation::HouseCreate(house_create(tx, ctx, a)?),
        Mutation::HouseUpdate(a) => Mutation::HouseUpdate(house_update(tx, ctx, a)?),
        Mutation::HouseDelete(a) => Mutation::HouseDelete(house_delete(tx, ctx, a)?),
        Mutation::FlockCreate(a) => Mutation::FlockCreate(flock_create(tx, ctx, a)?),
        Mutation::FlockUpdate(a) => Mutation::FlockUpdate(flock_update(tx, ctx, a)?),
        Mutation::FlockDelete(a) => Mutation::FlockDelete(flock_delete(tx, ctx, a)?),
        Mutation::FlockRestore(a) => Mutation::FlockRestore(flock_restore(tx, ctx, a)?),
        Mutation::HealthEventLog(a) => Mutation::HealthEventLog(health_event_log(tx, ctx, a)?),
        Mutation::IsolationReturn(a) => Mutation::IsolationReturn(isolation_return(tx, ctx, a)?),
        Mutation::IsolationDeath(a) => Mutation::IsolationDeath(isolation_death(tx, ctx, a)?),
        Mutation::IsolationRoomCreate(a) => {
            Mutation::IsolationRoomCreate(isolation_room_create(tx, ctx, a)?)
        }
        Mutation::EggCreate(a) => Mutation::EggCreate(egg_create(tx, ctx, a)?),
        Mutation::EggUpdate(a) => Mutation::EggUpdate(egg_update(tx, ctx, a)?),
        Mutation::EggDelete(a) => Mutation::EggDelete(egg_delete(tx, ctx, a)?),
        Mutation::InventoryCreate(a) => {
            Mutation::InventoryCreate(inv::inventory_create(tx, ctx, a)?)
        }
        Mutation::InventoryUpdate(a) => {
            Mutation::InventoryUpdate(inv::inventory_update(tx, ctx, a)?)
        }
        Mutation::InventoryDelete(a) => {
            Mutation::InventoryDelete(inv::inventory_delete(tx, ctx, a)?)
        }
        Mutation::FormulationCreate(a) => {
            Mutation::FormulationCreate(formulation_create(tx, ctx, a)?)
        }
        Mutation::FeedingCreate(a) => Mutation::FeedingCreate(feeding_create(tx, ctx, a)?),
        Mutation::FeedingUpdate(a) => Mutation::FeedingUpdate(feeding_update(tx, ctx, a)?),
        Mutation::FeedingDelete(a) => Mutation::FeedingDelete(feeding_delete(tx, ctx, a)?),
        Mutation::HealthSchedulesCreate(a) => {
            Mutation::HealthSchedulesCreate(schedules_create(tx, ctx, a)?)
        }
        Mutation::HealthItemRegister(a) => {
            Mutation::HealthItemRegister(health_item_register(tx, ctx, a)?)
        }
        Mutation::HealthScheduleStatus(a) => {
            Mutation::HealthScheduleStatus(schedule_status(tx, ctx, a)?)
        }
        Mutation::HealthScheduleDelete(a) => {
            Mutation::HealthScheduleDelete(schedule_delete(tx, ctx, a)?)
        }
        Mutation::WeightLog(a) => Mutation::WeightLog(weight_log(tx, ctx, a)?),
        Mutation::CustomerCreate(a) => {
            Mutation::CustomerCreate(partner_create(tx, ctx, PartnerKind::Customer, a)?)
        }
        Mutation::SupplierCreate(a) => {
            Mutation::SupplierCreate(partner_create(tx, ctx, PartnerKind::Supplier, a)?)
        }
        Mutation::ExpenseCreate(a) => Mutation::ExpenseCreate(fin::expense_create(tx, ctx, a)?),
        Mutation::LedgerCreate(a) => Mutation::LedgerCreate(fin::ledger_create(tx, ctx, a)?),
        Mutation::LedgerSettle(a) => Mutation::LedgerSettle(fin::ledger_settle(tx, ctx, a)?),
        Mutation::LedgerDelete(a) => Mutation::LedgerDelete(fin::ledger_delete(tx, ctx, a)?),
        Mutation::BatchFinancials(a) => {
            Mutation::BatchFinancials(fin::batch_financials(tx, ctx, a)?)
        }
        Mutation::HealthItemCost(a) => Mutation::HealthItemCost(fin::health_item_cost(tx, ctx, a)?),
        Mutation::HealthExpenseRepair(a) => {
            Mutation::HealthExpenseRepair(fin::health_expense_repair(tx, ctx, a)?)
        }
        Mutation::OrderCreate(a) => Mutation::OrderCreate(sales::order_create(tx, ctx, a)?),
        Mutation::OrderStatus(a) => Mutation::OrderStatus(sales::order_status(tx, ctx, a)?),
        Mutation::PaymentRecord(a) => Mutation::PaymentRecord(sales::payment_record(tx, ctx, a)?),
        Mutation::EggRestore(a) => {
            Mutation::EggRestore(adm::restore(tx, ctx, Restorable::Eggs, a)?)
        }
        Mutation::FeedingRestore(a) => {
            Mutation::FeedingRestore(adm::restore(tx, ctx, Restorable::Feeding, a)?)
        }
        Mutation::ExpenseRestore(a) => {
            Mutation::ExpenseRestore(adm::restore(tx, ctx, Restorable::Expense, a)?)
        }
        Mutation::OrderRestore(a) => {
            Mutation::OrderRestore(adm::restore(tx, ctx, Restorable::Order, a)?)
        }
        Mutation::InventoryRestore(a) => {
            Mutation::InventoryRestore(adm::restore(tx, ctx, Restorable::Inventory, a)?)
        }
        Mutation::FarmUpdate(a) => Mutation::FarmUpdate(adm::farm_update(tx, ctx, a)?),
        Mutation::FarmCountry(a) => Mutation::FarmCountry(adm::farm_country(tx, ctx, a)?),
        Mutation::FarmSettings(a) => Mutation::FarmSettings(adm::farm_settings(tx, ctx, a)?),
        Mutation::SalesSettings(a) => Mutation::SalesSettings(adm::sales_settings(tx, ctx, a)?),
        Mutation::ReorderLevel(a) => Mutation::ReorderLevel(adm::reorder_level(tx, ctx, a)?),
        Mutation::ProfileUpdate(a) => Mutation::ProfileUpdate(adm::profile_update(tx, ctx, a)?),
    })
}

fn house_create(tx: &Transaction<'_>, ctx: &AuthContext, a: HouseArgs) -> Result<HouseArgs> {
    house::authorize(ctx)?;
    house::validate(&a)?;
    or_fail(
        tx.execute(
            r#"INSERT INTO houses (id, "farmId", name, capacity, "userId", "createdAt", "updatedAt")
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)"#,
            params![a.id, ctx.farm_id, a.name, a.capacity, ctx.user_id, a.at],
        ),
        house::CREATE_FAILED,
    )?;
    Ok(a)
}

fn house_update(tx: &Transaction<'_>, ctx: &AuthContext, a: HouseArgs) -> Result<HouseArgs> {
    house::authorize(ctx)?;
    house::validate(&a)?;
    let n = or_fail(
        tx.execute(
            r#"UPDATE houses SET name = ?3, capacity = ?4, "updatedAt" = ?5
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id, a.name, a.capacity, a.at],
        ),
        house::UPDATE_FAILED,
    )?;
    if n == 0 {
        return Err(DomainError::failed(house::UPDATE_FAILED).into());
    }
    Ok(a)
}

fn house_delete(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: HouseDeleteArgs,
) -> Result<HouseDeleteArgs> {
    house::authorize(ctx)?;
    // A house that still has units (even deleted ones) cannot go: the
    // batches -> houses foreign key refuses, as Postgres does on the web.
    let n = or_fail(
        tx.execute(
            r#"DELETE FROM houses WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id],
        ),
        house::DELETE_FAILED,
    )?;
    if n == 0 {
        return Err(DomainError::failed(house::DELETE_FAILED).into());
    }
    Ok(a)
}

fn flock_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FlockCreateArgs,
) -> Result<FlockCreateArgs> {
    flock::authorize(ctx)?;
    let a = a.validate()?;
    let arrival = time::date_input_to_timestamp(&a.arrival_date).expect("validated");
    or_fail(
        tx.execute(
            r#"INSERT INTO batches (id, "houseId", "farmId", "breedType", type, "batchName",
                   "initialCount", "currentCount", "arrivalDate", status, "userId", "createdAt", "updatedAt")
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, 'active', ?9, ?10, ?10)"#,
            params![
                a.id,
                a.house_id,
                ctx.farm_id,
                a.breed_type,
                a.kind.as_str(),
                a.effective_name(),
                a.initial_count,
                arrival,
                ctx.user_id,
                a.at
            ],
        ),
        flock::CREATE_FAILED,
    )?;
    Ok(a)
}

fn flock_update(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FlockUpdateArgs,
) -> Result<FlockUpdateArgs> {
    flock::authorize(ctx)?;
    let a = a.validate()?;
    let existing: Option<(i64, i64)> = tx
        .query_row(
            r#"SELECT "initialCount", "currentCount" FROM batches WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (old_initial, old_current) =
        existing.ok_or_else(|| DomainError::failed(flock::NOT_FOUND))?;
    let current = flock::synced_current_count(old_initial, old_current, a.initial_count);
    let arrival = time::date_input_to_timestamp(&a.arrival_date).expect("validated");
    or_fail(
        tx.execute(
            r#"UPDATE batches SET "houseId" = ?3, "batchName" = ?4, "breedType" = ?5, type = ?6,
                   "growthTargetOverride" = ?7, "initialCount" = ?8, "currentCount" = ?9,
                   "arrivalDate" = ?10, status = ?11, "updatedAt" = ?12
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![
                a.id,
                ctx.farm_id,
                a.house_id,
                a.batch_name,
                a.breed_type,
                a.kind.as_str(),
                a.growth_target_override,
                a.initial_count,
                current,
                arrival,
                a.status,
                a.at
            ],
        ),
        "Failed to update batch",
    )?;
    Ok(a)
}

/// The row as `JSON.stringify(existing)` would write it: Prisma field names.
fn batch_json(tx: &Transaction<'_>, id: &str, farm_id: &str) -> rusqlite::Result<Option<Value>> {
    tx.query_row(
        r#"SELECT id, status, "arrivalDate", "breedType", "createdAt", "currentCount", "houseId",
                  "initialCount", "updatedAt", "userId", "farmId", "batchName", carriage_inward,
                  "growthTargetOverride", growth_target, "initialCostActual", "initialCostCarriage",
                  "initialCostOther", initial_actual_cost, initial_other_costs, "isolationCount",
                  type, local_batch_id, is_deleted, deleted_at
           FROM batches WHERE id = ?1 AND "farmId" = ?2"#,
        params![id, farm_id],
        |r| {
            let raw_json = |i: usize| -> rusqlite::Result<Value> {
                let s: Option<String> = r.get(i)?;
                Ok(s.and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or(Value::Null))
            };
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "status": r.get::<_, String>(1)?,
                "arrivalDate": r.get::<_, String>(2)?,
                "breedType": r.get::<_, String>(3)?,
                "createdAt": r.get::<_, String>(4)?,
                "currentCount": r.get::<_, i64>(5)?,
                "houseId": r.get::<_, String>(6)?,
                "initialCount": r.get::<_, i64>(7)?,
                "updatedAt": r.get::<_, String>(8)?,
                "userId": r.get::<_, String>(9)?,
                "farmId": r.get::<_, String>(10)?,
                "batchName": r.get::<_, String>(11)?,
                "carriage_inward": r.get::<_, Option<String>>(12)?,
                "growthTargetOverride": r.get::<_, Option<String>>(13)?,
                "growth_target": r.get::<_, Option<String>>(14)?,
                "initialCostActual": r.get::<_, Option<String>>(15)?,
                "initialCostCarriage": r.get::<_, Option<String>>(16)?,
                "initialCostOther": raw_json(17)?,
                "initial_actual_cost": r.get::<_, Option<String>>(18)?,
                "initial_other_costs": raw_json(19)?,
                "isolationCount": r.get::<_, i64>(20)?,
                "type": r.get::<_, String>(21)?,
                "localBatchId": r.get::<_, Option<i64>>(22)?,
                "isDeleted": r.get::<_, bool>(23)?,
                "deletedAt": r.get::<_, Option<String>>(24)?,
            }))
        },
    )
    .optional()
}

fn flock_delete(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FlockDeleteArgs,
) -> Result<FlockDeleteArgs> {
    flock::authorize(ctx)?;
    let a = a.validate()?;
    let existing = or_fail(batch_json(tx, &a.id, &ctx.farm_id), flock::DELETE_FAILED)?;
    if let Some(row) = existing {
        or_fail(
            tx.execute(
                "INSERT INTO delete_logs (id, user_id, farm_id, table_name, deleted_data_csv, deleted_at, reason)
                 VALUES (?1, ?2, ?3, 'livestock', ?4, ?5, ?6)",
                params![a.delete_log_id, ctx.user_id, ctx.farm_id, row.to_string(), a.at, a.reason],
            ),
            flock::DELETE_FAILED,
        )?;
    }
    let n = or_fail(
        tx.execute(
            r#"UPDATE batches SET is_deleted = 1, deleted_at = ?3, "updatedAt" = ?3
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id, a.at],
        ),
        flock::DELETE_FAILED,
    )?;
    if n == 0 {
        return Err(DomainError::failed(flock::DELETE_FAILED).into());
    }
    Ok(a)
}

fn flock_restore(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FlockRestoreArgs,
) -> Result<FlockRestoreArgs> {
    flock::authorize(ctx)?;
    let n = or_fail(
        tx.execute(
            r#"UPDATE batches SET is_deleted = 0, deleted_at = NULL, "updatedAt" = ?3
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id, a.at],
        ),
        flock::RESTORE_FAILED,
    )?;
    if n == 0 {
        return Err(DomainError::failed(flock::RESTORE_FAILED).into());
    }
    Ok(a)
}

/// Moves head counts by the given amounts. False when the unit is not on this farm.
fn move_counts(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    batch_id: &str,
    current: i64,
    isolated: i64,
    at: &str,
) -> rusqlite::Result<bool> {
    let n = tx.execute(
        r#"UPDATE batches SET "currentCount" = "currentCount" + ?3,
               "isolationCount" = "isolationCount" + ?4, "updatedAt" = ?5
           WHERE id = ?1 AND "farmId" = ?2"#,
        params![batch_id, ctx.farm_id, current, isolated, at],
    )?;
    Ok(n > 0)
}

fn isolated_count(tx: &Transaction<'_>, ctx: &AuthContext, batch_id: &str) -> Result<i64> {
    tx.query_row(
        r#"SELECT "isolationCount" FROM batches WHERE id = ?1 AND "farmId" = ?2"#,
        params![batch_id, ctx.farm_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| DomainError::failed(mortality::BATCH_NOT_FOUND).into())
}

fn insert_mortality(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: &HealthEventArgs,
) -> rusqlite::Result<usize> {
    tx.execute(
        r#"INSERT INTO mortality (id, "batchId", count, reason, "logDate", "userId", "createdAt",
               category, "farmId", sub_category, isolation_room_id, type)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?5, ?7, ?8, ?9, ?10, ?11)"#,
        params![
            a.id,
            a.batch_id,
            a.count,
            a.reason,
            a.log_date_stamp(),
            ctx.user_id,
            a.category,
            ctx.farm_id,
            a.sub_category,
            a.isolation_room_id,
            a.kind.as_str()
        ],
    )
}

fn health_event_log(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: HealthEventArgs,
) -> Result<HealthEventArgs> {
    mortality::authorize(ctx)?;
    let a = a.normalize();
    or_fail(insert_mortality(tx, ctx, &a), mortality::LOG_FAILED)?;
    // Sick birds leave the main count and join the isolated one; dead birds just leave.
    let isolated = match a.kind {
        HealthEventType::Sick => a.count,
        HealthEventType::Dead => 0,
    };
    let found = or_fail(
        move_counts(tx, ctx, &a.batch_id, -a.count, isolated, &a.at),
        mortality::LOG_FAILED,
    )?;
    if !found {
        return Err(DomainError::failed(mortality::LOG_FAILED).into());
    }
    Ok(a)
}

fn isolation_return(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: IsolationReturnArgs,
) -> Result<IsolationReturnArgs> {
    mortality::authorize(ctx)?;
    if isolated_count(tx, ctx, &a.batch_id)? < a.count {
        return Err(DomainError::failed(mortality::NOT_ENOUGH_TO_RETURN).into());
    }
    or_fail(
        move_counts(tx, ctx, &a.batch_id, a.count, -a.count, &a.at),
        mortality::RETURN_FAILED,
    )?;
    Ok(a)
}

fn isolation_death(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: IsolationDeathArgs,
) -> Result<IsolationDeathArgs> {
    mortality::authorize(ctx)?;
    if isolated_count(tx, ctx, &a.batch_id)? < a.count {
        return Err(DomainError::failed(mortality::NOT_ENOUGH_ISOLATED).into());
    }
    let or = |given: &Option<String>, default: &str| match given.as_deref() {
        None | Some("") => default.to_owned(),
        Some(text) => text.to_owned(),
    };
    let row = HealthEventArgs {
        id: a.id.clone(),
        batch_id: a.batch_id.clone(),
        kind: HealthEventType::Dead,
        count: a.count,
        isolation_room_id: None,
        category: or(&a.category, mortality::UNKNOWN_CATEGORY),
        sub_category: or(&a.sub_category, mortality::UNKNOWN_CAUSE),
        reason: or(&a.reason, "Mortality while in isolation"),
        log_date: a.log_date.clone(),
        at: a.at.clone(),
    };
    or_fail(
        insert_mortality(tx, ctx, &row),
        mortality::ISOLATION_DEATH_FAILED,
    )?;
    // The birds already left the main count when they were isolated.
    or_fail(
        move_counts(tx, ctx, &a.batch_id, 0, -a.count, &a.at),
        mortality::ISOLATION_DEATH_FAILED,
    )?;
    Ok(a)
}

fn isolation_room_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: IsolationRoomArgs,
) -> Result<IsolationRoomArgs> {
    mortality::authorize_room(ctx)?;
    let a = a.validate()?;
    or_fail(
        tx.execute(
            r#"INSERT INTO isolation_rooms (id, "farmId", name, capacity, "userId", "createdAt", "updatedAt")
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)"#,
            params![a.id, ctx.farm_id, a.name, a.capacity, ctx.user_id, a.at],
        ),
        mortality::ROOM_FAILED,
    )?;
    Ok(a)
}

// ---------------------------------------------------------------- eggs

/// Adds `delta` to a TEXT decimal stock level.
fn add_stock(level: &str, delta: i64) -> String {
    let current = Money::from_db_text(level).unwrap_or(Money::ZERO);
    (current + Money(delta.into())).to_db_text()
}

fn egg_create(tx: &Transaction<'_>, ctx: &AuthContext, a: EggCreateArgs) -> Result<EggCreateArgs> {
    eggs::authorize(ctx)?;
    let fail = eggs::CREATE_FAILED;
    let log_date = a.counts.log_date_stamp(fail)?;
    let good = a.counts.good();

    // The farm's "Unsorted" category, made on first use.
    let existing: Option<(String, String)> = or_fail(
        tx.query_row(
            r#"SELECT id, name FROM egg_categories WHERE "farmId" = ?1 AND name = ?2
               ORDER BY rowid LIMIT 1"#,
            params![ctx.farm_id, eggs::UNSORTED_CATEGORY],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional(),
        fail,
    )?;
    let (category_id, category_name) = match existing {
        Some(c) => c,
        None => {
            or_fail(
                tx.execute(
                    r#"INSERT INTO egg_categories (id, "farmId", name, description, "createdAt", "updatedAt")
                       VALUES (?1, ?2, ?3, ?4, ?5, ?5)"#,
                    params![
                        a.new_category_id,
                        ctx.farm_id,
                        eggs::UNSORTED_CATEGORY,
                        eggs::UNSORTED_DESCRIPTION,
                        a.at
                    ],
                ),
                fail,
            )?;
            (
                a.new_category_id.clone(),
                eggs::UNSORTED_CATEGORY.to_owned(),
            )
        }
    };

    let c = &a.counts;
    or_fail(
        tx.execute(
            r#"INSERT INTO egg_production (id, "batchId", "eggsCollected", "logDate", "userId",
                   "createdAt", "farmId", "categoryId", "eggsRemaining", "qualityGrade",
                   "unusableCount", "isSorted", "largeCount", "mediumCount", "smallCount")
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"#,
            params![
                a.id,
                a.batch_id,
                c.total_laid(),
                log_date,
                ctx.user_id,
                a.at,
                ctx.farm_id,
                category_id,
                good,
                c.quality_grade,
                c.unusable(),
                c.is_sorted,
                c.large_count,
                c.medium_count,
                c.small_count
            ],
        ),
        fail,
    )?;

    // Good eggs go into stock under the category's item.
    if good > 0 {
        let item: Option<(String, String)> = or_fail(
            tx.query_row(
                r#"SELECT id, "stockLevel" FROM inventory
                   WHERE "farmId" = ?1 AND category = 'EGGS' AND "eggCategoryId" = ?2
                   ORDER BY rowid LIMIT 1"#,
                params![ctx.farm_id, category_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional(),
            fail,
        )?;
        match item {
            Some((id, level)) => {
                or_fail(
                    tx.execute(
                        r#"UPDATE inventory SET "stockLevel" = ?2, "updatedAt" = ?3 WHERE id = ?1"#,
                        params![id, add_stock(&level, good), a.at],
                    ),
                    fail,
                )?;
            }
            None => {
                or_fail(
                    tx.execute(
                        r#"INSERT INTO inventory (id, "itemName", "stockLevel", unit, category, "userId",
                               "createdAt", "updatedAt", "farmId", "eggCategoryId")
                           VALUES (?1, ?2, ?3, 'eggs', 'EGGS', ?4, ?5, ?5, ?6, ?7)"#,
                        params![
                            a.new_inventory_id,
                            eggs::inventory_item_name(Some(&category_name)),
                            good.to_string(),
                            ctx.user_id,
                            a.at,
                            ctx.farm_id,
                            category_id
                        ],
                    ),
                    fail,
                )?;
            }
        }
    }
    Ok(a)
}

/// Like the web, an edit changes the counts only: the eggs still in stock
/// (`eggsRemaining`) and the stock item stay as they were.
fn egg_update(tx: &Transaction<'_>, ctx: &AuthContext, a: EggUpdateArgs) -> Result<EggUpdateArgs> {
    eggs::authorize(ctx)?;
    let fail = eggs::UPDATE_FAILED;
    let log_date = a.counts.log_date_stamp(fail)?;
    let c = &a.counts;
    let n = or_fail(
        tx.execute(
            r#"UPDATE egg_production SET "eggsCollected" = ?3, "unusableCount" = ?4,
                   "qualityGrade" = ?5, "isSorted" = ?6, "smallCount" = ?7, "mediumCount" = ?8,
                   "largeCount" = ?9, "logDate" = ?10
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![
                a.id,
                ctx.farm_id,
                c.total_laid(),
                c.unusable_count,
                c.quality_grade,
                c.is_sorted,
                c.small_count,
                c.medium_count,
                c.large_count,
                log_date
            ],
        ),
        fail,
    )?;
    if n == 0 {
        return Err(DomainError::failed(fail).into());
    }
    Ok(a)
}

fn egg_json(tx: &Transaction<'_>, id: &str, farm_id: &str) -> rusqlite::Result<Option<Value>> {
    tx.query_row(
        r#"SELECT id, "batchId", "eggsCollected", "logDate", "userId", "createdAt", "farmId",
                  "categoryId", "cratesCollected", "eggsRemaining", "qualityGrade", "unusableCount",
                  "isSorted", "largeCount", "mediumCount", "smallCount", is_deleted, deleted_at
           FROM egg_production WHERE id = ?1 AND "farmId" = ?2"#,
        params![id, farm_id],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "batchId": r.get::<_, String>(1)?,
                "eggsCollected": r.get::<_, i64>(2)?,
                "logDate": r.get::<_, String>(3)?,
                "userId": r.get::<_, String>(4)?,
                "createdAt": r.get::<_, String>(5)?,
                "farmId": r.get::<_, String>(6)?,
                "categoryId": r.get::<_, Option<String>>(7)?,
                "cratesCollected": r.get::<_, Option<String>>(8)?,
                "eggsRemaining": r.get::<_, i64>(9)?,
                "qualityGrade": r.get::<_, Option<String>>(10)?,
                "unusableCount": r.get::<_, i64>(11)?,
                "isSorted": r.get::<_, bool>(12)?,
                "largeCount": r.get::<_, i64>(13)?,
                "mediumCount": r.get::<_, i64>(14)?,
                "smallCount": r.get::<_, i64>(15)?,
                "isDeleted": r.get::<_, bool>(16)?,
                "deletedAt": r.get::<_, Option<String>>(17)?,
            }))
        },
    )
    .optional()
}

/// Soft delete with a reason. Like the web, the eggs stay in stock.
fn egg_delete(tx: &Transaction<'_>, ctx: &AuthContext, a: EggDeleteArgs) -> Result<EggDeleteArgs> {
    eggs::authorize(ctx)?;
    let a = a.validate()?;
    let fail = eggs::DELETE_FAILED;
    if let Some(row) = or_fail(egg_json(tx, &a.id, &ctx.farm_id), fail)? {
        or_fail(
            tx.execute(
                "INSERT INTO delete_logs (id, user_id, farm_id, table_name, deleted_data_csv, deleted_at, reason)
                 VALUES (?1, ?2, ?3, 'egg_production', ?4, ?5, ?6)",
                params![a.delete_log_id, ctx.user_id, ctx.farm_id, row.to_string(), a.at, a.reason],
            ),
            fail,
        )?;
    }
    let n = or_fail(
        tx.execute(
            r#"UPDATE egg_production SET is_deleted = 1, deleted_at = ?3
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id, a.at],
        ),
        fail,
    )?;
    if n == 0 {
        return Err(DomainError::failed(fail).into());
    }
    Ok(a)
}

// ---------------------------------------------------------------- feed

fn read_quantity(text: &str) -> Money {
    Money::from_db_text(text).unwrap_or(Money::ZERO)
}

/// A stock item or feed mix's name and stock, if it belongs to this farm.
fn stock_row(
    tx: &Transaction<'_>,
    sql: &str,
    id: &str,
    farm_id: &str,
    fail: &str,
) -> Result<Option<(String, Money)>> {
    let row: Option<(String, String)> = or_fail(
        tx.query_row(sql, params![id, farm_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional(),
        fail,
    )?;
    Ok(row.map(|(name, level)| (name, read_quantity(&level))))
}

const INVENTORY_STOCK: &str = r#"SELECT "itemName", "stockLevel" FROM inventory WHERE id = ?1 AND "farmId" = ?2 AND is_deleted = 0"#;
const INGREDIENT_STOCK: &str =
    r#"SELECT "itemName", "stockLevel" FROM inventory WHERE id = ?1 AND "farmId" = ?2"#;
const FORMULATION_STOCK: &str =
    r#"SELECT name, "stockLevel" FROM feed_formulations WHERE id = ?1 AND "farmId" = ?2"#;

fn take_stock(
    tx: &Transaction<'_>,
    table: &str,
    id: &str,
    level: Money,
    at: &str,
    fail: &str,
) -> Result<()> {
    let sql = format!(r#"UPDATE {table} SET "stockLevel" = ?2, "updatedAt" = ?3 WHERE id = ?1"#);
    or_fail(tx.execute(&sql, params![id, level.to_db_text(), at]), fail)?;
    Ok(())
}

fn formulation_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FormulationCreateArgs,
) -> Result<FormulationCreateArgs> {
    let a = a.validate()?;
    let fail = feed::FORMULATION_CREATE_FAILED;
    for ing in &a.ingredients {
        let (name, stock) = stock_row(tx, INGREDIENT_STOCK, &ing.inventory_id, &ctx.farm_id, fail)?
            .ok_or_else(|| DomainError::failed(feed::INGREDIENT_NOT_FOUND))?;
        if stock < ing.quantity {
            return Err(DomainError::failed(feed::insufficient_ingredient(&name, stock)).into());
        }
    }
    or_fail(
        tx.execute(
            r#"INSERT INTO feed_formulations (id, "farmId", name, "createdAt", "updatedAt",
                   "targetLivestock", type, "stockLevel")
               VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7)"#,
            params![
                a.id,
                ctx.farm_id,
                a.name,
                a.at,
                a.target_livestock,
                a.kind.as_str(),
                a.total_bags().to_db_text()
            ],
        ),
        fail,
    )?;
    for ing in &a.ingredients {
        or_fail(
            tx.execute(
                r#"INSERT INTO feed_formulation_ingredients (id, "formulationId", "inventoryId", quantity, unit)
                   VALUES (?1, ?2, ?3, ?4, 'bag')"#,
                params![ing.id, a.id, ing.inventory_id, ing.quantity.to_db_text()],
            ),
            fail,
        )?;
    }
    // Re-read each level so an item listed twice is taken from twice, as the web's decrements do.
    for ing in &a.ingredients {
        let (_, stock) = stock_row(tx, INGREDIENT_STOCK, &ing.inventory_id, &ctx.farm_id, fail)?
            .ok_or_else(|| DomainError::failed(fail))?;
        take_stock(
            tx,
            "inventory",
            &ing.inventory_id,
            stock - ing.quantity,
            &a.at,
            fail,
        )?;
    }
    Ok(a)
}

fn feeding_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FeedingCreateArgs,
) -> Result<FeedingCreateArgs> {
    let (a, log_date) = a.validate()?;
    let fail = feed::LOG_CREATE_FAILED;
    let batch: Option<i64> = or_fail(
        tx.query_row(
            r#"SELECT 1 FROM batches WHERE id = ?1 AND "farmId" = ?2 AND is_deleted = 0"#,
            params![a.batch_id, ctx.farm_id],
            |r| r.get(0),
        )
        .optional(),
        fail,
    )?;
    if batch.is_none() {
        return Err(DomainError::failed(feed::BATCH_NOT_FOUND).into());
    }
    let source = if let Some(item) = &a.feed_type_id {
        let (name, stock) = stock_row(tx, INVENTORY_STOCK, item, &ctx.farm_id, fail)?
            .ok_or_else(|| DomainError::failed(feed::ITEM_NOT_FOUND))?;
        ("inventory", item, name, stock)
    } else {
        let mix = a
            .formulation_id
            .as_ref()
            .expect("validated: a source is set");
        let (name, stock) = stock_row(tx, FORMULATION_STOCK, mix, &ctx.farm_id, fail)?
            .ok_or_else(|| DomainError::failed(feed::FORMULATION_NOT_FOUND))?;
        ("feed_formulations", mix, name, stock)
    };
    let (table, source_id, name, stock) = source;
    if stock < a.amount_consumed {
        return Err(DomainError::failed(feed::insufficient_feed(&name, stock)).into());
    }
    or_fail(
        tx.execute(
            r#"INSERT INTO daily_feeding_logs (id, batch_id, feed_type_id, amount_consumed, log_date,
                   user_id, "farmId", formulation_id)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"#,
            params![
                a.id,
                a.batch_id,
                a.feed_type_id,
                a.amount_consumed.to_db_text(),
                log_date,
                ctx.user_id,
                ctx.farm_id,
                a.formulation_id
            ],
        ),
        fail,
    )?;
    take_stock(tx, table, source_id, stock - a.amount_consumed, &a.at, fail)?;
    Ok(a)
}

/// Like the web, an edit changes the amount and stock item only; stock is not adjusted.
fn feeding_update(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FeedingUpdateArgs,
) -> Result<FeedingUpdateArgs> {
    let fail = feed::LOG_UPDATE_FAILED;
    let n = or_fail(
        tx.execute(
            r#"UPDATE daily_feeding_logs SET amount_consumed = ?3, feed_type_id = ?4
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![
                a.id,
                ctx.farm_id,
                a.amount_consumed.to_db_text(),
                a.feed_type_id
            ],
        ),
        fail,
    )?;
    if n == 0 {
        return Err(DomainError::failed(fail).into());
    }
    Ok(a)
}

fn feeding_json(tx: &Transaction<'_>, id: &str, farm_id: &str) -> rusqlite::Result<Option<Value>> {
    tx.query_row(
        r#"SELECT id, batch_id, feed_type_id, amount_consumed, log_date, user_id, "farmId",
                  formulation_id, is_deleted, deleted_at
           FROM daily_feeding_logs WHERE id = ?1 AND "farmId" = ?2"#,
        params![id, farm_id],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "batchId": r.get::<_, Option<String>>(1)?,
                "feedTypeId": r.get::<_, Option<String>>(2)?,
                "amountConsumed": r.get::<_, String>(3)?,
                "logDate": r.get::<_, String>(4)?,
                "userId": r.get::<_, Option<String>>(5)?,
                "farmId": r.get::<_, String>(6)?,
                "formulationId": r.get::<_, Option<String>>(7)?,
                "isDeleted": r.get::<_, bool>(8)?,
                "deletedAt": r.get::<_, Option<String>>(9)?,
            }))
        },
    )
    .optional()
}

/// Soft delete with a reason. Like the web, the feed is not put back in stock.
fn feeding_delete(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FeedingDeleteArgs,
) -> Result<FeedingDeleteArgs> {
    let a = a.validate()?;
    let fail = feed::LOG_DELETE_FAILED;
    if let Some(row) = or_fail(feeding_json(tx, &a.id, &ctx.farm_id), fail)? {
        or_fail(
            tx.execute(
                "INSERT INTO delete_logs (id, user_id, farm_id, table_name, deleted_data_csv, deleted_at, reason)
                 VALUES (?1, ?2, ?3, 'feeding_logs', ?4, ?5, ?6)",
                params![a.delete_log_id, ctx.user_id, ctx.farm_id, row.to_string(), a.at, a.reason],
            ),
            fail,
        )?;
    }
    let n = or_fail(
        tx.execute(
            r#"UPDATE daily_feeding_logs SET is_deleted = 1, deleted_at = ?3
               WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id, a.at],
        ),
        fail,
    )?;
    if n == 0 {
        return Err(DomainError::failed(fail).into());
    }
    Ok(a)
}

// ---------------------------------------------------------------- health schedules

fn insert_health_item(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    row: (&str, &str, Money, &str, &str, &str),
    at: &str,
    fail: &str,
) -> Result<()> {
    let (id, name, stock, unit, category, usage) = row;
    or_fail(
        tx.execute(
            r#"INSERT INTO inventory (id, "itemName", "stockLevel", unit, category, "usageType",
                   "costPerUnit", "userId", "createdAt", "updatedAt", "farmId")
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?8, ?9)"#,
            params![
                id,
                name,
                stock.to_db_text(),
                unit,
                category,
                usage,
                ctx.user_id,
                at,
                ctx.farm_id
            ],
        ),
        fail,
    )?;
    Ok(())
}

/// `createHealthSchedulesBulk`.
fn schedules_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: SchedulesCreateArgs,
) -> Result<SchedulesCreateArgs> {
    health_rules::authorize(ctx)?;
    let a = a.validate()?;
    let fail = health_rules::SAVE_FAILED;
    let mut batches: Vec<&str> = Vec::new();
    for e in &a.entries {
        if !batches.contains(&e.batch_id.as_str()) {
            batches.push(&e.batch_id);
        }
    }
    for id in batches {
        let found: Option<i64> = or_fail(
            tx.query_row(
                r#"SELECT 1 FROM batches WHERE id = ?1 AND "farmId" = ?2"#,
                params![id, ctx.farm_id],
                |r| r.get(0),
            )
            .optional(),
            fail,
        )?;
        if found.is_none() {
            return Err(DomainError::failed(health_rules::BATCH_NOT_FOUND).into());
        }
    }
    for e in &a.entries {
        if e.is_new_item {
            let existing = or_fail(health::find_item(tx, &ctx.farm_id, &e.name), fail)?;
            if existing.is_none() {
                let stock = if e.usage_type == health_rules::ONE_TIME {
                    Money::from_db_text("1").expect("one")
                } else {
                    e.quantity.unwrap_or(Money::ZERO)
                };
                insert_health_item(
                    tx,
                    ctx,
                    (
                        &e.new_inventory_id,
                        &e.name,
                        stock,
                        e.unit.as_deref().unwrap_or("dose"),
                        e.kind.new_item_category(),
                        &e.usage_type,
                    ),
                    &a.at,
                    fail,
                )?;
            }
        } else if e.usage_type == health_rules::ONE_TIME {
            health::assert_one_time_available(tx, &ctx.farm_id, &e.name, fail)?;
        }
        let sql = format!(
            r#"INSERT INTO {} (id, "batchId", {}, "scheduledDate", status, notes, quantity, "usageType", unit, "farmId")
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"#,
            e.kind.table(),
            e.kind.name_column()
        );
        or_fail(
            tx.execute(
                &sql,
                params![
                    e.id,
                    e.batch_id,
                    e.name,
                    e.scheduled_date,
                    e.status,
                    e.notes,
                    e.quantity.map(|q| q.to_db_text()),
                    e.usage_type,
                    e.unit,
                    ctx.farm_id
                ],
            ),
            fail,
        )?;
        if health::is_completed(&e.status) {
            health::consume(
                tx,
                &ctx.farm_id,
                &e.name,
                Some(&e.usage_type),
                e.quantity,
                &a.at,
                fail,
            )?;
        }
    }
    Ok(a)
}

/// `registerHealthInventoryItem`. An item of that name already in stock is left as it is.
fn health_item_register(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: ItemRegisterArgs,
) -> Result<ItemRegisterArgs> {
    health_rules::authorize(ctx)?;
    let a = a.validate()?;
    let fail = health_rules::ITEM_ADD_FAILED;
    if or_fail(health::find_item(tx, &ctx.farm_id, &a.name), fail)?.is_some() {
        return Ok(a);
    }
    insert_health_item(
        tx,
        ctx,
        (
            &a.id,
            &a.name,
            a.stock_level(),
            a.unit.as_deref().unwrap_or("dose"),
            a.kind.new_item_category(),
            &a.usage_type,
        ),
        &a.at,
        fail,
    )?;
    Ok(a)
}

/// `updateHealthScheduleStatus`. Like the web, it has no permission check.
fn schedule_status(tx: &Transaction<'_>, ctx: &AuthContext, a: StatusArgs) -> Result<StatusArgs> {
    let fail = health_rules::STATUS_FAILED;
    let status = health_rules::normalize_status(&a.status);
    let sql = format!(
        r#"SELECT {}, status, "usageType", quantity FROM {} WHERE id = ?1 AND "farmId" = ?2"#,
        a.kind.name_column(),
        a.kind.table()
    );
    type Row = (String, String, Option<String>, Option<String>);
    let row: Option<Row> = or_fail(
        tx.query_row(&sql, params![a.id, ctx.farm_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .optional(),
        fail,
    )?;
    let (name, old, usage, amount) =
        row.ok_or_else(|| DomainError::failed(health_rules::SCHEDULE_NOT_FOUND))?;
    let amount = amount.and_then(|t| Money::from_db_text(&t).ok());
    let was_done = health::is_completed(&old);
    if health::is_completed(status) && !was_done {
        if health_rules::normalize_usage(usage.as_deref()) == health_rules::ONE_TIME {
            health::assert_one_time_available(tx, &ctx.farm_id, &name, fail)?;
        }
        health::consume(
            tx,
            &ctx.farm_id,
            &name,
            usage.as_deref(),
            amount,
            &a.at,
            fail,
        )?;
    } else if was_done && !health::is_completed(status) {
        health::restore(
            tx,
            &ctx.farm_id,
            &name,
            usage.as_deref(),
            amount,
            &a.at,
            fail,
        )?;
    }
    let sql = format!(
        r#"UPDATE {} SET status = ?3 WHERE id = ?1 AND "farmId" = ?2"#,
        a.kind.table()
    );
    or_fail(tx.execute(&sql, params![a.id, ctx.farm_id, status]), fail)?;
    Ok(StatusArgs {
        status: status.into(),
        ..a
    })
}

/// `deleteHealthSchedule`: removes the row. No permission check on the web either.
fn schedule_delete(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: ScheduleDeleteArgs,
) -> Result<ScheduleDeleteArgs> {
    let sql = format!(
        r#"DELETE FROM {} WHERE id = ?1 AND "farmId" = ?2"#,
        a.kind.table()
    );
    let n = or_fail(
        tx.execute(&sql, params![a.id, ctx.farm_id]),
        health_rules::DELETE_FAILED,
    )?;
    if n == 0 {
        return Err(DomainError::failed(health_rules::SCHEDULE_NOT_FOUND).into());
    }
    Ok(a)
}

// ---------------------------------------------------------------- weighings

/// `logWeight`. No permission check on the web either.
fn weight_log(tx: &Transaction<'_>, ctx: &AuthContext, a: WeightLogArgs) -> Result<WeightLogArgs> {
    let a = a.validate()?;
    let fail = weight::LOG_FAILED;
    let found: Option<i64> = or_fail(
        tx.query_row(
            r#"SELECT 1 FROM batches WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.batch_id, ctx.farm_id],
            |r| r.get(0),
        )
        .optional(),
        fail,
    )?;
    if found.is_none() {
        return Err(DomainError::failed(fail).into());
    }
    or_fail(
        tx.execute(
            r#"INSERT INTO weight_records (id, "batchId", "averageWeight", "logDate", "userId", "farmId", "createdAt")
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"#,
            params![
                a.id,
                a.batch_id,
                a.average_weight.to_db_text(),
                a.log_date,
                ctx.user_id,
                ctx.farm_id,
                a.at
            ],
        ),
        fail,
    )?;
    Ok(a)
}

// ---------------------------------------------------------------- customers and suppliers

/// `createCustomer` / `createSupplier`: text fields stored as typed.
fn partner_create(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    kind: PartnerKind,
    a: PartnerCreateArgs,
) -> Result<PartnerCreateArgs> {
    partner::authorize(ctx, kind)?;
    let a = a.validate(kind)?;
    let sql = format!(
        r#"INSERT INTO {} (id, "farmId", name, phone, email, address, "createdAt", "updatedAt", "balanceOwed")
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)"#,
        kind.table()
    );
    or_fail(
        tx.execute(
            &sql,
            params![
                a.id,
                ctx.farm_id,
                a.name,
                a.phone,
                a.email,
                a.address,
                a.at,
                a.balance_owed.to_db_text()
            ],
        ),
        kind.failed(),
    )?;
    Ok(a)
}
