use std::{
    error::Error as StdError,
    pin::{Pin, pin},
};

use bytes::{Bytes, BytesMut};
use futures::{Stream, StreamExt, stream};
use object_store::{ObjectStore, ObjectStoreExt, PutMode, PutPayload, UpdateVersion};
use tokio::{fs::File, io::AsyncReadExt, task::JoinSet};

use super::BucketHandle;
use crate::{ObjectKey, PutOptions, PutOutcome, StorageError, StorageResult};

const MIB: usize = 1024 * 1024;

/// Uploads larger than this are split into parts of this size.
const PART_SIZE: usize = 16 * MIB;

/// S3's limit on the number of parts in one upload.
const MAX_PARTS: u64 = 10_000;

/// Parts of one upload sent at the same time.
const MAX_PARTS_IN_FLIGHT: usize = 4;

/// How much of a local file is read at a time.
const FILE_CHUNK_SIZE: usize = MIB;

impl BucketHandle {
    /// Writes a small object, replacing any existing one. Returns its etag.
    pub async fn put(
        &self,
        key: &ObjectKey,
        data: impl Into<Bytes>,
    ) -> StorageResult<Option<String>> {
        self.put_with(key, data, PutOptions::default()).await
    }

    /// Like [`Self::put`], with a content type, metadata and tags.
    pub async fn put_with(
        &self,
        key: &ObjectKey,
        data: impl Into<Bytes>,
        options: PutOptions,
    ) -> StorageResult<Option<String>> {
        self.put_mode(key, data.into().into(), PutMode::Overwrite, options)
            .await
    }

    /// Writes an object only if the key is free. Of several concurrent callers, exactly one
    /// gets [`PutOutcome::Created`].
    ///
    /// If this fails with [`StorageError::Transient`], the object may still have been
    /// written, so check before assuming someone else owns it.
    pub async fn put_if_absent(
        &self,
        key: &ObjectKey,
        data: impl Into<Bytes>,
    ) -> StorageResult<PutOutcome> {
        let result = self
            .put_mode(
                key,
                data.into().into(),
                PutMode::Create,
                PutOptions::default(),
            )
            .await;

        match result {
            Ok(etag) => Ok(PutOutcome::Created { etag }),
            Err(StorageError::AlreadyExists { .. }) => Ok(PutOutcome::AlreadyExists),
            Err(e) => Err(e),
        }
    }

    /// Replaces an object only if it still has this etag, otherwise fails with
    /// [`StorageError::PreconditionFailed`]. Returns the new etag.
    pub async fn put_if_match(
        &self,
        key: &ObjectKey,
        data: impl Into<Bytes>,
        etag: impl Into<String>,
    ) -> StorageResult<Option<String>> {
        let version = UpdateVersion {
            e_tag: Some(etag.into()),
            version: None,
        };

        self.put_mode(
            key,
            data.into().into(),
            PutMode::Update(version),
            PutOptions::default(),
        )
        .await
    }

    /// Uploads a stream of any length without buffering it all, up to about 156 GiB.
    ///
    /// The object only appears once the whole upload succeeds. If the upload fails its parts
    /// are removed, but if this future is dropped midway they stay behind, so buckets should
    /// have a lifecycle rule that aborts incomplete multipart uploads.
    pub async fn put_stream<S, E>(&self, key: &ObjectKey, data: S) -> StorageResult<Option<String>>
    where
        S: Stream<Item = Result<Bytes, E>> + Send,
        E: Into<Box<dyn StdError + Send + Sync>>,
    {
        self.upload(key, data, PART_SIZE).await
    }

    /// Uploads a local file without loading it into memory.
    pub async fn put_file(
        &self,
        key: &ObjectKey,
        path: impl AsRef<std::path::Path>,
    ) -> StorageResult<Option<String>> {
        let file = File::open(path)
            .await
            .map_err(|e| self.read_error(key, e))?;
        let size = file
            .metadata()
            .await
            .map_err(|e| self.read_error(key, e))?
            .len();

        let chunks = stream::try_unfold(file, |mut file| async move {
            let mut chunk = BytesMut::with_capacity(FILE_CHUNK_SIZE);
            let read = file.read_buf(&mut chunk).await?;
            Ok::<_, std::io::Error>((read > 0).then(|| (chunk.freeze(), file)))
        });

        self.upload(key, chunks, part_size_for(size)).await
    }

    async fn put_mode(
        &self,
        key: &ObjectKey,
        payload: PutPayload,
        mode: PutMode,
        options: PutOptions,
    ) -> StorageResult<Option<String>> {
        let (attributes, tags) = options.into_parts();
        let options = object_store::PutOptions {
            mode,
            attributes,
            tags,
            ..Default::default()
        };

        self.store
            .put_opts(key.as_path(), payload, options)
            .await
            .map(|result| result.e_tag)
            .map_err(|e| self.error(key, e))
    }

    pub(super) async fn upload<S, E>(
        &self,
        key: &ObjectKey,
        data: S,
        part_size: usize,
    ) -> StorageResult<Option<String>>
    where
        S: Stream<Item = Result<Bytes, E>> + Send,
        E: Into<Box<dyn StdError + Send + Sync>>,
    {
        let mut data = pin!(data);
        let mut rest = Bytes::new();

        let first = next_part(&mut data, &mut rest, part_size)
            .await
            .map_err(|e| self.read_error(key, e))?;

        // Small enough for a single request.
        if first.content_length() < part_size {
            return self
                .put_mode(key, first, PutMode::Overwrite, PutOptions::default())
                .await;
        }

        let mut upload = self
            .store
            .put_multipart(key.as_path())
            .await
            .map_err(|e| self.error(key, e))?;

        // Dropping the set, on failure or cancellation, stops the parts still being sent.
        let mut in_flight = JoinSet::new();

        let result = async {
            let mut part = first;
            loop {
                let is_last = part.content_length() < part_size;

                if part.content_length() > 0 {
                    if in_flight.len() >= MAX_PARTS_IN_FLIGHT {
                        self.finish_part(key, &mut in_flight).await?;
                    }
                    // Parts are numbered in the order of these calls, not of completion.
                    in_flight.spawn(upload.put_part(part));
                }

                if is_last {
                    break;
                }

                part = next_part(&mut data, &mut rest, part_size)
                    .await
                    .map_err(|e| self.read_error(key, e))?;
            }

            while !in_flight.is_empty() {
                self.finish_part(key, &mut in_flight).await?;
            }

            upload
                .complete()
                .await
                .map(|result| result.e_tag)
                .map_err(|e| self.error(key, e))
        }
        .await;

        if result.is_err() {
            in_flight.shutdown().await;
            // Best effort: the original error is the one worth reporting.
            let _ = upload.abort().await;
        }
        result
    }

    /// Waits for any one part to be sent.
    async fn finish_part(
        &self,
        key: &ObjectKey,
        in_flight: &mut JoinSet<object_store::Result<()>>,
    ) -> StorageResult<()> {
        match in_flight.join_next().await {
            Some(Ok(result)) => result.map_err(|e| self.error(key, e)),
            Some(Err(e)) => Err(self.error(key, e.into())),
            None => Ok(()),
        }
    }

    fn read_error(
        &self,
        key: &ObjectKey,
        source: impl Into<Box<dyn StdError + Send + Sync>>,
    ) -> StorageError {
        StorageError::ReadInput {
            bucket: self.name.to_string(),
            key: key.to_string(),
            source: source.into(),
        }
    }
}

/// Collects exactly `size` bytes, or fewer once the stream has ended. Bytes beyond that are
/// kept in `rest` for the next part.
async fn next_part<S, E>(
    data: &mut Pin<&mut S>,
    rest: &mut Bytes,
    size: usize,
) -> Result<PutPayload, E>
where
    S: Stream<Item = Result<Bytes, E>>,
{
    let mut chunks = Vec::new();
    let mut missing = size;

    while missing > 0 {
        if rest.is_empty() {
            match data.next().await {
                Some(chunk) => *rest = chunk?,
                None => break,
            }
        }
        let chunk = rest.split_to(rest.len().min(missing));
        missing -= chunk.len();
        chunks.push(chunk);
    }

    Ok(chunks.into_iter().collect())
}

/// Grows the part size for files that would otherwise need too many parts.
fn part_size_for(file_size: u64) -> usize {
    // One part is kept spare in case the file grows while it is being read.
    let needed = file_size.div_ceil(MAX_PARTS - 1);
    PART_SIZE.max(usize::try_from(needed).unwrap_or(usize::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_size_keeps_large_files_within_the_part_limit() {
        assert_eq!(part_size_for(0), PART_SIZE);
        assert_eq!(part_size_for(1 << 30), PART_SIZE);

        let five_tib = 5 << 40;
        assert!(five_tib / part_size_for(five_tib) as u64 <= MAX_PARTS);
    }
}
