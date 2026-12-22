use std::{fmt, str::FromStr};

use object_store::path::Path;

use crate::{StorageError, StorageResult};

/// S3's limit on key length, in bytes.
const MAX_KEY_LEN: usize = 1024;

/// A validated object key: no leading or trailing `/`, no empty, `.` or `..` segments,
/// and no control characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectKey(Path);

impl ObjectKey {
    pub fn new(key: impl AsRef<str>) -> StorageResult<Self> {
        let key = key.as_ref();
        let invalid = |reason| StorageError::InvalidKey {
            key: key.to_owned(),
            reason,
        };

        if key.is_empty() {
            return Err(invalid("must not be empty"));
        }
        if key.len() > MAX_KEY_LEN {
            return Err(invalid("must be at most 1024 bytes"));
        }
        if key.starts_with('/') || key.ends_with('/') {
            return Err(invalid("must not start or end with '/'"));
        }

        Path::parse(key).map(Self).map_err(|_| {
            invalid("must not contain empty, '.' or '..' segments, or control characters")
        })
    }

    pub fn as_str(&self) -> &str {
        self.0.as_ref()
    }

    pub(crate) fn as_path(&self) -> &Path {
        &self.0
    }
}

/// Keys coming back from the store are already well formed.
impl From<Path> for ObjectKey {
    fn from(path: Path) -> Self {
        Self(path)
    }
}

impl FromStr for ObjectKey {
    type Err = StorageError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl AsRef<str> for ObjectKey {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for ObjectKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parses a folder-like prefix. The trailing `/` is optional; `""` means the whole bucket.
pub(crate) fn parse_prefix(prefix: &str) -> StorageResult<Option<Path>> {
    if prefix.is_empty() {
        return Ok(None);
    }

    let key = ObjectKey::new(prefix.strip_suffix('/').unwrap_or(prefix))?;
    Ok(Some(key.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_keys() {
        for key in ["a", "a/b.parquet", "t/acme/date=2026-01-01/x y.csv", "ü/ñ"] {
            assert_eq!(ObjectKey::new(key).unwrap().as_str(), key);
        }
    }

    #[test]
    fn rejects_unsafe_keys() {
        let long = "a".repeat(MAX_KEY_LEN + 1);
        for key in [
            "", "/", "/a", "a/", "a//b", "../a", "a/../b", "a/./b", "a\nb", &long,
        ] {
            assert!(ObjectKey::new(key).is_err(), "{key:?} should be rejected");
        }
    }

    #[test]
    fn prefix_slash_is_optional() {
        assert_eq!(parse_prefix("").unwrap(), None);
        assert_eq!(parse_prefix("a/b").unwrap(), parse_prefix("a/b/").unwrap());
        assert!(parse_prefix("/").is_err());
        assert!(parse_prefix("a/../b/").is_err());
    }
}
