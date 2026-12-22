//! Sync engine: the requests to `/api/desktop/*`, the signed-in session and
//! its tokens, and one push-then-pull cycle. When to run a cycle is up to the
//! app; how long to wait after a failure is in [`backoff`].

pub mod api;
pub mod backoff;
pub mod engine;
pub mod session;

pub use api::{ApiError, HttpServer, Server};
pub use engine::{cycle, CycleReport};
pub use session::Session;
