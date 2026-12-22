//! Farm and sales settings (`preference-actions.ts`, `updateFarmInfo`,
//! `setFarmCountry`), the person's own name (`updateProfile`) and restoring
//! from the trash.
//!
//! Like the web, saving the farm's and sales settings checks no permission
//! beyond the page itself, which only owners and managers can open.

use serde::{Deserialize, Serialize};

use crate::access::{Action, AuthContext, Module};
use crate::money::Quantity;
use crate::sale::DiscountType;
use crate::{DomainError, Role};

pub const FARM_UNAUTHORIZED: &str = "Unauthorized: Only the creator can update farm info";
pub const FARM_FAILED: &str = "Failed to update farm info";
pub const COUNTRY_UNSUPPORTED: &str = "Select the country your farm is in.";
pub const COUNTRY_UNAUTHORIZED: &str = "Only the farm owner can change the country";
pub const COUNTRY_FAILED: &str = "Could not save the country. Please try again.";
pub const SETTINGS_FAILED: &str = "Failed to save the settings.";
pub const REORDER_FAILED: &str = "Failed to save reorder level.";
pub const PROFILE_FAILED: &str = "Failed to update profile";

/// `farm.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmUpdateArgs {
    pub name: String,
    pub location: String,
    pub capacity: i64,
    pub at: String,
}

impl FarmUpdateArgs {
    pub fn validate(self, ctx: &AuthContext) -> Result<Self, DomainError> {
        if !ctx.is_farm_owner {
            return Err(DomainError::unauthorized(FARM_UNAUTHORIZED));
        }
        // The web's form marks all three as required.
        for (field, value) in [("name", &self.name), ("location", &self.location)] {
            if value.trim().is_empty() {
                return Err(DomainError::invalid(field, "Fill in this field."));
            }
        }
        if self.capacity < 0 {
            return Err(DomainError::invalid("capacity", "Enter 0 or more."));
        }
        Ok(self)
    }
}

/// `farm.country`. The currency follows the country; the web's country list
/// lives in the UI, so the currency comes with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmCountryArgs {
    pub country: String,
    pub currency: String,
    /// For the farm's settings row, if it has none yet.
    pub settings_id: String,
    pub at: String,
}

impl FarmCountryArgs {
    pub fn validate(self, ctx: &AuthContext) -> Result<Self, DomainError> {
        let code = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_uppercase());
        if !code(&self.country, 2) || !code(&self.currency, 3) {
            return Err(DomainError::failed(COUNTRY_UNSUPPORTED));
        }
        if !ctx.is_farm_owner {
            return Err(DomainError::unauthorized(COUNTRY_UNAUTHORIZED));
        }
        Ok(self)
    }
}

/// `farm_settings.update`: only the given values change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmSettingsArgs {
    pub settings_id: String,
    pub egg_record_reminder_time: Option<String>,
    pub feed_record_reminder_time: Option<String>,
    pub default_egg_unit: Option<String>,
    pub allow_egg_unit_change: Option<bool>,
    pub default_egg_sort_mode: Option<String>,
    pub allow_egg_sort_mode_change: Option<bool>,
    pub at: String,
}

/// `sales_settings.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesSettingsArgs {
    pub settings_id: String,
    pub allow_batch_override: bool,
    pub allow_worker_discounts: bool,
    pub default_discount_type: DiscountType,
    pub at: String,
}

/// `inventory.reorder_level`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderLevelArgs {
    pub id: String,
    pub reorder_level: Quantity,
    pub at: String,
}

/// `profile.update`: the signed-in person's own name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileUpdateArgs {
    pub firstname: String,
    pub middle_name: String,
    pub surname: String,
    pub at: String,
}

impl ProfileUpdateArgs {
    pub fn validate(self) -> Result<Self, DomainError> {
        // zod's `min(2)` counts UTF-16 units and does not trim.
        if self.firstname.encode_utf16().count() < 2 {
            return Err(DomainError::invalid("firstname", "First name is required"));
        }
        if self.surname.encode_utf16().count() < 2 {
            return Err(DomainError::invalid("surname", "Surname is required"));
        }
        Ok(Self {
            firstname: self.firstname.trim().into(),
            middle_name: self.middle_name.trim().into(),
            surname: self.surname.trim().into(),
            at: self.at,
        })
    }

    /// The display name kept beside the parts.
    pub fn full_name(&self) -> String {
        let middle = if self.middle_name.is_empty() {
            String::new()
        } else {
            format!("{} ", self.middle_name)
        };
        format!("{} {middle}{}", self.firstname, self.surname)
    }
}

/// Records the trash can bring back. Flocks have their own `flock.restore`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restorable {
    Eggs,
    Feeding,
    Expense,
    Order,
    Inventory,
}

/// `egg_production.restore`, `feeding.restore`, `expense.restore`,
/// `order.restore` and `inventory.restore`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreArgs {
    pub id: String,
    pub at: String,
}

impl Restorable {
    /// Each web action has its own check. Feedings have none.
    pub fn authorize(self, ctx: &AuthContext) -> Result<(), DomainError> {
        let (allowed, message) = match self {
            Self::Eggs => (
                ctx.can(Module::Batches, Action::Edit),
                "Unauthorized: Missing Edit Batches Permission",
            ),
            Self::Feeding => (true, ""),
            Self::Expense => (
                ctx.can(Module::Finance, Action::Edit),
                "Unauthorized: You do not have permission to restore expenses",
            ),
            Self::Order => (
                matches!(ctx.role, Role::Owner | Role::Manager),
                "Unauthorized: Only owners and managers can restore orders",
            ),
            Self::Inventory => (
                ctx.can(Module::Inventory, Action::Edit),
                "Unauthorized: Missing Edit Inventory Permission",
            ),
        };
        if allowed {
            Ok(())
        } else {
            Err(DomainError::unauthorized(message))
        }
    }

    pub fn failed(self) -> &'static str {
        match self {
            Self::Eggs => "Failed to restore log",
            Self::Feeding => "Failed to restore feeding log",
            Self::Expense => "Failed to restore expense",
            Self::Order => "Failed to restore order",
            Self::Inventory => "Failed to restore item",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::Permissions;

    fn ctx(role: Role, owner: bool) -> AuthContext {
        AuthContext {
            user_id: "u".into(),
            farm_id: "f".into(),
            role,
            is_farm_owner: owner,
            membership_role: Some(role),
            permissions: Permissions::default(),
        }
    }

    fn name(first: &str, middle: &str, last: &str) -> ProfileUpdateArgs {
        ProfileUpdateArgs {
            firstname: first.into(),
            middle_name: middle.into(),
            surname: last.into(),
            at: String::new(),
        }
    }

    #[test]
    fn names_are_trimmed_and_joined() {
        let a = name(" Ama ", " Esi ", "Owusu").validate().unwrap();
        assert_eq!(a.full_name(), "Ama Esi Owusu");
        assert_eq!(
            name("Ama", "", "Owusu").validate().unwrap().full_name(),
            "Ama Owusu"
        );
        assert!(name("A", "", "Owusu").validate().is_err());
        assert!(name("Ama", "", "").validate().is_err());
    }

    #[test]
    fn only_the_owner_changes_the_farm() {
        let farm = FarmUpdateArgs {
            name: "Hill Farm".into(),
            location: "Kumasi".into(),
            capacity: 100,
            at: String::new(),
        };
        assert!(farm.clone().validate(&ctx(Role::Owner, true)).is_ok());
        assert!(farm.clone().validate(&ctx(Role::Manager, false)).is_err());
        let blank = FarmUpdateArgs {
            name: " ".into(),
            ..farm
        };
        assert!(blank.validate(&ctx(Role::Owner, true)).is_err());

        let country = |c: &str| FarmCountryArgs {
            country: c.into(),
            currency: "NGN".into(),
            settings_id: "s".into(),
            at: String::new(),
        };
        assert!(country("NG").validate(&ctx(Role::Owner, true)).is_ok());
        assert!(country("Nigeria")
            .validate(&ctx(Role::Owner, true))
            .is_err());
        assert!(country("NG").validate(&ctx(Role::Manager, false)).is_err());
    }

    #[test]
    fn restoring_follows_each_actions_own_check() {
        let worker = ctx(Role::Worker, false);
        assert!(Restorable::Feeding.authorize(&worker).is_ok());
        for kind in [
            Restorable::Eggs,
            Restorable::Expense,
            Restorable::Order,
            Restorable::Inventory,
        ] {
            assert!(kind.authorize(&worker).is_err());
            assert!(kind.authorize(&ctx(Role::Manager, false)).is_ok());
        }
    }
}
