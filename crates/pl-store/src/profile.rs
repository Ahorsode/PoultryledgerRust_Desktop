//! Local profile: until online sign-in exists (it needs the server side of
//! sync), the app runs as one local owner on one local farm, created on first
//! start. Nothing here goes into the outbox.

use pl_domain::{new_id, time};
use rusqlite::{params, Connection, OptionalExtension};

use crate::Result;

const KEY_USER: &str = "local_user_id";
const KEY_FARM: &str = "active_farm_id";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub user_id: String,
    pub farm_id: String,
    pub farm_name: String,
}

fn meta(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?)
}

/// The signed-in person and the farm they open, as the server describes them.
/// Enough to start with; the first pull brings the full rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Account {
    pub user_id: String,
    pub first_name: Option<String>,
    pub surname: Option<String>,
    pub farm_id: String,
    pub farm_name: String,
    pub owner_id: Option<String>,
    pub role: String,
}

/// Prepares a signed-in account's own database for a farm.
pub fn adopt(conn: &mut Connection, account: &Account) -> Result<Profile> {
    let tx = conn.transaction()?;
    let now = time::now();
    let a = account;
    tx.execute(
        "INSERT INTO users (id, firstname, surname, role, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5) ON CONFLICT (id) DO NOTHING",
        params![a.user_id, a.first_name, a.surname, a.role, now],
    )?;
    tx.execute(
        r#"INSERT INTO farms (id, name, capacity, "createdAt", "updatedAt", "userId")
           VALUES (?1, ?2, 0, ?3, ?3, ?4) ON CONFLICT (id) DO NOTHING"#,
        params![
            a.farm_id,
            a.farm_name,
            now,
            a.owner_id.as_deref().unwrap_or("user_placeholder")
        ],
    )?;
    for (key, value) in [(KEY_USER, &a.user_id), (KEY_FARM, &a.farm_id)] {
        tx.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
    }
    tx.commit()?;
    ensure(conn)
}

/// Returns the local profile, creating the user and farm on first run.
pub fn ensure(conn: &mut Connection) -> Result<Profile> {
    let tx = conn.transaction()?;
    let user_id = meta(&tx, KEY_USER)?;
    let farm_id = meta(&tx, KEY_FARM)?;
    let (user_id, farm_id) = match (user_id, farm_id) {
        (Some(u), Some(f)) => (u, f),
        _ => {
            let now = time::now();
            let user_id = new_id();
            let farm_id = new_id();
            tx.execute(
                "INSERT INTO users (id, firstname, surname, role, created_at, updated_at)
                 VALUES (?1, 'Local', 'user', 'OWNER', ?2, ?2)",
                params![user_id, now],
            )?;
            tx.execute(
                r#"INSERT INTO farms (id, name, capacity, "createdAt", "updatedAt", "userId")
                   VALUES (?1, 'My farm', 0, ?2, ?2, ?3)"#,
                params![farm_id, now, user_id],
            )?;
            tx.execute(
                "INSERT INTO app_meta (key, value) VALUES (?1, ?2), (?3, ?4)",
                params![KEY_USER, user_id, KEY_FARM, farm_id],
            )?;
            (user_id, farm_id)
        }
    };
    let farm_name: String =
        tx.query_row("SELECT name FROM farms WHERE id = ?1", [&farm_id], |r| {
            r.get(0)
        })?;
    tx.commit()?;
    Ok(Profile {
        user_id,
        farm_id,
        farm_name,
    })
}
