//! Applies a mutation to the local tables. Deterministic: ids and timestamps
//! come from the args, so replaying a pending mutation after a pull gives the
//! same rows. Rules and messages follow the web server actions.

use pl_domain::access::AuthContext;
use pl_domain::flock::{self, FlockCreateArgs, FlockDeleteArgs, FlockRestoreArgs, FlockUpdateArgs};
use pl_domain::house::{self, HouseArgs, HouseDeleteArgs};
use pl_domain::{time, DomainError, Mutation};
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

type Result<T> = std::result::Result<T, ApplyError>;

/// Runs SQL; any database error becomes the web's generic message for that action.
fn or_fail<T>(r: rusqlite::Result<T>, message: &str) -> Result<T> {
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
