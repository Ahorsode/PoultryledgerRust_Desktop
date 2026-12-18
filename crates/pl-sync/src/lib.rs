//! Sync engine: HTTP client for `/api/desktop/*`, push/pull with rebase,
//! scheduler, connectivity checks and retry backoff. Built in phase P2.

pub mod backoff;
