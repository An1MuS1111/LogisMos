use std::{fmt, ops::Range, sync::Arc, time::Duration};

use async_trait::async_trait;
use bytes::Bytes;
use futures::{StreamExt, future, stream, stream::BoxStream};
use http::Method;
use object_store::{
    CopyOptions, Error, GetOptions, GetResult, ListResult, MultipartUpload, ObjectMeta,
    ObjectStore, PutMultipartOptions, PutOptions, PutPayload, PutResult, RenameOptions, Result,
    path::Path, signer::Signer,
};

/// Wraps a store (or URL signer) and refuses every path outside `root`.
///
/// Unlike `object_store`'s `PrefixStore`, paths are not rewritten: callers keep using full
/// keys. Checking here rather than in `BucketHandle` means no operation can miss the check.
#[derive(Debug, Clone)]
pub(crate) struct Scoped<T: ?Sized> {
    root: Path,
    inner: Arc<T>,
}

impl<T: ?Sized> Scoped<T> {
    pub(crate) fn new(inner: Arc<T>, root: Path) -> Self {
        Self { root, inner }
    }

    fn check(&self, path: &Path) -> Result<()> {
        check(&self.root, path)
    }

    /// Listing everything means everything inside the scope.
    fn check_prefix(&self, prefix: Option<&Path>) -> Result<Path> {
        match prefix {
            None => Ok(self.root.clone()),
            Some(prefix) if prefix.prefix_matches(&self.root) => Ok(prefix.clone()),
            Some(prefix) => Err(denied(&self.root, prefix)),
        }
    }
}

/// Objects must be inside `root`; an object named exactly like `root` is not.
fn check(root: &Path, path: &Path) -> Result<()> {
    let is_inside = path
        .prefix_match(root)
        .is_some_and(|mut rest| rest.next().is_some());

    if is_inside {
        Ok(())
    } else {
        Err(denied(root, path))
    }
}

fn denied(root: &Path, path: &Path) -> Error {
    Error::PermissionDenied {
        path: path.to_string(),
        source: format!("this handle is limited to {root}/").into(),
    }
}

impl<T: ?Sized> fmt::Display for Scoped<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Scoped({}/)", self.root)
    }
}

#[async_trait]
#[deny(clippy::missing_trait_methods)]
impl ObjectStore for Scoped<dyn ObjectStore> {
    async fn put_opts(
        &self,
        location: &Path,
        payload: PutPayload,
        opts: PutOptions,
    ) -> Result<PutResult> {
        self.check(location)?;
        self.inner.put_opts(location, payload, opts).await
    }

    async fn put_multipart_opts(
        &self,
        location: &Path,
        opts: PutMultipartOptions,
    ) -> Result<Box<dyn MultipartUpload>> {
        self.check(location)?;
        self.inner.put_multipart_opts(location, opts).await
    }

    async fn get_opts(&self, location: &Path, options: GetOptions) -> Result<GetResult> {
        self.check(location)?;
        self.inner.get_opts(location, options).await
    }

    async fn get_ranges(&self, location: &Path, ranges: &[Range<u64>]) -> Result<Vec<Bytes>> {
        self.check(location)?;
        self.inner.get_ranges(location, ranges).await
    }

    fn delete_stream(
        &self,
        locations: BoxStream<'static, Result<Path>>,
    ) -> BoxStream<'static, Result<Path>> {
        let root = self.root.clone();
        let checked = locations.map(move |location| {
            let location = location?;
            check(&root, &location)?;
            Ok(location)
        });
        self.inner.delete_stream(checked.boxed())
    }

    fn list(&self, prefix: Option<&Path>) -> BoxStream<'static, Result<ObjectMeta>> {
        match self.check_prefix(prefix) {
            Ok(prefix) => self.inner.list(Some(&prefix)),
            Err(e) => stream::once(future::ready(Err(e))).boxed(),
        }
    }

    fn list_with_offset(
        &self,
        prefix: Option<&Path>,
        offset: &Path,
    ) -> BoxStream<'static, Result<ObjectMeta>> {
        match self.check_prefix(prefix) {
            Ok(prefix) => self.inner.list_with_offset(Some(&prefix), offset),
            Err(e) => stream::once(future::ready(Err(e))).boxed(),
        }
    }

    async fn list_with_delimiter(&self, prefix: Option<&Path>) -> Result<ListResult> {
        let prefix = self.check_prefix(prefix)?;
        self.inner.list_with_delimiter(Some(&prefix)).await
    }

    async fn copy_opts(&self, from: &Path, to: &Path, options: CopyOptions) -> Result<()> {
        self.check(from)?;
        self.check(to)?;
        self.inner.copy_opts(from, to, options).await
    }

    async fn rename_opts(&self, from: &Path, to: &Path, options: RenameOptions) -> Result<()> {
        self.check(from)?;
        self.check(to)?;
        self.inner.rename_opts(from, to, options).await
    }
}

#[async_trait]
impl Signer for Scoped<dyn Signer> {
    // `signed_urls` is built on this, so it is checked too.
    async fn signed_url(
        &self,
        method: Method,
        path: &Path,
        expires_in: Duration,
    ) -> Result<url::Url> {
        self.check(path)?;
        self.inner.signed_url(method, path, expires_in).await
    }
}
