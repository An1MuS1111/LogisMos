//! Where things live inside the buckets. Build keys here instead of formatting them by hand.

use std::{fmt, str::FromStr};

use chrono::{Datelike, NaiveDate};
use object_store::path::Path;
use uuid::Uuid;

use crate::{ObjectKey, StorageError, StorageResult};

const MAX_TENANT_LEN: usize = 63;

/// A tenant's name in object keys: 1 to 63 lowercase letters, digits, `-` or `_`.
///
/// Lowercase only, so two tenants can never differ just by case.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TenantId(String);

impl TenantId {
    pub fn new(id: impl Into<String>) -> StorageResult<Self> {
        let id = id.into();
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);

        if id.is_empty() || id.len() > MAX_TENANT_LEN || !id.chars().all(allowed) {
            return Err(StorageError::InvalidName {
                what: "tenant id",
                value: id,
                reason: "must be 1 to 63 lowercase letters, digits, '-' or '_'",
            });
        }
        Ok(Self(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `t/{tenant}`, the folder holding everything the tenant owns in a bucket.
    pub(crate) fn root(&self) -> Path {
        Path::from_iter(["t", self.as_str()])
    }
}

impl FromStr for TenantId {
    type Err = StorageError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl fmt::Display for TenantId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A table's folder in the lake bucket: `t/{tenant}/tables/{table_id}/`.
///
/// Uses the table's id, not its name, so renaming a table moves no data.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableLocation(Path);

impl TableLocation {
    pub fn new(tenant: &TenantId, table_id: Uuid) -> Self {
        Self(tenant.root().join("tables").join(table_id.to_string()))
    }

    /// The folder with its trailing `/`, for listing or deleting the whole table.
    pub fn prefix(&self) -> String {
        format!("{}/", self.0)
    }

    /// The key of a file inside the table, such as `_delta_log/00000000000000000000.json`.
    pub fn key(&self, relative: &str) -> StorageResult<ObjectKey> {
        // Checked on its own first, so errors show what the caller passed.
        ObjectKey::new(relative)?;
        ObjectKey::new(format!("{}/{relative}", self.0))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl fmt::Display for TableLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/", self.0)
    }
}

/// A raw file in the landing bucket:
/// `t/{tenant}/{source}/{yyyy}/{mm}/{dd}/{ingest_id}/{file}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LandingKey {
    batch_prefix: String,
    key: ObjectKey,
}

impl LandingKey {
    /// `ingest_id` identifies one ingestion run; reusing it on a retry gives the same key.
    pub fn new(
        tenant: &TenantId,
        source: &str,
        date: NaiveDate,
        ingest_id: Uuid,
        file: &str,
    ) -> StorageResult<Self> {
        check_segment("source", source)?;
        check_segment("file name", file)?;

        let batch_prefix = format!(
            "{}/{source}/{:04}/{:02}/{:02}/{ingest_id}/",
            tenant.root(),
            date.year(),
            date.month(),
            date.day(),
        );
        let key = ObjectKey::new(format!("{batch_prefix}{file}"))?;

        Ok(Self { batch_prefix, key })
    }

    pub fn key(&self) -> &ObjectKey {
        &self.key
    }

    /// The folder holding every file of the same ingestion run.
    pub fn batch_prefix(&self) -> &str {
        &self.batch_prefix
    }
}

impl From<LandingKey> for ObjectKey {
    fn from(landing: LandingKey) -> Self {
        landing.key
    }
}

/// A temporary file in the system bucket: `scratch/{job_id}/{name}`.
///
/// This is outside every tenant's folder, so tenant-scoped handles cannot reach it.
pub fn scratch_key(job_id: Uuid, name: &str) -> StorageResult<ObjectKey> {
    ObjectKey::new(name)?;
    ObjectKey::new(format!("scratch/{job_id}/{name}"))
}

/// Checks a value that must stay a single level of the key.
fn check_segment(what: &'static str, value: &str) -> StorageResult<()> {
    if value.contains('/') || ObjectKey::new(value).is_err() {
        return Err(StorageError::InvalidName {
            what,
            value: value.to_owned(),
            reason: "must be non-empty, not '.' or '..', and without '/' or control characters",
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: Uuid = Uuid::from_u128(1);
    const ID_TEXT: &str = "00000000-0000-0000-0000-000000000001";

    fn acme() -> TenantId {
        TenantId::new("acme").unwrap()
    }

    #[test]
    fn tenant_ids_are_restricted() {
        for id in ["a", "acme-corp_2", &"a".repeat(63)] {
            assert!(TenantId::new(id).is_ok(), "{id:?}");
        }
        for id in ["", "Acme", "a/b", "..", "a b", "é", &"a".repeat(64)] {
            assert!(TenantId::new(id).is_err(), "{id:?}");
        }
    }

    #[test]
    fn table_layout() {
        let table = TableLocation::new(&acme(), ID);

        assert_eq!(table.prefix(), format!("t/acme/tables/{ID_TEXT}/"));
        assert_eq!(
            table.key("_delta_log/0.json").unwrap().as_str(),
            format!("t/acme/tables/{ID_TEXT}/_delta_log/0.json")
        );
        for bad in ["", "/a", "../other/a", "a//b"] {
            assert!(table.key(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn landing_layout() {
        let date = NaiveDate::from_ymd_opt(2026, 3, 7).unwrap();
        let landing = LandingKey::new(&acme(), "shop db", date, ID, "orders 1.csv").unwrap();

        assert_eq!(
            landing.batch_prefix(),
            format!("t/acme/shop db/2026/03/07/{ID_TEXT}/")
        );
        assert_eq!(
            landing.key().as_str(),
            format!("t/acme/shop db/2026/03/07/{ID_TEXT}/orders 1.csv")
        );
        for bad in ["", "..", "a/b", "a\n"] {
            assert!(LandingKey::new(&acme(), bad, date, ID, "f").is_err());
            assert!(LandingKey::new(&acme(), "s", date, ID, bad).is_err());
        }
    }

    #[test]
    fn scratch_layout() {
        assert_eq!(
            scratch_key(ID, "sort/run-1").unwrap().as_str(),
            format!("scratch/{ID_TEXT}/sort/run-1")
        );
        assert!(scratch_key(ID, "../x").is_err());
    }
}
