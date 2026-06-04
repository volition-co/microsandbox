//! HTTP API server for managing microsandbox environments.

#![warn(missing_docs)]

mod routes;
mod types;

use std::net::SocketAddr;

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// API server configuration.
#[derive(Debug, Clone, Copy)]
pub struct ServerConfig {
    /// Address to bind.
    pub addr: SocketAddr,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Build the API router.
pub fn router() -> axum::Router {
    routes::router()
}

/// Serve the API until the process is interrupted.
pub async fn serve(config: ServerConfig) -> anyhow::Result<()> {
    microsandbox::sandbox::spawn_reaper();

    let listener = tokio::net::TcpListener::bind(config.addr).await?;
    tracing::info!(addr = %config.addr, "serving microsandbox API");
    axum::serve(listener, router()).await?;
    Ok(())
}
