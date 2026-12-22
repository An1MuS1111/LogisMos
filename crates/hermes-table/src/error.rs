use deltalake_core::{
    DeltaTableError, arrow::error::ArrowError, kernel::transaction::TransactionError,
};
use thiserror::Error;

#[derive(Error, Debug)]
#[non_exhaustive]
pub enum TableError {
    #[error("Table not found: {table}")]
    NotFound { table: String },

    #[error("Table already exists: {table}")]
    AlreadyExists { table: String },

    #[error("Invalid schema for table {table}: {reason}")]
    InvalidSchema { table: String, reason: String },

    /// The data does not fit the table's columns. Nothing was written.
    #[error("Data does not match the schema of table {table}: {reason}")]
    SchemaMismatch { table: String, reason: String },

    /// Another writer changed the table in a way this write could not be combined with.
    /// Refresh the table and try again.
    #[error("Conflicting write to table {table}")]
    Conflict {
        table: String,
        source: Box<DeltaTableError>,
    },

    #[error("Delta operation failed on table {table}")]
    Delta {
        table: String,
        source: Box<DeltaTableError>,
    },
}

pub type TableResult<T> = Result<T, TableError>;

impl TableError {
    pub(crate) fn from_delta(table: &str, err: DeltaTableError) -> Self {
        let table = table.to_owned();

        match err {
            DeltaTableError::SchemaMismatch { msg: reason }
            | DeltaTableError::Arrow {
                source: ArrowError::SchemaError(reason) | ArrowError::CastError(reason),
            } => Self::SchemaMismatch { table, reason },
            DeltaTableError::VersionAlreadyExists(_)
            | DeltaTableError::Transaction {
                source: TransactionError::CommitConflict(_) | TransactionError::MaxCommitAttempts(_),
            } => Self::Conflict {
                table,
                source: err.into(),
            },
            _ => Self::Delta {
                table,
                source: err.into(),
            },
        }
    }
}
