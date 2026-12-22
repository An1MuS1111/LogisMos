//! Tests against a real RustFS. Run them with `docker/rustfs/test.sh`.
//!
//! They share one server, so they run one at a time, each on a table of its own.

mod common;

use std::{ops::Range, sync::Arc};

use common::storage;
use futures::{TryStreamExt, future::join_all};
use hermes_storage::{BucketHandle, BucketKind, LandingKey, TableLocation, TenantId};
use hermes_table::{
    Table, TableError,
    arrow::{
        array::{AsArray, Int64Array, RecordBatch, StringArray},
        datatypes::{DataType, Field, Int64Type, Schema},
    },
};
use serial_test::serial;
use uuid::Uuid;

fn tenant(id: &str) -> TenantId {
    TenantId::new(id).unwrap()
}

/// The tenant's lake bucket and an unused table location in it.
async fn new_table_location(table: u128) -> (BucketHandle, TableLocation) {
    let tenant = tenant("acme");
    let lake = storage()
        .for_tenant(&tenant)
        .bucket(BucketKind::Lake)
        .clone();
    let location = TableLocation::new(&tenant, Uuid::from_u128(table));
    lake.delete_prefix(&location.prefix()).await.unwrap();
    (lake, location)
}

fn schema() -> Schema {
    Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("city", DataType::Utf8, true),
    ])
}

fn rows(ids: Range<i64>) -> RecordBatch {
    let city = |id| if id % 2 == 0 { "Pune" } else { "São Paulo" };
    let cities = StringArray::from_iter_values(ids.clone().map(city));
    let ids = Int64Array::from_iter_values(ids);
    RecordBatch::try_new(Arc::new(schema()), vec![Arc::new(ids), Arc::new(cities)]).unwrap()
}

async fn ids(table: &Table) -> Vec<i64> {
    let stream = table.read_columns(&["id"]).await.unwrap();
    let batches: Vec<_> = stream.try_collect().await.unwrap();
    let mut ids: Vec<i64> = batches
        .iter()
        .flat_map(|b| b.column(0).as_primitive::<Int64Type>().values().to_vec())
        .collect();
    ids.sort();
    ids
}

#[tokio::test(flavor = "multi_thread")]
#[serial]
#[ignore = "needs RustFS"]
async fn racing_creates_have_one_winner() {
    let (lake, location) = new_table_location(1).await;
    assert!(matches!(
        Table::open(&lake, &location).await,
        Err(TableError::NotFound { .. })
    ));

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
#[serial]
#[ignore = "needs RustFS"]
async fn racing_appends_lose_nothing() {
    let (lake, location) = new_table_location(2).await;
    let table = Table::create(&lake, &location, &schema(), &["city"])
        .await
        .unwrap();

    // Every writer starts from version 0, so all but one have to retry their commit.
    let appends = join_all((0..8).map(|i| {
        let mut table = table.clone();
        tokio::spawn(async move { table.append([rows(i * 1000..(i + 1) * 1000)]).await })
    }))
    .await;
    for result in appends {
        result.unwrap().unwrap();
    }

    let table = Table::open(&lake, &location).await.unwrap();
    assert_eq!(table.version(), 8);
    assert_eq!(ids(&table).await, (0..8000).collect::<Vec<_>>());
}

/// delta-rs writes a checkpoint every 100 commits and then reads the table through it.
#[tokio::test(flavor = "multi_thread")]
#[serial]
#[ignore = "needs RustFS"]
async fn long_histories_use_checkpoints() {
    let (lake, location) = new_table_location(3).await;
    let mut table = Table::create(&lake, &location, &schema(), &[])
        .await
        .unwrap();
    for i in 0..105 {
        table.append([rows(i..i + 1)]).await.unwrap();
    }

    let files = lake.list_keys(&location.prefix()).await.unwrap();
    assert!(
        files.iter().any(|f| f.as_str().contains(".checkpoint.")),
        "no checkpoint was written"
    );

    let latest = Table::open(&lake, &location).await.unwrap();
    assert_eq!(latest.version(), 105);
    assert_eq!(ids(&latest).await, (0..105).collect::<Vec<_>>());
    let old = Table::open_version(&lake, &location, 10).await.unwrap();
    assert_eq!(ids(&old).await, (0..10).collect::<Vec<_>>());
}

/// The whole path: a raw file lands, is loaded into a table, and only its owner can read it.
#[tokio::test(flavor = "multi_thread")]
#[serial]
#[ignore = "needs RustFS"]
async fn from_landing_file_to_table() {
    let (lake, location) = new_table_location(4).await;
    let landing = storage()
        .for_tenant(&tenant("acme"))
        .bucket(BucketKind::Landing)
        .clone();
    let date = "2026-03-07".parse().unwrap();
    let ingest = Uuid::from_u128(4);
    let file = LandingKey::new(&tenant("acme"), "shop", date, ingest, "orders.csv").unwrap();
    landing.put(file.key(), "1,Pune\n2,Oslo\n").await.unwrap();

    let raw = landing.get(file.key()).await.unwrap();
    let (order_ids, cities): (Vec<i64>, Vec<&str>) = std::str::from_utf8(&raw)
        .unwrap()
        .lines()
        .map(|line| line.split_once(',').unwrap())
        .map(|(id, city)| (id.parse::<i64>().unwrap(), city))
        .unzip();
    let batch = RecordBatch::try_new(
        Arc::new(schema()),
        vec![
            Arc::new(Int64Array::from(order_ids)),
            Arc::new(StringArray::from(cities)),
        ],
    )
    .unwrap();

    let mut table = Table::create(&lake, &location, &schema(), &[])
        .await
        .unwrap();
    table.append([batch]).await.unwrap();
    assert_eq!(ids(&table).await, [1, 2]);

    let other = storage()
        .for_tenant(&tenant("other"))
        .bucket(BucketKind::Lake)
        .clone();
    assert!(Table::open(&other, &location).await.is_err());
}
