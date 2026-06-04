//! Filesystem endpoints (`/v1/sandboxes/{name}/fs/...`).
//!
//! File contents cross the API as base64 so binary files round-trip
//! safely. Reads always return `content_base64`; writes accept either
//! UTF-8 `content` or base64 `content_base64`.

use axum::{Json, Router, extract::Path, http::StatusCode, routing::post};
use base64::{Engine, engine::general_purpose::STANDARD};
use microsandbox::sandbox::{FsEntry, FsEntryKind, FsMetadata};
use serde::{Deserialize, Serialize};

use crate::{error::ApiError, routes::connect_running, state::AppState};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Body carrying a single guest path.
#[derive(Deserialize)]
struct PathRequest {
    /// Absolute guest path.
    path: String,
}

/// Body for a write.
#[derive(Deserialize)]
struct WriteRequest {
    /// Absolute guest path to write.
    path: String,

    /// UTF-8 content to write. Mutually exclusive with `content_base64`.
    content: Option<String>,

    /// Base64-encoded content to write. Mutually exclusive with `content`.
    content_base64: Option<String>,
}

/// Body for a two-path operation (rename, copy).
#[derive(Deserialize)]
struct FromToRequest {
    /// Source guest path.
    from: String,

    /// Destination guest path.
    to: String,
}

/// Response for a read.
#[derive(Serialize)]
struct ReadResponse {
    /// The path read.
    path: String,

    /// Size in bytes.
    size: usize,

    /// Base64-encoded file content.
    content_base64: String,
}

/// Response for a write.
#[derive(Serialize)]
struct WriteResponse {
    /// The path written.
    path: String,

    /// Number of bytes written.
    written: usize,
}

/// Response for a directory listing.
#[derive(Serialize)]
struct ListResponse {
    /// Directory entries.
    entries: Vec<FsEntryView>,
}

/// A single directory entry.
#[derive(Serialize)]
struct FsEntryView {
    path: String,
    kind: &'static str,
    size: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    modified: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accessed: Option<String>,
}

/// Metadata for a single path.
#[derive(Serialize)]
struct StatView {
    kind: &'static str,
    size: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    readonly: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    modified: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accessed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created: Option<String>,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Routes for guest filesystem access.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/sandboxes/:name/fs/read", post(read))
        .route("/v1/sandboxes/:name/fs/write", post(write))
        .route("/v1/sandboxes/:name/fs/list", post(list))
        .route("/v1/sandboxes/:name/fs/mkdir", post(mkdir))
        .route("/v1/sandboxes/:name/fs/remove", post(remove))
        .route("/v1/sandboxes/:name/fs/stat", post(stat))
        .route("/v1/sandboxes/:name/fs/rename", post(rename))
        .route("/v1/sandboxes/:name/fs/copy", post(copy))
}

/// `POST .../fs/read` — read a file's contents.
async fn read(
    Path(name): Path<String>,
    Json(req): Json<PathRequest>,
) -> Result<Json<ReadResponse>, ApiError> {
    let sandbox = connect_running(&name).await?;
    let bytes = sandbox.fs().read(&req.path).await?;
    Ok(Json(ReadResponse {
        path: req.path,
        size: bytes.len(),
        content_base64: STANDARD.encode(&bytes),
    }))
}

/// `POST .../fs/write` — write a file's contents.
async fn write(
    Path(name): Path<String>,
    Json(req): Json<WriteRequest>,
) -> Result<Json<WriteResponse>, ApiError> {
    let data = match (req.content, req.content_base64) {
        (Some(_), Some(_)) => {
            return Err(ApiError::bad_request(
                "provide either 'content' or 'content_base64', not both",
            ));
        }
        (Some(text), None) => text.into_bytes(),
        (None, Some(encoded)) => STANDARD
            .decode(encoded.as_bytes())
            .map_err(|e| ApiError::bad_request(format!("invalid base64 content: {e}")))?,
        (None, None) => Vec::new(),
    };

    let sandbox = connect_running(&name).await?;
    sandbox.fs().write(&req.path, &data).await?;
    Ok(Json(WriteResponse {
        path: req.path,
        written: data.len(),
    }))
}

/// `POST .../fs/list` — list a directory.
async fn list(
    Path(name): Path<String>,
    Json(req): Json<PathRequest>,
) -> Result<Json<ListResponse>, ApiError> {
    let sandbox = connect_running(&name).await?;
    let entries = sandbox.fs().list(&req.path).await?;
    Ok(Json(ListResponse {
        entries: entries.iter().map(entry_view).collect(),
    }))
}

/// `POST .../fs/mkdir` — create a directory (and parents).
async fn mkdir(
    Path(name): Path<String>,
    Json(req): Json<PathRequest>,
) -> Result<StatusCode, ApiError> {
    let sandbox = connect_running(&name).await?;
    sandbox.fs().mkdir(&req.path).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST .../fs/remove` — remove a file or directory recursively.
async fn remove(
    Path(name): Path<String>,
    Json(req): Json<PathRequest>,
) -> Result<StatusCode, ApiError> {
    let sandbox = connect_running(&name).await?;
    sandbox.fs().remove(&req.path).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST .../fs/stat` — metadata for a path.
async fn stat(
    Path(name): Path<String>,
    Json(req): Json<PathRequest>,
) -> Result<Json<StatView>, ApiError> {
    let sandbox = connect_running(&name).await?;
    let meta = sandbox.fs().stat(&req.path).await?;
    Ok(Json(stat_view(&meta)))
}

/// `POST .../fs/rename` — rename/move a path.
async fn rename(
    Path(name): Path<String>,
    Json(req): Json<FromToRequest>,
) -> Result<StatusCode, ApiError> {
    let sandbox = connect_running(&name).await?;
    sandbox.fs().rename(&req.from, &req.to).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST .../fs/copy` — copy a path.
async fn copy(
    Path(name): Path<String>,
    Json(req): Json<FromToRequest>,
) -> Result<StatusCode, ApiError> {
    let sandbox = connect_running(&name).await?;
    sandbox.fs().copy(&req.from, &req.to).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn kind_str(kind: FsEntryKind) -> &'static str {
    match kind {
        FsEntryKind::File => "file",
        FsEntryKind::Directory => "directory",
        FsEntryKind::Symlink => "symlink",
        FsEntryKind::Other => "other",
    }
}

fn entry_view(entry: &FsEntry) -> FsEntryView {
    FsEntryView {
        path: entry.path.clone(),
        kind: kind_str(entry.kind),
        size: entry.size,
        mode: entry.mode,
        uid: entry.uid,
        gid: entry.gid,
        modified: entry.modified.map(|dt| dt.to_rfc3339()),
        accessed: entry.accessed.map(|dt| dt.to_rfc3339()),
    }
}

fn stat_view(meta: &FsMetadata) -> StatView {
    StatView {
        kind: kind_str(meta.kind),
        size: meta.size,
        mode: meta.mode,
        uid: meta.uid,
        gid: meta.gid,
        readonly: meta.readonly,
        modified: meta.modified.map(|dt| dt.to_rfc3339()),
        accessed: meta.accessed.map(|dt| dt.to_rfc3339()),
        created: meta.created.map(|dt| dt.to_rfc3339()),
    }
}
