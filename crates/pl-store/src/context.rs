//! Builds the `AuthContext` for a user on a farm from local rows, the way
//! `getAuthContext` does on the web.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::Role;
use rusqlite::{params, Connection, OptionalExtension};

use crate::Result;

pub fn load(conn: &Connection, user_id: &str, farm_id: &str) -> Result<AuthContext> {
    let is_farm_owner = conn
        .query_row(
            r#"SELECT 1 FROM farms WHERE id = ?1 AND "userId" = ?2"#,
            params![farm_id, user_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some();

    let membership_role: Option<Role> = conn
        .query_row(
            r#"SELECT role FROM farm_members WHERE "farmId" = ?1 AND "userId" = ?2"#,
            params![farm_id, user_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|s| s.parse().ok());

    let user_role: Option<Role> = conn
        .query_row("SELECT role FROM users WHERE id = ?1", [user_id], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
        .and_then(|s| s.parse().ok());

    // membership?.role || (isFarmOwner ? 'OWNER' : (data.role === 'OWNER' ? 'WORKER' : data.role || 'WORKER'))
    let role = membership_role.unwrap_or(if is_farm_owner {
        Role::Owner
    } else {
        match user_role {
            Some(Role::Owner) | None => Role::Worker,
            Some(r) => r,
        }
    });

    let permissions = conn
        .query_row(
            "SELECT can_view_finance, can_edit_finance, can_view_inventory, can_edit_inventory,
                    can_view_batches, can_edit_batches, can_view_sales, can_edit_sales,
                    can_view_eggs, can_edit_eggs, can_view_feeding, can_edit_feeding,
                    can_view_houses, can_edit_houses, can_view_mortality, can_edit_mortality,
                    can_view_health, can_edit_health, can_view_customers, can_edit_customers,
                    can_view_team, can_edit_team
             FROM user_permissions WHERE user_id = ?1 AND farm_id = ?2",
            params![user_id, farm_id],
            |r| {
                Ok(Permissions {
                    can_view_finance: r.get(0)?,
                    can_edit_finance: r.get(1)?,
                    can_view_inventory: r.get(2)?,
                    can_edit_inventory: r.get(3)?,
                    can_view_batches: r.get(4)?,
                    can_edit_batches: r.get(5)?,
                    can_view_sales: r.get(6)?,
                    can_edit_sales: r.get(7)?,
                    can_view_eggs: r.get(8)?,
                    can_edit_eggs: r.get(9)?,
                    can_view_feeding: r.get(10)?,
                    can_edit_feeding: r.get(11)?,
                    can_view_houses: r.get(12)?,
                    can_edit_houses: r.get(13)?,
                    can_view_mortality: r.get(14)?,
                    can_edit_mortality: r.get(15)?,
                    can_view_health: r.get(16)?,
                    can_edit_health: r.get(17)?,
                    can_view_customers: r.get(18)?,
                    can_edit_customers: r.get(19)?,
                    can_view_team: r.get(20)?,
                    can_edit_team: r.get(21)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default();

    Ok(AuthContext {
        user_id: user_id.to_owned(),
        farm_id: farm_id.to_owned(),
        role,
        is_farm_owner,
        membership_role,
        permissions,
    })
}
