//! Customers and suppliers (`customer-actions.ts`, `supplier-actions.ts`).
//!
//! The web's add form (`PartnerForm`) sends every text field as typed, empty
//! ones as `""`, and "already owed" as `Number(x) || 0`. `createCustomer` has
//! no permission check; `createSupplier` needs `customers.edit`.

use serde::{Deserialize, Serialize};

use crate::access::{Action, AuthContext, Module};
use crate::money::Money;
use crate::DomainError;

pub const CUSTOMER_FAILED: &str = "Failed to create customer";
pub const SUPPLIER_FAILED: &str = "Failed to create supplier";
pub const UNAUTHORIZED: &str = "Unauthorized";

/// Profiles who have spent more than this are "VIP clients" / "Key suppliers".
pub const VIP_THRESHOLD: i64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PartnerKind {
    Customer,
    Supplier,
}

impl PartnerKind {
    pub fn table(self) -> &'static str {
        match self {
            PartnerKind::Customer => "customers",
            PartnerKind::Supplier => "suppliers",
        }
    }

    pub fn failed(self) -> &'static str {
        match self {
            PartnerKind::Customer => CUSTOMER_FAILED,
            PartnerKind::Supplier => SUPPLIER_FAILED,
        }
    }
}

/// `customer.create` / `supplier.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartnerCreateArgs {
    pub id: String,
    pub name: String,
    pub phone: String,
    pub email: String,
    pub address: String,
    pub balance_owed: Money,
    pub at: String,
}

impl PartnerCreateArgs {
    /// The `Decimal(15, 2)` balance, or the action's failure when it does not fit.
    pub fn validate(self, kind: PartnerKind) -> Result<Self, DomainError> {
        let balance_owed = self
            .balance_owed
            .to_cents_column()
            .ok_or_else(|| DomainError::failed(kind.failed()))?;
        Ok(Self {
            balance_owed,
            ..self
        })
    }
}

/// `createSupplier` checks `customers.edit`; `createCustomer` checks nothing.
pub fn authorize(ctx: &AuthContext, kind: PartnerKind) -> Result<(), DomainError> {
    match kind {
        PartnerKind::Customer => Ok(()),
        PartnerKind::Supplier if ctx.can(Module::Customers, Action::Edit) => Ok(()),
        PartnerKind::Supplier => Err(DomainError::unauthorized(UNAUTHORIZED)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(balance: &str) -> PartnerCreateArgs {
        PartnerCreateArgs {
            id: "c1".into(),
            name: "Ama Owusu".into(),
            phone: String::new(),
            email: String::new(),
            address: String::new(),
            balance_owed: Money::from_db_text(balance).unwrap(),
            at: String::new(),
        }
    }

    #[test]
    fn balances_keep_two_decimals() {
        let a = args("12.345").validate(PartnerKind::Customer).unwrap();
        assert_eq!(a.balance_owed.to_db_text(), "12.35");
        assert_eq!(a.clone().validate(PartnerKind::Customer).unwrap(), a);
    }

    #[test]
    fn balances_too_large_fail_with_the_action_message() {
        let err = args("10000000000000")
            .validate(PartnerKind::Supplier)
            .unwrap_err();
        assert_eq!(err.to_string(), SUPPLIER_FAILED);
    }
}
