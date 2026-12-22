//! Who may open the app on this computer: the accounts that have signed in
//! here, an offline check of their password, the licence the server signed,
//! where the refresh token is kept, and how this computer is told apart.

pub mod accounts;
pub mod browser;
pub mod computer;
pub mod license;
pub mod password;
pub mod vault;

pub use accounts::{Account, Accounts, FarmEntry};
pub use license::License;
