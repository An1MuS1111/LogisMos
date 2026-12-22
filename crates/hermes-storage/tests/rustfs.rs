//! Tests against a real RustFS. Run them with `docker/rustfs/test.sh`.
//!
//! They share one server, so they run one at a time, each starting from an empty bucket.

mod common;

use std::time::Duration;

use bytes::Bytes;
use common::{storage, storage_with_secret};
use futures::{StreamExt, TryStreamExt, future::join_all, stream};
use hermes_storage::{
    BucketHandle, BucketKind, LandingKey, ObjectKey, PutOptions, PutOutcome, StorageError,
    TenantId, scratch_key,
};
use serial_test::serial;
use uuid::Uuid;

const MIB: usize = 1024 * 1024;

fn key(key: &str) -> ObjectKey {
    ObjectKey::new(key).unwrap()
}

async fn empty_bucket(kind: BucketKind) -> BucketHandle {
    let bucket = storage().bucket(kind).clone();
    let keys = bucket.list_keys("").await.unwrap();
    bucket.delete_many(keys).await.unwrap();
    bucket
}

#[tokio::test]
#[serial]
#[ignore = "needs RustFS"]
async fn objects_round_trip() {
    let bucket = empty_bucket(BucketKind::Artifacts).await;
    // Characters that must survive URL encoding and request signing.
    let k = key("a/x y+ü=1%.txt");
    let options = PutOptions {
        content_type: Some("text/plain".into()),
        metadata: [("owner".into(), "me".into())].into(),
        tags: [("env".into(), "test".into())].into(),
    };
    let etag = bucket.put_with(&k, "hello world", options).await.unwrap();

    let info = bucket.head(&k).await.unwrap().unwrap();
    assert_eq!((&info.key, info.size, info.etag), (&k, 11, etag));
    assert_eq!(info.content_type.as_deref(), Some("text/plain"));

    assert_eq!(bucket.get(&k).await.unwrap(), "hello world");
    assert_eq!(bucket.get_range(&k, 6..11).await.unwrap(), "world");
    let ranges = bucket.get_ranges(&k, &[0..5, 6..11]).await.unwrap();
    assert_eq!(ranges, ["hello", "world"]);

    bucket.copy(&k, &key("copy")).await.unwrap();
    bucket.rename(&k, &key("moved")).await.unwrap();
    assert!(!bucket.exists(&k).await.unwrap());
    assert_eq!(bucket.get(&key("moved")).await.unwrap(), "hello world");
    assert_eq!(bucket.get(&key("copy")).await.unwrap(), "hello world");
}

#[tokio::test]
#[serial]
#[ignore = "needs RustFS"]
async fn missing_objects_and_wrong_credentials() {
    let bucket = empty_bucket(BucketKind::Artifacts).await;
    let k = key("nope");

    assert!(matches!(
        bucket.get(&k).await,
        Err(StorageError::NotFound { .. })
    ));
    assert_eq!(bucket.head(&k).await.unwrap(), None);
    bucket.delete(&k).await.unwrap();
    bucket.delete_many([k.clone()]).await.unwrap();

    let intruder = storage_with_secret("wrong");
    assert!(matches!(
        intruder.bucket(BucketKind::Artifacts).get(&k).await,
        Err(StorageError::PermissionDenied { .. })
    ));
}

/// Delta commits are only safe if this holds.
#[tokio::test(flavor = "multi_thread")]
#[serial]
#[ignore = "needs RustFS"]
async fn racing_conditional_writes_have_one_winner() {
    const WRITERS: usize = 32;
    let bucket = empty_bucket(BucketKind::Lake).await;

    for round in 0..10 {
        let k = key(&format!("log/{round}.json"));

        let creates = join_all((0..WRITERS).map(|i| {
            let (bucket, k) = (bucket.clone(), k.clone());
            tokio::spawn(async move { bucket.put_if_absent(&k, format!("create {i}")).await })
        }))
        .await;
        let winners: Vec<_> = creates
            .into_iter()
            .map(|result| result.unwrap().unwrap())
            .enumerate()
            .filter(|(_, outcome)| matches!(outcome, PutOutcome::Created { .. }))
            .map(|(i, _)| format!("create {i}"))
            .collect();
        assert_eq!(winners.len(), 1, "round {round}: {winners:?}");
        assert_eq!(bucket.get(&k).await.unwrap(), winners[0]);

        let etag = bucket.head(&k).await.unwrap().unwrap().etag.unwrap();
        let updates = join_all((0..WRITERS).map(|i| {
            let (bucket, k, etag) = (bucket.clone(), k.clone(), etag.clone());
            tokio::spawn(async move { bucket.put_if_match(&k, format!("update {i}"), etag).await })
        }))
        .await;
        let mut winners = Vec::new();
        for (i, result) in updates.into_iter().enumerate() {
            match result.unwrap() {
                Ok(_) => winners.push(format!("update {i}")),
                Err(StorageError::PreconditionFailed { .. }) => {}
                Err(e) => panic!("round {round}: {e:?}"),
            }
        }
        assert_eq!(winners.len(), 1, "round {round}: {winners:?}");
        assert_eq!(bucket.get(&k).await.unwrap(), winners[0]);
    }

    assert!(matches!(
        bucket.put_if_match(&key("nope"), "x", "\"etag\"").await,
        Err(StorageError::PreconditionFailed { .. })
    ));
}

#[tokio::test]
#[serial]
#[ignore = "needs RustFS"]
async fn large_uploads() {
    let bucket = empty_bucket(BucketKind::Landing).await;
    let k = key("big.bin");
    // Three parts, each different, so swapped parts would be noticed.
    let data: Vec<u8> = (0..(35 * MIB / 4) as u32)
        .flat_map(u32::to_le_bytes)
        .collect();
    let path = std::env::temp_dir().join(format!("hermes-test-{}", std::process::id()));

    std::fs::write(&path, &data).unwrap();
    let uploaded = bucket.put_file(&k, &path).await;
    std::fs::write(&path, b"").unwrap();
    let uploaded_empty = bucket.put_file(&key("empty"), &path).await;
    std::fs::remove_file(&path).unwrap();
    uploaded.unwrap();
    uploaded_empty.unwrap();

    let chunks: Vec<Bytes> = bucket
        .get_stream(&k)
        .await
        .unwrap()
        .try_collect()
        .await
        .unwrap();
    assert!(chunks.concat() == data, "the object differs from the file");
    assert!(bucket.get(&key("empty")).await.unwrap().is_empty());

    let failing = stream::iter((0..40).map(|i| match i {
        39 => Err(std::io::Error::other("source died")),
        _ => Ok(Bytes::from(vec![0; MIB])),
    }));
    assert!(matches!(
        bucket.put_stream(&key("failed"), failing).await,
        Err(StorageError::ReadInput { .. })
    ));
    assert!(!bucket.exists(&key("failed")).await.unwrap());
}

/// S3 lists and deletes at most 1,000 objects per request.
#[tokio::test]
#[serial]
#[ignore = "needs RustFS"]
async fn listing_and_deleting_span_pages() {
    let bucket = empty_bucket(BucketKind::Landing).await;
    stream::iter(0..2100)
        .for_each_concurrent(32, |i| {
            let bucket = bucket.clone();
            async move {
                let k = key(&format!("many/{i}"));
                bucket.put(&k, "x").await.unwrap();
            }
        })
        .await;
    bucket.put(&key("many2/keep"), "x").await.unwrap();

    assert_eq!(bucket.list_keys("many").await.unwrap().len(), 2100);
    let root = bucket.list_dir("").await.unwrap();
    assert_eq!(root.dirs, ["many/", "many2/"]);
    assert!(root.objects.is_empty());

    let some = (0..1050).map(|i| key(&format!("many/{i}")));
    bucket.delete_many(some).await.unwrap();
    assert_eq!(bucket.delete_prefix("many").await.unwrap(), 1050);
    assert_eq!(bucket.list_keys("").await.unwrap(), [key("many2/keep")]);
}

#[tokio::test]
#[serial]
#[ignore = "needs RustFS"]
async fn presigned_urls_work_without_credentials() {
    let bucket = empty_bucket(BucketKind::Artifacts).await;
    let k = key("via url.txt");
    let ttl = Duration::from_secs(60);
    let http = reqwest::Client::new();

    let put = bucket.presigned_put(&k, ttl).await.unwrap();
    let response = http.put(&put).body("sent by url").send().await.unwrap();
    assert!(response.status().is_success(), "{response:?}");

    let get = bucket.presigned_get(&k, ttl).await.unwrap();
    let body = http.get(&get).send().await.unwrap().text().await.unwrap();
    assert_eq!(body, "sent by url");

    // A URL signed for reading must not allow writing.
    let response = http.put(&get).body("overwritten").send().await.unwrap();
    assert!(response.status().is_client_error(), "{response:?}");
    assert_eq!(bucket.get(&k).await.unwrap(), "sent by url");
}

#[tokio::test]
#[serial]
#[ignore = "needs RustFS"]
async fn tenants_are_kept_apart() {
    let landing = empty_bucket(BucketKind::Landing).await;
    let system = empty_bucket(BucketKind::System).await;
    let (acme, acme2) = (
        TenantId::new("acme").unwrap(),
        TenantId::new("acme2").unwrap(),
    );
    let date = "2026-03-07".parse().unwrap();
    let file = LandingKey::new(&acme, "shop", date, Uuid::from_u128(1), "orders.csv").unwrap();

    let ours = landing.for_tenant(&acme);
    let theirs = landing.for_tenant(&acme2);
    ours.put(file.key(), "id\n1").await.unwrap();

    let batch = ours.list_keys(file.batch_prefix()).await.unwrap();
    assert_eq!(batch, [file.key().clone()]);
    assert!(theirs.list_keys("").await.unwrap().is_empty());
    assert!(matches!(
        theirs.get(file.key()).await,
        Err(StorageError::PermissionDenied { .. })
    ));
    assert!(matches!(
        theirs.delete(file.key()).await,
        Err(StorageError::PermissionDenied { .. })
    ));
    assert_eq!(landing.get(file.key()).await.unwrap(), "id\n1");

    let scratch = scratch_key(Uuid::from_u128(2), "sort/0").unwrap();
    system.put(&scratch, "x").await.unwrap();
    assert!(system.for_tenant(&acme).get(&scratch).await.is_err());
}
