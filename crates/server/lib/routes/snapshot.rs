//! Snapshot endpoints (`/v1/sandboxes/{name}/snapshot`, `/v1/snapshots`).

use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::{get, post},
};
use microsandbox::sandbox::Sandbox;
use microsandbox::snapshot::{Snapshot, SnapshotFormat, SnapshotHandle};
use serde::{Deserialize, Serialize};

use crate::{error::ApiError, state::AppState};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Body for `POST /v1/sandboxes/{name}/snapshot`.
#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateSnapshotRequest {
    /// Name to store the snapshot under. Auto-generated when omitted.
    snapshot_name: Option<String>,
}

/// Query for `DELETE /v1/snapshots/{name}`.
#[derive(Deserialize)]
struct RemoveQuery {
    /// Remove even if the snapshot has dependents.
    #[serde(default)]
    force: bool,
}

/// Public JSON representation of a snapshot.
#[derive(Serialize)]
struct SnapshotView {
    /// Content digest of the snapshot.
    digest: String,

    /// Stored name, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,

    /// Image reference the snapshot was taken from.
    image_ref: String,

    /// Disk format: `raw` or `qcow2`.
    format: &'static str,

    /// On-disk size in bytes, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    size_bytes: Option<u64>,

    /// Digest of the parent snapshot, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_digest: Option<String>,

    /// Creation time, RFC 3339.
    created_at: String,

    /// On-disk path of the snapshot directory.
    path: String,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Routes for snapshot management.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/sandboxes/:name/snapshot", post(create))
        .route("/v1/snapshots", get(list))
        .route("/v1/snapshots/:name", get(retrieve).delete(remove))
}

/// `POST /v1/sandboxes/{name}/snapshot` — snapshot a stopped sandbox.
async fn create(
    Path(name): Path<String>,
    Json(req): Json<CreateSnapshotRequest>,
) -> Result<(StatusCode, Json<SnapshotView>), ApiError> {
    let snapshot_name = req
        .snapshot_name
        .unwrap_or_else(|| generate_snapshot_name(&name));

    let handle = Sandbox::get(&name).await?;
    let snapshot = handle.snapshot(&snapshot_name).await?;

    // Re-resolve through the catalog so the response carries the full
    // recorded metadata (name, image ref, parent) rather than just the
    // freshly created artifact's digest and path.
    let view = match Snapshot::get(snapshot.digest()).await {
        Ok(handle) => snapshot_view(&handle),
        Err(_) => SnapshotView {
            digest: snapshot.digest().to_string(),
            name: Some(snapshot_name),
            image_ref: String::new(),
            format: "raw",
            size_bytes: Some(snapshot.size_bytes()),
            parent_digest: None,
            created_at: String::new(),
            path: snapshot.path().display().to_string(),
        },
    };

    Ok((StatusCode::CREATED, Json(view)))
}

/// `GET /v1/snapshots` — list all snapshots.
async fn list() -> Result<Json<Vec<SnapshotView>>, ApiError> {
    let handles = Snapshot::list().await?;
    Ok(Json(handles.iter().map(snapshot_view).collect()))
}

/// `GET /v1/snapshots/{name}` — retrieve a snapshot by name or digest.
async fn retrieve(Path(name): Path<String>) -> Result<Json<SnapshotView>, ApiError> {
    let handle = Snapshot::get(&name).await?;
    Ok(Json(snapshot_view(&handle)))
}

/// `DELETE /v1/snapshots/{name}` — remove a snapshot.
async fn remove(
    Path(name): Path<String>,
    Query(query): Query<RemoveQuery>,
) -> Result<StatusCode, ApiError> {
    Snapshot::remove(&name, query.force).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn format_str(format: SnapshotFormat) -> &'static str {
    match format {
        SnapshotFormat::Raw => "raw",
        SnapshotFormat::Qcow2 => "qcow2",
    }
}

fn snapshot_view(handle: &SnapshotHandle) -> SnapshotView {
    SnapshotView {
        digest: handle.digest().to_string(),
        name: handle.name().map(str::to_string),
        image_ref: handle.image_ref().to_string(),
        format: format_str(handle.format()),
        size_bytes: handle.size_bytes(),
        parent_digest: handle.parent_digest().map(str::to_string),
        created_at: handle.created_at().and_utc().to_rfc3339(),
        path: handle.path().display().to_string(),
    }
}

fn generate_snapshot_name(sandbox: &str) -> String {
    use rand::RngExt;
    let id: u32 = rand::rng().random();
    format!("{sandbox}-{id:08x}")
}
