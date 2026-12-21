//! Who may do what. Mirrors `getAuthContext` (`src/lib/auth/auth-utils.ts`)
//! and `checkWorkerPermissions` (`src/lib/actions/staff-actions.ts`).

use serde::{Deserialize, Serialize};

use crate::Role;

/// The `UserPermission` flags for one user on one farm.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    pub can_view_finance: bool,
    pub can_edit_finance: bool,
    pub can_view_inventory: bool,
    pub can_edit_inventory: bool,
    pub can_view_batches: bool,
    pub can_edit_batches: bool,
    pub can_view_sales: bool,
    pub can_edit_sales: bool,
    pub can_view_eggs: bool,
    pub can_edit_eggs: bool,
    pub can_view_feeding: bool,
    pub can_edit_feeding: bool,
    pub can_view_houses: bool,
    pub can_edit_houses: bool,
    pub can_view_mortality: bool,
    pub can_edit_mortality: bool,
    pub can_view_health: bool,
    pub can_edit_health: bool,
    pub can_view_customers: bool,
    pub can_edit_customers: bool,
    pub can_view_team: bool,
    pub can_edit_team: bool,
}

/// The modules `checkWorkerPermissions` knows about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Finance,
    Inventory,
    Batches,
    Sales,
    Eggs,
    Feeding,
    Houses,
    Mortality,
    Health,
    Customers,
    Team,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    View,
    Edit,
}

/// The signed-in user on the active farm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthContext {
    pub user_id: String,
    pub farm_id: String,
    /// Effective role: membership role, else OWNER for the farm creator.
    pub role: Role,
    /// The user created this farm (`farms.userId`).
    pub is_farm_owner: bool,
    /// The role on `farm_members`, exactly as stored (None without a row).
    pub membership_role: Option<Role>,
    pub permissions: Permissions,
}

impl AuthContext {
    /// `checkWorkerPermissions(module, action)`.
    pub fn can(&self, module: Module, action: Action) -> bool {
        if self.is_farm_owner || self.role == Role::Manager {
            return true;
        }
        let p = &self.permissions;
        let (view, edit) = match module {
            Module::Finance => (p.can_view_finance, p.can_edit_finance),
            Module::Inventory => (p.can_view_inventory, p.can_edit_inventory),
            Module::Batches => (p.can_view_batches, p.can_edit_batches),
            Module::Sales => (p.can_view_sales, p.can_edit_sales),
            Module::Eggs => (p.can_view_eggs, p.can_edit_eggs),
            Module::Feeding => (p.can_view_feeding, p.can_edit_feeding),
            Module::Houses => (p.can_view_houses, p.can_edit_houses),
            Module::Mortality => (p.can_view_mortality, p.can_edit_mortality),
            Module::Health => (p.can_view_health, p.can_edit_health),
            Module::Customers => (p.can_view_customers, p.can_edit_customers),
            Module::Team => (p.can_view_team, p.can_edit_team),
        };
        match action {
            Action::View => view || edit,
            Action::Edit => edit,
        }
    }

    /// The house create/update/delete actions allow only the farm creator or a
    /// MANAGER membership (`farm?.userId !== userId && membership?.role !== 'MANAGER'`).
    /// Note: stricter than the page's `houses.edit` gate, which only hides buttons.
    pub fn can_manage_houses(&self) -> bool {
        self.is_farm_owner || self.membership_role == Some(Role::Manager)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(
        role: Role,
        owner: bool,
        membership: Option<Role>,
        permissions: Permissions,
    ) -> AuthContext {
        AuthContext {
            user_id: "u".into(),
            farm_id: "f".into(),
            role,
            is_farm_owner: owner,
            membership_role: membership,
            permissions,
        }
    }

    #[test]
    fn owner_and_manager_bypass() {
        let none = Permissions::default();
        assert!(ctx(Role::Owner, true, None, none).can(Module::Finance, Action::Edit));
        assert!(
            ctx(Role::Manager, false, Some(Role::Manager), none).can(Module::Team, Action::Edit)
        );
        // OWNER role without having created the farm gets no bypass, like the web.
        assert!(
            !ctx(Role::Owner, false, Some(Role::Owner), none).can(Module::Batches, Action::View)
        );
    }

    #[test]
    fn edit_implies_view() {
        let p = Permissions {
            can_edit_batches: true,
            ..Default::default()
        };
        let worker = ctx(Role::Worker, false, Some(Role::Worker), p);
        assert!(worker.can(Module::Batches, Action::View));
        assert!(worker.can(Module::Batches, Action::Edit));
        assert!(!worker.can(Module::Houses, Action::View));

        let p = Permissions {
            can_view_houses: true,
            ..Default::default()
        };
        let worker = ctx(Role::Worker, false, Some(Role::Worker), p);
        assert!(worker.can(Module::Houses, Action::View));
        assert!(!worker.can(Module::Houses, Action::Edit));
    }

    #[test]
    fn houses_need_owner_or_manager_membership() {
        let p = Permissions {
            can_edit_houses: true,
            ..Default::default()
        };
        let worker = ctx(Role::Worker, false, Some(Role::Worker), p);
        assert!(worker.can(Module::Houses, Action::Edit));
        assert!(!worker.can_manage_houses());
        assert!(ctx(Role::Owner, true, None, Permissions::default()).can_manage_houses());
        assert!(ctx(
            Role::Manager,
            false,
            Some(Role::Manager),
            Permissions::default()
        )
        .can_manage_houses());
    }
}
