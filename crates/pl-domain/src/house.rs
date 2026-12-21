//! Houses. Mirrors `createHouse` (`dashboard-actions.ts`) and
//! `updateHouse` / `deleteHouse` (`house-actions.ts`).

use serde::{Deserialize, Serialize};

use crate::access::AuthContext;
use crate::DomainError;

/// `house.create` and `house.update` arguments. `id` is generated once, when
/// the user acts, so replaying the mutation produces the same row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HouseArgs {
    pub id: String,
    pub name: String,
    pub capacity: i64,
    /// When the user acted; becomes `createdAt` / `updatedAt` locally.
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HouseDeleteArgs {
    pub id: String,
}

pub const UNAUTHORIZED: &str = "Unauthorized";
pub const CREATE_FAILED: &str = "Failed to create house";
pub const UPDATE_FAILED: &str = "Failed to update house";
pub const DELETE_FAILED: &str = "Failed to delete house";

pub fn authorize(ctx: &AuthContext) -> Result<(), DomainError> {
    if ctx.can_manage_houses() {
        Ok(())
    } else {
        Err(DomainError::unauthorized(UNAUTHORIZED))
    }
}

/// The web form's own checks (`required`, `min="0"`). The server action
/// itself checks nothing more.
pub fn validate(args: &HouseArgs) -> Result<(), DomainError> {
    if args.name.is_empty() {
        return Err(DomainError::invalid("name", "Enter the house name"));
    }
    if args.capacity < 0 {
        return Err(DomainError::invalid(
            "capacity",
            "How many it holds cannot be negative",
        ));
    }
    Ok(())
}
