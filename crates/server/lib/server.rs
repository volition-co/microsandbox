//! Server bootstrap: router assembly, authentication, and listener.

use std::net::SocketAddr;

use axum::{
    Router,
    extract::{Request, State},
    http::header::AUTHORIZATION,
    middleware::{self, Next},
    response::Response,
    routing::get,
};

use crate::{error::ApiError, routes, state::AppState};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Runtime configuration for the API server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Address the HTTP listener binds to.
    pub addr: SocketAddr,

    /// Optional bearer token required on every request when set.
    pub api_key: Option<String>,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Build the full API [`Router`] with state and authentication wired in.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .merge(routes::sandbox::router())
        .merge(routes::exec::router())
        .merge(routes::fs::router())
        .merge(routes::logs::router())
        .merge(routes::snapshot::router())
        .merge(routes::image::router())
        .merge(routes::volume::router());

    Router::new()
        .route("/health", get(routes::health::health))
        .merge(api)
        .layer(middleware::from_fn_with_state(state.clone(), auth))
        .with_state(state)
}

/// Bind to the configured address and serve the API until the process
/// is terminated.
pub async fn serve(config: ServerConfig) -> anyhow::Result<()> {
    let state = AppState::new(config.api_key);
    let app = router(state);

    let listener = tokio::net::TcpListener::bind(config.addr).await?;
    let local_addr = listener.local_addr()?;
    tracing::info!(addr = %local_addr, "microsandbox API server listening");

    axum::serve(listener, app).await?;
    Ok(())
}

/// Authentication middleware.
///
/// When the server is configured with an API key, every request must
/// carry a matching `Authorization: Bearer <token>` header. The
/// `/health` endpoint is intentionally also gated so that a configured
/// key fully closes the surface; deployments that want an open health
/// probe should run without an API key.
async fn auth(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if let Some(expected) = state.api_key() {
        let presented = request
            .headers()
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "));

        match presented {
            Some(token) if token == expected => {}
            _ => {
                return Err(ApiError::unauthorized(
                    "missing or invalid bearer token",
                ));
            }
        }
    }

    Ok(next.run(request).await)
}
