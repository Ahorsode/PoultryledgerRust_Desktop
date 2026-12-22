//! Every local write is a named mutation. The outbox stores `name` and
//! `args_json`; the sync engine sends the same pair to the server.

use serde::{Deserialize, Serialize};

use crate::eggs::{EggCreateArgs, EggDeleteArgs, EggUpdateArgs};
use crate::feed::{
    FeedingCreateArgs, FeedingDeleteArgs, FeedingUpdateArgs, FormulationCreateArgs,
    InventoryCreateArgs,
};
use crate::finance::{
    BatchFinancialsArgs, ExpenseCreateArgs, HealthExpenseRepairArgs, HealthItemCostArgs,
    LedgerCreateArgs, LedgerDeleteArgs, LedgerSettleArgs,
};
use crate::flock::{FlockCreateArgs, FlockDeleteArgs, FlockRestoreArgs, FlockUpdateArgs};
use crate::health::{ItemRegisterArgs, ScheduleDeleteArgs, SchedulesCreateArgs, StatusArgs};
use crate::house::{HouseArgs, HouseDeleteArgs};
use crate::inventory::{InventoryDeleteArgs, InventoryUpdateArgs};
use crate::mortality::{
    HealthEventArgs, IsolationDeathArgs, IsolationReturnArgs, IsolationRoomArgs,
};
use crate::partner::PartnerCreateArgs;
use crate::sale::{OrderCreateArgs, OrderStatusArgs, PaymentRecordArgs};
use crate::settings::{
    FarmCountryArgs, FarmSettingsArgs, FarmUpdateArgs, ProfileUpdateArgs, ReorderLevelArgs,
    RestoreArgs, SalesSettingsArgs,
};
use crate::weight::WeightLogArgs;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "name", content = "args")]
pub enum Mutation {
    #[serde(rename = "house.create")]
    HouseCreate(HouseArgs),
    #[serde(rename = "house.update")]
    HouseUpdate(HouseArgs),
    #[serde(rename = "house.delete")]
    HouseDelete(HouseDeleteArgs),
    #[serde(rename = "flock.create")]
    FlockCreate(FlockCreateArgs),
    #[serde(rename = "flock.update")]
    FlockUpdate(FlockUpdateArgs),
    #[serde(rename = "flock.delete")]
    FlockDelete(FlockDeleteArgs),
    #[serde(rename = "flock.restore")]
    FlockRestore(FlockRestoreArgs),
    #[serde(rename = "health_event.log")]
    HealthEventLog(HealthEventArgs),
    #[serde(rename = "isolation.return")]
    IsolationReturn(IsolationReturnArgs),
    #[serde(rename = "isolation.death")]
    IsolationDeath(IsolationDeathArgs),
    #[serde(rename = "isolation_room.create")]
    IsolationRoomCreate(IsolationRoomArgs),
    #[serde(rename = "egg_production.create")]
    EggCreate(EggCreateArgs),
    #[serde(rename = "egg_production.update")]
    EggUpdate(EggUpdateArgs),
    #[serde(rename = "egg_production.delete")]
    EggDelete(EggDeleteArgs),
    #[serde(rename = "inventory.create")]
    InventoryCreate(InventoryCreateArgs),
    #[serde(rename = "inventory.update")]
    InventoryUpdate(InventoryUpdateArgs),
    #[serde(rename = "inventory.delete")]
    InventoryDelete(InventoryDeleteArgs),
    #[serde(rename = "feed_formulation.create")]
    FormulationCreate(FormulationCreateArgs),
    #[serde(rename = "feeding.create")]
    FeedingCreate(FeedingCreateArgs),
    #[serde(rename = "feeding.update")]
    FeedingUpdate(FeedingUpdateArgs),
    #[serde(rename = "feeding.delete")]
    FeedingDelete(FeedingDeleteArgs),
    #[serde(rename = "health_schedule.create")]
    HealthSchedulesCreate(SchedulesCreateArgs),
    #[serde(rename = "health_item.register")]
    HealthItemRegister(ItemRegisterArgs),
    #[serde(rename = "health_schedule.status")]
    HealthScheduleStatus(StatusArgs),
    #[serde(rename = "health_schedule.delete")]
    HealthScheduleDelete(ScheduleDeleteArgs),
    #[serde(rename = "weight.log")]
    WeightLog(WeightLogArgs),
    #[serde(rename = "customer.create")]
    CustomerCreate(PartnerCreateArgs),
    #[serde(rename = "supplier.create")]
    SupplierCreate(PartnerCreateArgs),
    #[serde(rename = "expense.create")]
    ExpenseCreate(ExpenseCreateArgs),
    #[serde(rename = "financial_transaction.create")]
    LedgerCreate(LedgerCreateArgs),
    #[serde(rename = "financial_transaction.settle")]
    LedgerSettle(LedgerSettleArgs),
    #[serde(rename = "financial_transaction.delete")]
    LedgerDelete(LedgerDeleteArgs),
    #[serde(rename = "batch.financials")]
    BatchFinancials(BatchFinancialsArgs),
    #[serde(rename = "health_item.cost")]
    HealthItemCost(HealthItemCostArgs),
    #[serde(rename = "health_stock_expense.repair")]
    HealthExpenseRepair(HealthExpenseRepairArgs),
    #[serde(rename = "order.create")]
    OrderCreate(OrderCreateArgs),
    #[serde(rename = "order.status")]
    OrderStatus(OrderStatusArgs),
    #[serde(rename = "payment.record")]
    PaymentRecord(PaymentRecordArgs),
    #[serde(rename = "egg_production.restore")]
    EggRestore(RestoreArgs),
    #[serde(rename = "feeding.restore")]
    FeedingRestore(RestoreArgs),
    #[serde(rename = "expense.restore")]
    ExpenseRestore(RestoreArgs),
    #[serde(rename = "order.restore")]
    OrderRestore(RestoreArgs),
    #[serde(rename = "inventory.restore")]
    InventoryRestore(RestoreArgs),
    #[serde(rename = "farm.update")]
    FarmUpdate(FarmUpdateArgs),
    #[serde(rename = "farm.country")]
    FarmCountry(FarmCountryArgs),
    #[serde(rename = "farm_settings.update")]
    FarmSettings(FarmSettingsArgs),
    #[serde(rename = "sales_settings.update")]
    SalesSettings(SalesSettingsArgs),
    #[serde(rename = "inventory.reorder_level")]
    ReorderLevel(ReorderLevelArgs),
    #[serde(rename = "profile.update")]
    ProfileUpdate(ProfileUpdateArgs),
}

impl Mutation {
    pub fn name(&self) -> &'static str {
        match self {
            Mutation::HouseCreate(_) => "house.create",
            Mutation::HouseUpdate(_) => "house.update",
            Mutation::HouseDelete(_) => "house.delete",
            Mutation::FlockCreate(_) => "flock.create",
            Mutation::FlockUpdate(_) => "flock.update",
            Mutation::FlockDelete(_) => "flock.delete",
            Mutation::FlockRestore(_) => "flock.restore",
            Mutation::HealthEventLog(_) => "health_event.log",
            Mutation::IsolationReturn(_) => "isolation.return",
            Mutation::IsolationDeath(_) => "isolation.death",
            Mutation::IsolationRoomCreate(_) => "isolation_room.create",
            Mutation::EggCreate(_) => "egg_production.create",
            Mutation::EggUpdate(_) => "egg_production.update",
            Mutation::EggDelete(_) => "egg_production.delete",
            Mutation::InventoryCreate(_) => "inventory.create",
            Mutation::InventoryUpdate(_) => "inventory.update",
            Mutation::InventoryDelete(_) => "inventory.delete",
            Mutation::FormulationCreate(_) => "feed_formulation.create",
            Mutation::FeedingCreate(_) => "feeding.create",
            Mutation::FeedingUpdate(_) => "feeding.update",
            Mutation::FeedingDelete(_) => "feeding.delete",
            Mutation::HealthSchedulesCreate(_) => "health_schedule.create",
            Mutation::HealthItemRegister(_) => "health_item.register",
            Mutation::HealthScheduleStatus(_) => "health_schedule.status",
            Mutation::HealthScheduleDelete(_) => "health_schedule.delete",
            Mutation::WeightLog(_) => "weight.log",
            Mutation::CustomerCreate(_) => "customer.create",
            Mutation::SupplierCreate(_) => "supplier.create",
            Mutation::ExpenseCreate(_) => "expense.create",
            Mutation::LedgerCreate(_) => "financial_transaction.create",
            Mutation::LedgerSettle(_) => "financial_transaction.settle",
            Mutation::LedgerDelete(_) => "financial_transaction.delete",
            Mutation::BatchFinancials(_) => "batch.financials",
            Mutation::HealthItemCost(_) => "health_item.cost",
            Mutation::HealthExpenseRepair(_) => "health_stock_expense.repair",
            Mutation::OrderCreate(_) => "order.create",
            Mutation::OrderStatus(_) => "order.status",
            Mutation::PaymentRecord(_) => "payment.record",
            Mutation::EggRestore(_) => "egg_production.restore",
            Mutation::FeedingRestore(_) => "feeding.restore",
            Mutation::ExpenseRestore(_) => "expense.restore",
            Mutation::OrderRestore(_) => "order.restore",
            Mutation::InventoryRestore(_) => "inventory.restore",
            Mutation::FarmUpdate(_) => "farm.update",
            Mutation::FarmCountry(_) => "farm.country",
            Mutation::FarmSettings(_) => "farm_settings.update",
            Mutation::SalesSettings(_) => "sales_settings.update",
            Mutation::ReorderLevel(_) => "inventory.reorder_level",
            Mutation::ProfileUpdate(_) => "profile.update",
        }
    }

    /// The args alone, as stored in `outbox.args_json`.
    pub fn args_json(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self).expect("mutation serializes");
        v.get_mut("args")
            .map(serde_json::Value::take)
            .unwrap_or_default()
    }

    /// Rebuilds a mutation from an outbox row.
    pub fn from_outbox(name: &str, args_json: &str) -> serde_json::Result<Self> {
        let args: serde_json::Value = serde_json::from_str(args_json)?;
        serde_json::from_value(serde_json::json!({ "name": name, "args": args }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_the_outbox_shape() {
        let m = Mutation::HouseCreate(HouseArgs {
            id: "h1".into(),
            name: "House 1".into(),
            capacity: 2000,
            at: "2026-12-18T09:00:00.000Z".into(),
        });
        assert_eq!(m.name(), "house.create");
        let args = m.args_json().to_string();
        assert_eq!(
            args,
            r#"{"at":"2026-12-18T09:00:00.000Z","capacity":2000,"id":"h1","name":"House 1"}"#
        );
        assert_eq!(Mutation::from_outbox(m.name(), &args).unwrap(), m);
    }
}
