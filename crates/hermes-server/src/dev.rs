#[cfg(not(debug_assertions))]
compile_error!("the `dev` feature must not be used in release builds");

const DEV_DB_HOST: &str = "localhost";

pub async fn init() -> anyhow::Result<()> {
    Ok(())
}
