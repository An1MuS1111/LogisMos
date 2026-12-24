use anyhow::Context;
use hermes_config::{DbConfig, db_config};
use sqlx::postgres::PgConnectOptions;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Pool, Postgres};
use std::time::Duration;
use tracing_subscriber::EnvFilter;

#[cfg(feature = "dev")]
mod dev;

type DB = Pool<Postgres>;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // -- init logging
    init_tracing();

    // -- connnecting to database
    let db_cfg = db_config();
    let db = new_db_pool(db_cfg)
        .await
        .context("could not connect to postgres")?;
    tracing::info!("connected to Postgres");

    #[cfg(feature = "dev")]
    dev::init().await?;

    // start the server here, using `db`
    db.close().await;
    Ok(())
}

fn init_tracing() {
    let dev = cfg!(feature = "dev");

    // RUST_LOG wins if it is set.
    let default = if dev { "info,hermes=debug" } else { "info" };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));

    let logs = tracing_subscriber::fmt().with_env_filter(filter);
    if dev {
        logs.without_time().init();
    } else {
        logs.json().init();
    }
}

async fn new_db_pool(config: &DbConfig) -> Result<DB, sqlx::Error> {
    let options = PgConnectOptions::new()
        .host(&config.host)
        .port(config.port)
        .username(&config.user)
        .password(&config.password)
        .database(&config.name);

    PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(options)
        .await
}
