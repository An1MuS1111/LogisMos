use std::{sync::Arc, time::Duration};

use bytes::Bytes;
use futures::{TryStreamExt, stream};
use object_store::{ObjectStoreExt, RetryConfig, aws::AmazonS3Builder, path::Path};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use super::BucketHandle;
use uuid::Uuid;

use crate::{
    ObjectKey, PutOptions, PutOutcome, StorageError, StorageResult, TableLocation, TenantId,
};

fn key(key: &str) -> ObjectKey {
    ObjectKey::new(key).unwrap()
}

async fn bucket_with(keys: &[&str]) -> BucketHandle {
    let bucket = BucketHandle::in_memory();
    for k in keys {
        bucket.put(&key(k), "x").await.unwrap();
    }
    bucket
}

fn names(keys: &[ObjectKey]) -> Vec<&str> {
    keys.iter().map(ObjectKey::as_str).collect()
}

#[tokio::test]
async fn reads_back_what_was_written() {
    let bucket = BucketHandle::in_memory();
    let k = key("a/b.txt");
    let options = PutOptions {
        content_type: Some("text/plain".into()),
        ..Default::default()
    };
    bucket.put_with(&k, "hello world", options).await.unwrap();

    assert_eq!(bucket.get(&k).await.unwrap(), "hello world");
    assert_eq!(bucket.get_range(&k, 6..11).await.unwrap(), "world");
    assert_eq!(
        bucket.get_ranges(&k, &[0..1, 6..7]).await.unwrap(),
        ["h", "w"]
    );

    let chunks: Vec<Bytes> = bucket
        .get_stream(&k)
        .await
        .unwrap()
        .try_collect()
        .await
        .unwrap();
    assert_eq!(chunks.concat(), b"hello world");

    let info = bucket.head(&k).await.unwrap().unwrap();
    assert_eq!((info.key, info.size), (k, 11));
    assert_eq!(info.content_type.as_deref(), Some("text/plain"));
}

#[tokio::test]
async fn missing_objects() {
    let bucket = BucketHandle::in_memory();
    let k = key("nope");

    assert!(matches!(
        bucket.get(&k).await,
        Err(StorageError::NotFound { .. })
    ));
    assert_eq!(bucket.head(&k).await.unwrap(), None);
    assert!(!bucket.exists(&k).await.unwrap());
    bucket.delete(&k).await.unwrap();
    bucket.delete_many([k]).await.unwrap();
}

#[tokio::test]
async fn put_if_absent_keeps_the_first_write() {
    let bucket = BucketHandle::in_memory();
    let k = key("log/0.json");

    let first = bucket.put_if_absent(&k, "one").await.unwrap();
    assert!(matches!(first, PutOutcome::Created { .. }));
    let second = bucket.put_if_absent(&k, "two").await.unwrap();
    assert_eq!(second, PutOutcome::AlreadyExists);
    assert_eq!(bucket.get(&k).await.unwrap(), "one");
}

#[tokio::test]
async fn put_if_match_rejects_a_stale_etag() {
    let bucket = BucketHandle::in_memory();
    let k = key("state");

    let old = bucket.put(&k, "one").await.unwrap().unwrap();
    bucket.put_if_match(&k, "two", &old).await.unwrap();
    assert!(matches!(
        bucket.put_if_match(&k, "three", &old).await,
        Err(StorageError::PreconditionFailed { .. })
    ));
    assert_eq!(bucket.get(&k).await.unwrap(), "two");
}

#[tokio::test]
async fn uploads_streams_of_any_shape() {
    let bucket = BucketHandle::in_memory();
    let k = key("big");
    let data: Vec<u8> = (0..100).collect();

    // Empty, below, at, just above, and several times the part size.
    for len in [0, 9, 10, 11, 20, 95] {
        for chunk_size in [1, 7, 10, 64] {
            let chunks: Vec<_> = data[..len]
                .chunks(chunk_size)
                .map(|c| Ok::<_, std::io::Error>(Bytes::copy_from_slice(c)))
                .collect();
            bucket.upload(&k, stream::iter(chunks), 10).await.unwrap();
            assert_eq!(bucket.get(&k).await.unwrap(), data[..len]);
        }
    }
}

#[tokio::test]
async fn failed_stream_leaves_no_object() {
    let bucket = BucketHandle::in_memory();
    let k = key("big");
    let chunks = [
        Ok(Bytes::from(vec![0; 25])),
        Err(std::io::Error::other("disk died")),
    ];

    assert!(matches!(
        bucket.upload(&k, stream::iter(chunks), 10).await,
        Err(StorageError::ReadInput { .. })
    ));
    assert!(!bucket.exists(&k).await.unwrap());
}

#[tokio::test]
async fn prefixes_behave_like_folders() {
    let bucket = bucket_with(&["a/1", "a/b/2", "ab/3", "top"]).await;

    for prefix in ["a", "a/"] {
        assert_eq!(
            names(&bucket.list_keys(prefix).await.unwrap()),
            ["a/1", "a/b/2"]
        );
    }
    assert_eq!(bucket.list_keys("").await.unwrap().len(), 4);

    let dir = bucket.list_dir("a").await.unwrap();
    assert_eq!(dir.dirs, ["a/b/"]);
    assert_eq!(dir.objects[0].key, key("a/1"));
    assert_eq!(bucket.list_dir("").await.unwrap().dirs, ["a/", "ab/"]);
}

#[tokio::test]
async fn delete_prefix_stays_inside_the_folder() {
    let bucket = bucket_with(&["a/1", "a/b/2", "ab/3"]).await;

    assert!(bucket.delete_prefix("").await.is_err());
    assert_eq!(bucket.delete_prefix("a/").await.unwrap(), 2);
    assert_eq!(names(&bucket.list_keys("").await.unwrap()), ["ab/3"]);
}

#[tokio::test]
async fn copy_and_rename() {
    let bucket = bucket_with(&["a"]).await;

    bucket.copy(&key("a"), &key("b")).await.unwrap();
    bucket.rename(&key("b"), &key("c")).await.unwrap();
    bucket.rename(&key("a"), &key("a")).await.unwrap();
    assert_eq!(names(&bucket.list_keys("").await.unwrap()), ["a", "c"]);
}

fn tenant(id: &str) -> TenantId {
    TenantId::new(id).unwrap()
}

fn assert_denied<T: std::fmt::Debug>(result: StorageResult<T>) {
    assert!(
        matches!(result, Err(StorageError::PermissionDenied { .. })),
        "{result:?}"
    );
}

#[tokio::test]
async fn tenant_handles_work_inside_their_folder() {
    let bucket = bucket_with(&["t/acme/a", "t/acme/d/b", "t/other/c", "scratch/x"]).await;
    let acme = bucket.for_tenant(&tenant("acme"));

    assert_eq!(
        names(&acme.list_keys("").await.unwrap()),
        ["t/acme/a", "t/acme/d/b"]
    );
    assert_eq!(acme.list_dir("").await.unwrap().dirs, ["t/acme/d/"]);
    assert_eq!(acme.get(&key("t/acme/a")).await.unwrap(), "x");
    acme.rename(&key("t/acme/a"), &key("t/acme/z"))
        .await
        .unwrap();
    assert_eq!(acme.delete_prefix("t/acme").await.unwrap(), 2);
    assert_eq!(bucket.list_keys("").await.unwrap().len(), 2);
}

#[tokio::test]
async fn tenant_handles_cannot_leave_their_folder() {
    let keys = ["scratch/x", "t/acme/mine", "t/acme2/a", "t/other/a", "top"];
    let bucket = bucket_with(&keys).await;
    let acme = bucket.for_tenant(&tenant("acme"));
    let mine = key("t/acme/mine");

    // "t/acme2" shares a name prefix; "t/acme" is the folder itself, not something in it.
    for outside in ["t/other/a", "t/acme2/a", "t/acme", "scratch/x", "top"] {
        let k = key(outside);
        assert_denied(acme.get(&k).await);
        assert_denied(acme.get_stream(&k).await.map(|_| ()));
        assert_denied(acme.get_range(&k, 0..1).await);
        assert_denied(acme.get_ranges(&k, &[0..1, 0..1]).await);
        assert_denied(acme.head(&k).await);
        assert_denied(acme.put(&k, "y").await);
        assert_denied(acme.put_if_absent(&k, "y").await);
        assert_denied(acme.put_if_match(&k, "y", "0").await);
        let big = stream::iter([Ok::<_, std::io::Error>(Bytes::from(vec![0; 25]))]);
        assert_denied(acme.upload(&k, big, 10).await);
        assert_denied(acme.delete(&k).await);
        assert_denied(acme.delete_many([k.clone()]).await);
        assert_denied(acme.copy(&k, &mine).await);
        assert_denied(acme.copy(&mine, &k).await);
        assert_denied(acme.rename(&k, &mine).await);
        assert_denied(acme.rename(&mine, &k).await);

        let raw = acme.as_object_store();
        assert!(raw.get(&Path::from(outside)).await.is_err());
        assert!(raw.delete(&Path::from(outside)).await.is_err());
    }
    for outside in ["t", "t/other", "t/acme2", "scratch"] {
        assert_denied(acme.list_keys(outside).await);
        assert_denied(acme.list_dir(outside).await);
        assert_denied(acme.delete_prefix(outside).await);
    }
    // Scoping again can only narrow access, never switch tenant.
    assert_denied(
        acme.for_tenant(&tenant("other"))
            .get(&key("t/other/a"))
            .await,
    );

    assert_eq!(names(&bucket.list_keys("").await.unwrap()), keys);
}

#[tokio::test]
async fn tenant_presigned_urls_are_limited_too() {
    let acme = bucket_answering("").await.for_tenant(&tenant("acme"));
    let ttl = Duration::from_secs(60);

    assert!(acme.presigned_get(&key("t/acme/a"), ttl).await.is_ok());
    assert_denied(acme.presigned_get(&key("t/other/a"), ttl).await);
    assert_denied(acme.presigned_put(&key("t/other/a"), ttl).await);
}

#[tokio::test]
async fn table_store_is_rooted_at_the_table() {
    let bucket = BucketHandle::in_memory();
    let table = TableLocation::new(&tenant("acme"), Uuid::from_u128(1));
    let log = Path::from("_delta_log/0.json");

    let acme = bucket.for_tenant(&tenant("acme"));
    acme.table_store(&table)
        .put(&log, "{}".into())
        .await
        .unwrap();
    let k = table.key("_delta_log/0.json").unwrap();
    assert_eq!(bucket.get(&k).await.unwrap(), "{}");

    let other = bucket.for_tenant(&tenant("other"));
    assert!(other.table_store(&table).get(&log).await.is_err());
}

/// An S3 bucket on a fake server that answers every request with `response`.
async fn bucket_answering(response: &'static str) -> BucketHandle {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());

    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let _ = socket.read(&mut [0; 4096]).await;
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });

    let store = AmazonS3Builder::new()
        .with_bucket_name("test")
        .with_region("us-east-1")
        .with_access_key_id("id")
        .with_secret_access_key("secret")
        .with_endpoint(endpoint)
        .with_allow_http(true)
        .with_retry(RetryConfig {
            max_retries: 0,
            ..Default::default()
        })
        .build()
        .unwrap();
    BucketHandle::from_s3("test", Arc::new(store))
}

#[tokio::test]
async fn server_errors_are_transient() {
    for (response, transient) in [
        (
            "HTTP/1.1 503 Slow Down\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
            true,
        ),
        (
            "HTTP/1.1 429 Too Many\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
            true,
        ),
        (
            "HTTP/1.1 400 Bad\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
            false,
        ),
    ] {
        let err = bucket_answering(response).await.get(&key("k")).await;
        assert_eq!(err.unwrap_err().is_transient(), transient, "{response}");
    }

    let denied = "HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    assert!(matches!(
        bucket_answering(denied).await.get(&key("k")).await,
        Err(StorageError::PermissionDenied { .. })
    ));
}
