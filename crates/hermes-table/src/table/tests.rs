use deltalake_core::arrow::{
    array::{ArrayRef, AsArray, Int64Array, StringArray},
    datatypes::{DataType, Field, Int64Type},
};
use futures::future::join_all;
use hermes_storage::TenantId;
use uuid::Uuid;

use super::*;

fn location(tenant: &str) -> TableLocation {
    TableLocation::new(&TenantId::new(tenant).unwrap(), Uuid::from_u128(1))
}

fn schema() -> Schema {
    Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("city", DataType::Utf8, true),
    ])
}

fn batch(ids: &[i64], city: &str) -> RecordBatch {
    let cities = StringArray::from(vec![city; ids.len()]);
    RecordBatch::try_new(
        Arc::new(schema()),
        vec![Arc::new(Int64Array::from(ids.to_vec())), Arc::new(cities)],
    )
    .unwrap()
}

async fn ids(table: &Table) -> Vec<i64> {
    let batches: Vec<_> = table
        .read_columns(&["id"])
        .await
        .unwrap()
        .try_collect()
        .await
        .unwrap();
    let mut ids: Vec<i64> = batches
        .iter()
        .flat_map(|b| b.column(0).as_primitive::<Int64Type>().values().to_vec())
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn create_append_read() {
    let bucket = BucketHandle::in_memory();
    let at = location("acme");

    let mut table = Table::create(&bucket, &at, &schema(), &[]).await.unwrap();
    assert_eq!(table.version(), 0);
    assert!(ids(&table).await.is_empty());

    let batches = [batch(&[1, 2], "Pune"), batch(&[3], "Oslo")];
    assert_eq!(table.append(batches).await.unwrap(), 1);
    assert_eq!(ids(&table).await, [1, 2, 3]);

    let reopened = Table::open(&bucket, &at).await.unwrap();
    assert_eq!(reopened.version(), 1);
    assert_eq!(*reopened.schema().unwrap(), schema());
    let rows: Vec<_> = reopened.read().await.unwrap().try_collect().await.unwrap();
    assert_eq!(rows.iter().map(RecordBatch::num_rows).sum::<usize>(), 3);
    assert_eq!(rows[0].num_columns(), 2);
}

#[tokio::test]
async fn handles_keep_their_version_until_refreshed() {
    let bucket = BucketHandle::in_memory();
    let at = location("acme");
    let mut writer = Table::create(&bucket, &at, &schema(), &[]).await.unwrap();
    let mut reader = writer.clone();

    writer.append([batch(&[1], "a")]).await.unwrap();
    writer.append([batch(&[2], "a")]).await.unwrap();

    assert!(ids(&reader).await.is_empty());
    reader.refresh().await.unwrap();
    assert_eq!(ids(&reader).await, [1, 2]);

    let old = Table::open_version(&bucket, &at, 1).await.unwrap();
    assert_eq!(ids(&old).await, [1]);
}

#[tokio::test]
async fn partitioned_tables() {
    let bucket = BucketHandle::in_memory();
    let at = location("acme");
    let mut table = Table::create(&bucket, &at, &schema(), &["city"])
        .await
        .unwrap();
    table
        .append([batch(&[1, 2], "Pune"), batch(&[3], "Oslo")])
        .await
        .unwrap();

    assert_eq!(ids(&table).await, [1, 2, 3]);
    let dirs = bucket.list_dir(&at.prefix()).await.unwrap().dirs;
    assert!(dirs.iter().any(|d| d.ends_with("/city=Oslo/")), "{dirs:?}");
}

#[tokio::test]
async fn missing_and_duplicate_tables() {
    let bucket = BucketHandle::in_memory();
    let at = location("acme");

    assert!(matches!(
        Table::open(&bucket, &at).await,
        Err(TableError::NotFound { .. })
    ));
    Table::create(&bucket, &at, &schema(), &[]).await.unwrap();
    assert!(matches!(
        Table::create(&bucket, &at, &schema(), &[]).await,
        Err(TableError::AlreadyExists { .. })
    ));
    // The table exists, that version does not.
    assert!(matches!(
        Table::open_version(&bucket, &at, 9).await,
        Err(TableError::Delta { .. })
    ));
}

#[tokio::test]
async fn invalid_definitions_are_rejected() {
    let bucket = BucketHandle::in_memory();
    let at = location("acme");

    for (schema, partitions) in [(Schema::empty(), &[][..]), (schema(), &["nope"][..])] {
        assert!(matches!(
            Table::create(&bucket, &at, &schema, partitions).await,
            Err(TableError::InvalidSchema { .. })
        ));
    }
    assert!(bucket.list_keys("").await.unwrap().is_empty());
}

#[tokio::test]
async fn bad_appends_change_nothing() {
    let bucket = BucketHandle::in_memory();
    let mut table = Table::create(&bucket, &location("acme"), &schema(), &[])
        .await
        .unwrap();

    let id: ArrayRef = Arc::new(Int64Array::from(vec![1]));
    let null_id: ArrayRef = Arc::new(Int64Array::from(vec![None]));
    let text: ArrayRef = Arc::new(StringArray::from(vec!["x"]));
    let columns = |columns: &[(&str, &ArrayRef)]| {
        let columns = columns
            .iter()
            .map(|(name, values)| (*name, Arc::clone(values)));
        RecordBatch::try_from_iter(columns).unwrap()
    };

    for (name, batches) in [
        (
            "extra",
            vec![columns(&[("id", &id), ("city", &text), ("extra", &text)])],
        ),
        ("renamed", vec![columns(&[("id", &id), ("town", &text)])]),
        ("missing", vec![columns(&[("city", &text)])]),
        (
            "wrong type",
            vec![columns(&[("id", &text), ("city", &text)])],
        ),
        ("null", vec![columns(&[("id", &null_id), ("city", &text)])]),
        ("mixed", vec![batch(&[1], "a"), columns(&[("id", &id)])]),
    ] {
        let err = table.append(batches).await.expect_err(name);
        assert!(
            matches!(err, TableError::SchemaMismatch { .. }),
            "{name}: {err:?}"
        );
    }

    assert_eq!(table.append([]).await.unwrap(), 0);
    assert_eq!(table.append([batch(&[], "a")]).await.unwrap(), 0);
    table.refresh().await.unwrap();
    assert_eq!(table.version(), 0);
}

#[tokio::test]
async fn appends_are_fitted_to_the_table() {
    let bucket = BucketHandle::in_memory();
    let mut table = Table::create(&bucket, &location("acme"), &schema(), &[])
        .await
        .unwrap();

    // Other column order and types, and not the same ones in every batch.
    let city: ArrayRef = Arc::new(StringArray::from(vec!["Oslo"]));
    let id: ArrayRef = Arc::new(StringArray::from(vec!["12"]));
    let reordered = RecordBatch::try_from_iter([("city", city), ("id", id)]).unwrap();
    table
        .append([batch(&[1], "Pune"), reordered])
        .await
        .unwrap();

    assert_eq!(ids(&table).await, [1, 12]);
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_creates_have_one_winner() {
    let (lake, location) = (BucketHandle::in_memory(), location("acme"));
    let results = join_all((0..8).map(|i| {
        let (lake, location) = (lake.clone(), location.clone());
        // Different schemas, so a loser that replaces the winner's would be noticed.
        let schema = Schema::new(vec![Field::new(format!("c{i}"), DataType::Int64, true)]);
        tokio::spawn(async move { Table::create(&lake, &location, &schema, &[]).await })
    }))
    .await;

    let mut created = Vec::new();
    for result in results {
        match result.unwrap() {
            Ok(table) => created.push(table),
            Err(TableError::AlreadyExists { .. }) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
    assert_eq!(created.len(), 1);

    let table = Table::open(&lake, &location).await.unwrap();
    assert_eq!(table.version(), 0);
    assert_eq!(table.schema().unwrap(), created[0].schema().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_appends_all_land() {
    let bucket = BucketHandle::in_memory();
    let table = Table::create(&bucket, &location("acme"), &schema(), &[])
        .await
        .unwrap();

    // Every writer starts from version 0, so all but one have to retry their commit.
    join_all((0..8).map(|i| {
        let mut table = table.clone();
        tokio::spawn(async move { table.append([batch(&[i], "a")]).await.unwrap() })
    }))
    .await
    .into_iter()
    .for_each(|r| assert!(r.unwrap() > 0));

    let table = Table::open(&bucket, &location("acme")).await.unwrap();
    assert_eq!(table.version(), 8);
    assert_eq!(ids(&table).await, (0..8).collect::<Vec<_>>());
}

#[tokio::test]
async fn tenant_buckets_only_reach_their_own_tables() {
    let bucket = BucketHandle::in_memory();
    let acme = bucket.for_tenant(&TenantId::new("acme").unwrap());

    let mut table = Table::create(&acme, &location("acme"), &schema(), &[])
        .await
        .unwrap();
    table.append([batch(&[1], "a")]).await.unwrap();
    assert_eq!(ids(&table).await, [1]);

    Table::create(&bucket, &location("other"), &schema(), &[])
        .await
        .unwrap();
    assert!(Table::open(&acme, &location("other")).await.is_err());
}
