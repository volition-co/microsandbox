//! Health check endpoint.

use axum::Json;
use serde::Serialize;

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Health response body.
#[derive(Serialize)]
pub struct Health {
    /// Always `"ok"` when the server is able to answer.
    status: &'static str,

    /// Server crate version.
    version: &'static str,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// `GET /health` — liveness probe.
pub async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}
