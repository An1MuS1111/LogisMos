use deltalake_core::{
    DeltaTable, DeltaTableError, StructType,
    arrow::{
        array::RecordBatch,
        datatypes::{Schema, SchemaRef},
    },
    kernel::{engine::arrow_conversion::TryIntoKernel, transaction::CommitProperties},
    logstore::{LogStoreRef, StorageConfig, default_logstore},
    protocol::SaveMode,
};
use futures::{StreamExt, TryStreamExt, stream::BoxStream};
use hermes_storage::{BucketHandle, TableLocation};
use url::Url;

use crate::{TableError, TableResult};

pub type RecordBatchStream = BoxStream<'static, TableResult<RecordBatch>>;

/// One Delta table, as of the version it was last loaded at.
///
/// Reads see that version until [`Self::refresh`] or [`Self::append`] moves it forward.
/// Clones are cheap and move independently.
#[derive(Debug, Clone)]
pub struct Table {
    /// The table's URL, for error messages.
    url: String,
    delta: DeltaTable,
}

impl Table {
    /// Creates an empty table. If several callers race, exactly one succeeds and the others
    /// get [`TableError::AlreadyExists`].
    pub async fn create(
        bucket: &BucketHandle,
        location: &TableLocation,
        schema: &Schema,
        partition_by: &[&str],
    ) -> TableResult<Self> {
        let mut table = Self::unloaded(bucket, location)?;

        let invalid = |reason| TableError::InvalidSchema {
            table: table.url.clone(),
            reason,
        };
        if schema.fields().is_empty() {
            return Err(invalid("a table needs at least one column".into()));
        }
        for column in partition_by {
            if schema.field_with_name(column).is_err() {
                return Err(invalid(format!("no such partition column: {column}")));
            }
        }
        let columns: StructType = schema
            .try_into_kernel()
            .map_err(|e| invalid(e.to_string()))?;

        let result = table
            .delta
            .create()
            .with_columns(columns.fields().cloned())
            .with_partition_columns(partition_by.iter().copied())
            .with_save_mode(SaveMode::ErrorIfExists)
            // With retries, a creator that loses the race for version 0 commits its schema as
            // version 1 instead of failing, replacing the winner's (seen in delta-rs 1.1.5).
            .with_commit_properties(CommitProperties::default().with_max_retries(0))
            .await;

        table.delta = match result {
            Ok(delta) => delta,
            // This cause is private to delta-rs, so look at the table to recognize it.
            Err(DeltaTableError::GenericError { .. }) if table.exists().await == Some(true) => {
                return Err(table.already_exists());
            }
            Err(e) => {
                return Err(match table.error(e) {
                    // Nothing else can conflict with creating a table.
                    TableError::Conflict { .. } => table.already_exists(),
                    e => e,
                });
            }
        };
        Ok(table)
    }

    /// Opens the latest version of a table.
    pub async fn open(bucket: &BucketHandle, location: &TableLocation) -> TableResult<Self> {
        let mut table = Self::unloaded(bucket, location)?;
        let result = table.delta.load().await;
        table.loaded(result).await
    }

    /// Opens a table as it was at an earlier version.
    pub async fn open_version(
        bucket: &BucketHandle,
        location: &TableLocation,
        version: u64,
    ) -> TableResult<Self> {
        let mut table = Self::unloaded(bucket, location)?;
        let result = table.delta.load_version(version).await;
        table.loaded(result).await
    }

    /// The version this handle reads. A new table is at version 0.
    pub fn version(&self) -> u64 {
        // Every constructor loads the table before handing it out.
        self.delta.version().unwrap_or_default()
    }

    pub fn schema(&self) -> TableResult<SchemaRef> {
        let state = self.delta.snapshot().map_err(|e| self.error(e))?;
        Ok(state.snapshot().arrow_schema())
    }

    /// Moves to the latest version.
    pub async fn refresh(&mut self) -> TableResult<()> {
        let result = self.delta.update_state().await;
        result.map_err(|e| self.error(e))
    }

    /// Adds rows in a single commit: readers see all of them or none. Safe to call from many
    /// writers at once. Returns the new version, or the current one if there are no rows.
    ///
    /// All batches must have the same schema, with exactly the table's columns. Values are
    /// cast to the column's type where possible, so the text `"12"` fits a number column.
    pub async fn append(
        &mut self,
        batches: impl IntoIterator<Item = RecordBatch>,
    ) -> TableResult<u64> {
        let batches: Vec<_> = batches
            .into_iter()
            .filter(|batch| batch.num_rows() > 0)
            .collect();
        let Some(first) = batches.first() else {
            return Ok(self.version());
        };

        let mismatch = |reason| TableError::SchemaMismatch {
            table: self.url.clone(),
            reason,
        };
        // delta-rs panics on this instead of returning an error.
        if batches.iter().any(|batch| batch.schema() != first.schema()) {
            return Err(mismatch("the batches have different schemas".into()));
        }
        // delta-rs rejects this too, but not with an error callers can tell apart.
        for field in self.schema()?.fields().iter().filter(|f| !f.is_nullable()) {
            let has_nulls = |batch: &RecordBatch| {
                batch
                    .column_by_name(field.name())
                    .is_some_and(|column| column.null_count() > 0)
            };
            if batches.iter().any(has_nulls) {
                return Err(mismatch(format!(
                    "null in required column {}",
                    field.name()
                )));
            }
        }

        self.delta = self
            .delta
            .clone()
            .write(batches)
            .with_save_mode(SaveMode::Append)
            .await
            .map_err(|e| self.error(e))?;
        Ok(self.version())
    }

    /// Streams every row. Row order is not guaranteed.
    pub async fn read(&self) -> TableResult<RecordBatchStream> {
        let scan = self.delta.scan_table().await;
        self.stream(scan)
    }

    /// Like [`Self::read`], fetching only some columns.
    pub async fn read_columns(&self, columns: &[&str]) -> TableResult<RecordBatchStream> {
        let columns = columns.iter().copied();
        let scan = self.delta.scan_table().with_columns(columns).await;
        self.stream(scan)
    }

    /// The underlying delta-rs table, for operations not covered here.
    pub fn as_delta(&self) -> &DeltaTable {
        &self.delta
    }

    fn unloaded(bucket: &BucketHandle, location: &TableLocation) -> TableResult<Self> {
        // Only names the table: all access goes through the bucket's own stores.
        let url = format!("s3://{}/{location}", bucket.name());
        let parsed = Url::parse(&url).map_err(|e| {
            TableError::from_delta(&url, DeltaTableError::InvalidTableLocation(e.to_string()))
        })?;

        let log_store: LogStoreRef = default_logstore(
            bucket.table_store(location),
            bucket.as_object_store(),
            &parsed,
            &StorageConfig::default(),
        );
        Ok(Self {
            url,
            delta: DeltaTable::new(log_store),
        })
    }

    async fn loaded(self, result: Result<(), DeltaTableError>) -> TableResult<Self> {
        match result {
            Ok(()) => Ok(self),
            Err(_) if self.exists().await == Some(false) => {
                Err(TableError::NotFound { table: self.url })
            }
            Err(e) => Err(self.error(e)),
        }
    }

    /// `None` if the storage could not be asked.
    async fn exists(&self) -> Option<bool> {
        self.delta.verify_deltatable_existence().await.ok()
    }

    fn stream<S, E>(
        &self,
        scan: Result<(DeltaTable, S), DeltaTableError>,
    ) -> TableResult<RecordBatchStream>
    where
        S: futures::Stream<Item = Result<RecordBatch, E>> + Send + 'static,
        E: Into<DeltaTableError> + 'static,
    {
        let (_, batches) = scan.map_err(|e| self.error(e))?;
        let url = self.url.clone();
        Ok(batches
            .map_err(move |e| TableError::from_delta(&url, e.into()))
            .boxed())
    }

    fn already_exists(&self) -> TableError {
        TableError::AlreadyExists {
            table: self.url.clone(),
        }
    }

    fn error(&self, err: DeltaTableError) -> TableError {
        TableError::from_delta(&self.url, err)
    }
}

#[cfg(test)]
mod tests;
