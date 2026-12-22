//! Settings, the person's own name, and restoring from the trash.

use pl_domain::access::AuthContext;
use pl_domain::settings::{
    self as rules, FarmCountryArgs, FarmSettingsArgs, FarmUpdateArgs, ProfileUpdateArgs,
    ReorderLevelArgs, Restorable, RestoreArgs, SalesSettingsArgs,
};
use pl_domain::DomainError;
use rusqlite::{params, Transaction};

use crate::apply::{or_fail, Result};

fn one_row(changed: usize, message: &str) -> Result<()> {
    if changed == 0 {
        return Err(DomainError::failed(message).into());
    }
    Ok(())
}

/// Takes the record out of the trash. Like the web, nothing else moves: stock,
/// head counts and balances stay as they are.
pub(crate) fn restore(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    kind: Restorable,
    a: RestoreArgs,
) -> Result<RestoreArgs> {
    kind.authorize(ctx)?;
    let sql = match kind {
        Restorable::Eggs => {
            r#"UPDATE egg_production SET is_deleted = 0, deleted_at = NULL WHERE id = ?1 AND "farmId" = ?2"#
        }
        // The web's feeding restore leaves `deleted_at`; no screen reads it.
        Restorable::Feeding => {
            r#"UPDATE daily_feeding_logs SET is_deleted = 0 WHERE id = ?1 AND "farmId" = ?2"#
        }
        Restorable::Expense => {
            r#"UPDATE expenses SET is_deleted = 0, deleted_at = NULL WHERE id = ?1 AND "farmId" = ?2"#
        }
        Restorable::Order => {
            r#"UPDATE orders SET is_deleted = 0, deleted_at = NULL WHERE id = ?1 AND "farmId" = ?2"#
        }
        Restorable::Inventory => {
            r#"UPDATE inventory SET is_deleted = 0, deleted_at = NULL WHERE id = ?1 AND "farmId" = ?2"#
        }
    };
    let n = or_fail(tx.execute(sql, [&a.id, &ctx.farm_id]), kind.failed())?;
    one_row(n, kind.failed())?;
    Ok(a)
}

pub(crate) fn farm_update(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FarmUpdateArgs,
) -> Result<FarmUpdateArgs> {
    let a = a.validate(ctx)?;
    let n = or_fail(
        tx.execute(
            r#"UPDATE farms SET name = ?2, location = ?3, capacity = ?4, "updatedAt" = ?5 WHERE id = ?1"#,
            params![ctx.farm_id, a.name, a.location, a.capacity, a.at],
        ),
        rules::FARM_FAILED,
    )?;
    one_row(n, rules::FARM_FAILED)?;
    Ok(a)
}

/// Makes sure the farm has a settings row to update.
fn settings_row(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    id: &str,
    at: &str,
) -> rusqlite::Result<usize> {
    tx.execute(
        r#"INSERT INTO farm_settings (id, "farmId", "createdAt", "updatedAt") VALUES (?1, ?2, ?3, ?3)
           ON CONFLICT ("farmId") DO NOTHING"#,
        params![id, ctx.farm_id, at],
    )
}

pub(crate) fn farm_country(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FarmCountryArgs,
) -> Result<FarmCountryArgs> {
    let a = a.validate(ctx)?;
    let fail = rules::COUNTRY_FAILED;
    or_fail(settings_row(tx, ctx, &a.settings_id, &a.at), fail)?;
    // The owner's other farms with no country yet get the same answer, so
    // someone with several farms is asked once.
    or_fail(
        tx.execute(
            r#"UPDATE farm_settings SET currency = ?3, "updatedAt" = ?4
               WHERE "farmId" = ?1
                  OR "farmId" IN (SELECT id FROM farms WHERE "userId" = ?2 AND country IS NULL)"#,
            params![ctx.farm_id, ctx.user_id, a.currency, a.at],
        ),
        fail,
    )?;
    let n = or_fail(
        tx.execute(
            r#"UPDATE farms SET country = ?3, "updatedAt" = ?4
               WHERE id = ?1 OR ("userId" = ?2 AND country IS NULL)"#,
            params![ctx.farm_id, ctx.user_id, a.country, a.at],
        ),
        fail,
    )?;
    one_row(n, fail)?;
    Ok(a)
}

pub(crate) fn farm_settings(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: FarmSettingsArgs,
) -> Result<FarmSettingsArgs> {
    let fail = rules::SETTINGS_FAILED;
    or_fail(settings_row(tx, ctx, &a.settings_id, &a.at), fail)?;
    or_fail(
        tx.execute(
            r#"UPDATE farm_settings SET
                 "eggRecordReminderTime" = COALESCE(?2, "eggRecordReminderTime"),
                 "feedRecordReminderTime" = COALESCE(?3, "feedRecordReminderTime"),
                 default_egg_unit = COALESCE(?4, default_egg_unit),
                 allow_egg_unit_change = COALESCE(?5, allow_egg_unit_change),
                 default_egg_sort_mode = COALESCE(?6, default_egg_sort_mode),
                 allow_egg_sort_mode_change = COALESCE(?7, allow_egg_sort_mode_change),
                 "updatedAt" = ?8
               WHERE "farmId" = ?1"#,
            params![
                ctx.farm_id,
                a.egg_record_reminder_time,
                a.feed_record_reminder_time,
                a.default_egg_unit,
                a.allow_egg_unit_change,
                a.default_egg_sort_mode,
                a.allow_egg_sort_mode_change,
                a.at
            ],
        ),
        fail,
    )?;
    Ok(a)
}

pub(crate) fn sales_settings(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: SalesSettingsArgs,
) -> Result<SalesSettingsArgs> {
    or_fail(
        tx.execute(
            "INSERT INTO sales_settings (id, farm_id, allow_batch_override, allow_worker_discounts,
                                         default_discount_type, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
             ON CONFLICT (farm_id) DO UPDATE SET
                 allow_batch_override = excluded.allow_batch_override,
                 allow_worker_discounts = excluded.allow_worker_discounts,
                 default_discount_type = excluded.default_discount_type,
                 updated_at = excluded.updated_at",
            params![
                a.settings_id,
                ctx.farm_id,
                a.allow_batch_override,
                a.allow_worker_discounts,
                a.default_discount_type.as_str(),
                a.at
            ],
        ),
        rules::SETTINGS_FAILED,
    )?;
    Ok(a)
}

pub(crate) fn reorder_level(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: ReorderLevelArgs,
) -> Result<ReorderLevelArgs> {
    let n = or_fail(
        tx.execute(
            r#"UPDATE inventory SET "reorderLevel" = ?3, "updatedAt" = ?4 WHERE id = ?1 AND "farmId" = ?2"#,
            params![a.id, ctx.farm_id, a.reorder_level.to_db_text(), a.at],
        ),
        rules::REORDER_FAILED,
    )?;
    one_row(n, rules::REORDER_FAILED)?;
    Ok(a)
}

pub(crate) fn profile_update(
    tx: &Transaction<'_>,
    ctx: &AuthContext,
    a: ProfileUpdateArgs,
) -> Result<ProfileUpdateArgs> {
    let a = a.validate()?;
    let n = or_fail(
        tx.execute(
            "UPDATE users SET firstname = ?2, middle_name = ?3, surname = ?4, name = ?5, updated_at = ?6
             WHERE id = ?1",
            params![ctx.user_id, a.firstname, a.middle_name, a.surname, a.full_name(), a.at],
        ),
        rules::PROFILE_FAILED,
    )?;
    one_row(n, rules::PROFILE_FAILED)?;
    Ok(a)
}
