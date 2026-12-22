use std::{collections::BTreeMap, time::SystemTime};

use object_store::{Attribute, Attributes, ObjectMeta, TagSet};

use crate::ObjectKey;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectInfo {
    pub key: ObjectKey,
    pub size: u64,
    pub last_modified: SystemTime,
    pub etag: Option<String>,
    /// Only filled in by `head`; S3 listings do not include it.
    pub content_type: Option<String>,
}

impl ObjectInfo {
    pub(crate) fn new(meta: ObjectMeta, attributes: &Attributes) -> Self {
        Self {
            content_type: attributes
                .get(&Attribute::ContentType)
                .map(|value| value.to_string()),
            ..meta.into()
        }
    }
}

impl From<ObjectMeta> for ObjectInfo {
    fn from(meta: ObjectMeta) -> Self {
        Self {
            key: meta.location.into(),
            size: meta.size,
            last_modified: meta.last_modified.into(),
            etag: meta.e_tag,
            content_type: None,
        }
    }
}

/// One level of a bucket, like `ls`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirListing {
    /// Full prefixes of the sub-folders, each ending with `/`.
    pub dirs: Vec<String>,
    pub objects: Vec<ObjectInfo>,
}

/// Result of a put-if-absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PutOutcome {
    Created { etag: Option<String> },
    AlreadyExists,
}

#[derive(Debug, Clone, Default)]
pub struct PutOptions {
    pub content_type: Option<String>,
    pub metadata: BTreeMap<String, String>,
    pub tags: BTreeMap<String, String>,
}

impl PutOptions {
    pub(crate) fn into_parts(self) -> (Attributes, TagSet) {
        let mut attributes = Attributes::new();
        if let Some(content_type) = self.content_type {
            attributes.insert(Attribute::ContentType, content_type.into());
        }
        for (name, value) in self.metadata {
            attributes.insert(Attribute::Metadata(name.into()), value.into());
        }

        let mut tags = TagSet::default();
        for (name, value) in &self.tags {
            tags.push(name, value);
        }

        (attributes, tags)
    }
}
