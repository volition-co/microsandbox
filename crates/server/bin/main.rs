//! Entry point for the `msb-server` binary.
//!
//! Starts the microsandbox HTTP API server. The server is a thin layer
//! over the microsandbox SDK and shares the same on-disk catalog as the
//! `msb` CLI, so sandboxes created through the API are visible to the
//! CLI and vice versa.
//!
//! The server spawns sandbox processes via the `msb` binary, so `msb`
//! must be resolvable: installed under `~/.microsandbox/bin`, available
//! on `PATH`, or pointed at by the `MSB_PATH` environment variable.

use std::net::SocketAddr;

use clap::Parser;
use microsandbox_server::{ServerConfig, serve};
use tracing_subscriber::EnvFilter;

//--------------------------------------------------------------------------------------------------
// Constants
//--------------------------------------------------------------------------------------------------

/// Environment variable consulted for the bearer token when `--api-key`
/// is not passed.
const API_KEY_ENV: &str = "MSB_SERVER_API_KEY";

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// microsandbox API server.
#[derive(Parser)]
#[command(
    name = "msb-server",
    version,
    about = format!("microsandbox API server v{}", env!("CARGO_PKG_VERSION"))
)]
struct Cli {
    /// Address to bind the HTTP listener to.
    #[arg(short, long, default_value = "127.0.0.1:5555")]
    bind: SocketAddr,

    /// Bearer token required on every request. Falls back to the
    /// `MSB_SERVER_API_KEY` environment variable. When neither is set,
    /// the API is unauthenticated.
    #[arg(long)]
    api_key: Option<String>,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let api_key = cli.api_key.or_else(|| std::env::var(API_KEY_ENV).ok());
    if api_key.is_none() {
        tracing::warn!(
            "no API key configured; the API is unauthenticated. Set --api-key or {API_KEY_ENV} to require a bearer token"
        );
    }

    serve(ServerConfig {
        addr: cli.bind,
        api_key,
    })
    .await
}
