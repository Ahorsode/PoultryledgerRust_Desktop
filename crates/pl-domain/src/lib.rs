//! Poultry Ledger domain: types, enums, validation, business rules and
//! calculations. No I/O and no knowledge of SQLite, HTTP or Tauri.
//!
//! The web app (`poultry-pms`) is the source of truth for every rule here.

pub mod access;
pub mod alerts;
pub mod batch_consumption;
pub mod batch_finance;
pub mod eggs;
pub mod error;
pub mod feed;
pub mod finance;
/// Re-exported so the store does not need its own `rust_decimal` dependency.
pub use rust_decimal::Decimal;
pub mod flock;
pub mod health;
pub mod house;
pub mod ids;
pub mod inventory;
pub mod livestock;
pub mod money;
pub mod mortality;
pub mod mutation;
pub mod partner;
pub mod performance;
pub mod role;
pub mod sale;
pub mod settings;
pub mod time;
pub mod weight;

pub use error::DomainError;
pub use ids::new_id;
pub use money::Money;
pub use mutation::Mutation;
pub use role::Role;
