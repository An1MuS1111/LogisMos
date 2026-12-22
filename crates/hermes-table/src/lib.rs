//! Delta tables on top of `hermes-storage`.
//!
//! [`Table`] creates, appends to and reads one table. Use the re-exported [`arrow`], so its
//! types match the ones used here.

mod error;
mod table;

pub use deltalake_core::arrow;
pub use error::{TableError, TableResult};
pub use table::{RecordBatchStream, Table};
