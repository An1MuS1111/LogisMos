//! Writes, reads and lists one object in the landing bucket.
//!
//! Needs `.cargo/config.toml` (copy `.cargo/config.toml.example`) and a running RustFS:
//! `cargo run -p hermes-storage --example smoke`

use hermes_config::storage_config;
use hermes_storage::{BucketKind, ObjectKey, Storage};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let storage = Storage::from_config(storage_config())?;
    let landing = storage.bucket(BucketKind::Landing);
    let key = ObjectKey::new("test/file.txt")?;

    landing.put(&key, "hello from hermes").await?;

    for key in landing.list_keys("test/").await? {
        println!("key: {key}");
    }

    let object = landing.get(&key).await?;
    println!("the object: {:?}", String::from_utf8(object.to_vec())?);

    Ok(())
}
