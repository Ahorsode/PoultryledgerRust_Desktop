//! Poultry Ledger domain: types, enums, validation, business rules and
//! calculations. No I/O and no knowledge of SQLite, HTTP or Tauri.
//!
//! The web app (`poultry-pms`) is the source of truth for every rule here.

pub mod ids;
pub mod money;
pub mod role;

pub use ids::new_id;
pub use money::Money;
pub use role::Role;
