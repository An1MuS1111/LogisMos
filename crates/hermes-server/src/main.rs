use anyhow::Context;
use hermes_config::{DbConfig, auth_config, db_config, server_config};
use sqlx::postgres::PgConnectOptions;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Pool, Postgres};
use std::{net::SocketAddr, time::Duration};
use tracing_subscriber::EnvFilter;

mod api;
#[cfg(feature = "dev")]
mod dev;

type DB = Pool<Postgres>;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // -- init logging
    init_tracing();

    // -- loading all settings first, to fail fast
    let db_cfg = db_config();
    let auth_cfg = auth_config();
    let addr = server_config().addr;

    // -- connnecting to database
    let db = new_db_pool(db_cfg)
        .await
        .context("could not connect to postgres")?;
    tracing::info!("connected to Postgres");

    #[cfg(feature = "dev")]
    dev::init().await?;

    hermes_auth::MIGRATOR
        .run(&db)
        .await
        .context("could not set up the database tables")?;

    // -- serving requests until Ctrl+C
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("could not listen on {addr}"))?;
    tracing::info!("listening on http://{addr}");
    tokio::spawn(api::session::delete_expired_forever(db.clone()));
    // The rate limits need to know the client's address.
    let app = api::router(db.clone(), auth_cfg).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;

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
