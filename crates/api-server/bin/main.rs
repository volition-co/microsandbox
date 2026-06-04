//! Entry point for the `msb-api` binary.

use std::net::SocketAddr;

use microsandbox_api_server::ServerConfig;

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let addr = std::env::var("MSB_API_ADDR")
        .ok()
        .map(|value| value.parse())
        .transpose()?
        .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 5555)));

    microsandbox_api_server::serve(ServerConfig { addr }).await
}
