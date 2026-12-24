//! Accounts and passwords. Knows nothing about HTTP.

pub mod blocking;
mod context;
mod email;
mod error;
mod log_in;
pub mod pwd;
mod sign_up;

pub use context::{AuthContext, Role};
pub use email::Email;
pub use error::{AuthError, AuthResult};
pub use log_in::log_in;
pub use pwd::Password;
pub use sign_up::{NewAccount, sign_up};

/// Creates every table in Postgres. Safe to run on each start.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../docker/migrations");
