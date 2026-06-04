//! Volume endpoints (`/v1/volumes`).

use std::collections::BTreeMap;

use axum::{
    Json, Router,
    extract::Path,
    http::StatusCode,
    routing::{get, post},
};
use microsandbox::volume::{Volume, VolumeHandle};
use serde::{Deserialize, Serialize};

use crate::{error::ApiError, state::AppState};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Body for `POST /v1/volumes`.
#[derive(Deserialize)]
struct CreateRequest {
    /// Unique volume name.
    name: String,

    /// Optional storage quota in MiB. Unlimited when omitted.
    quota_mib: Option<u32>,

    /// Labels attached to the volume.
    #[serde(default)]
    labels: BTreeMap<String, String>,
}

/// Public JSON representation of a volume.
#[derive(Serialize)]
struct VolumeView {
    /// Unique volume name.
    name: String,

    /// Storage quota in MiB, if set.
    #[serde(skip_serializing_if = "Option::is_none")]
    quota_mib: Option<u32>,

    /// Disk usage snapshot in bytes.
    used_bytes: u64,

    /// Labels attached to the volume.
    labels: BTreeMap<String, String>,

    /// Creation time, RFC 3339.
    #[serde(skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Routes for volume management.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/volumes", post(create).get(list))
        .route("/v1/volumes/:name", get(retrieve).delete(remove))
}

/// `POST /v1/volumes` — create a named volume.
async fn create(
    Json(req): Json<CreateRequest>,
) -> Result<(StatusCode, Json<VolumeView>), ApiError> {
    let mut builder = Volume::builder(req.name.as_str());
    if let Some(quota) = req.quota_mib {
        builder = builder.quota(quota);
    }
    for (key, value) in req.labels {
        builder = builder.label(key, value);
    }
    builder.create().await?;

    let handle = Volume::get(&req.name).await?;
    Ok((StatusCode::CREATED, Json(volume_view(&handle))))
}

/// `GET /v1/volumes` — list all volumes.
async fn list() -> Result<Json<Vec<VolumeView>>, ApiError> {
    let handles = Volume::list().await?;
    Ok(Json(handles.iter().map(volume_view).collect()))
}

/// `GET /v1/volumes/{name}` — retrieve a volume.
async fn retrieve(Path(name): Path<String>) -> Result<Json<VolumeView>, ApiError> {
    let handle = Volume::get(&name).await?;
    Ok(Json(volume_view(&handle)))
}

/// `DELETE /v1/volumes/{name}` — remove a volume.
async fn remove(Path(name): Path<String>) -> Result<StatusCode, ApiError> {
    Volume::remove(&name).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn volume_view(handle: &VolumeHandle) -> VolumeView {
    VolumeView {
        name: handle.name().to_string(),
        quota_mib: handle.quota_mib(),
        used_bytes: handle.used_bytes(),
        labels: handle.labels().iter().cloned().collect(),
        created_at: handle.created_at().map(|dt| dt.to_rfc3339()),
    }
}
