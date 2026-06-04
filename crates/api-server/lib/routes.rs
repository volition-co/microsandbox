//! API route handlers.

use std::collections::HashMap;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use microsandbox::{
    Image, Sandbox, Snapshot, Volume,
    logs::{LogOptions, LogSource},
};

use crate::types::{
    CreateSandboxRequest, CreateSnapshotRequest, CreateVolumeRequest, ErrorResponse, ExecRequest,
    ExecResponse, FsEntryResponse, FsMetadataResponse, ImageDetailResponse, ImageResponse,
    LogEntryResponse, MetricsResponse, PathRequest, SandboxResponse, ShellRequest, StatusResponse,
    SymlinkRequest, TwoPathRequest, VolumeResponse,
};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

type ApiResult<T> = Result<T, ApiError>;

struct ApiError(anyhow::Error);

//--------------------------------------------------------------------------------------------------
// Trait Implementations
//--------------------------------------------------------------------------------------------------

impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        Self(error)
    }
}

impl From<microsandbox::MicrosandboxError> for ApiError {
    fn from(error: microsandbox::MicrosandboxError) -> Self {
        Self(error.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let message = self.0.to_string();
        let status = if message.contains("not found") {
            StatusCode::NOT_FOUND
        } else if message.contains("already exists") || message.contains("still running") {
            StatusCode::CONFLICT
        } else if message.contains("invalid") {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        };

        (status, Json(ErrorResponse { error: message })).into_response()
    }
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

pub fn router() -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/sandboxes", get(list_sandboxes).post(create_sandbox))
        .route(
            "/v1/sandboxes/{name}",
            get(get_sandbox).delete(remove_sandbox),
        )
        .route("/v1/sandboxes/{name}/start", post(start_sandbox))
        .route("/v1/sandboxes/{name}/stop", post(stop_sandbox))
        .route("/v1/sandboxes/{name}/kill", post(kill_sandbox))
        .route("/v1/sandboxes/{name}/exec", post(exec_sandbox))
        .route("/v1/sandboxes/{name}/shell", post(shell_sandbox))
        .route("/v1/sandboxes/{name}/logs", get(get_logs))
        .route("/v1/sandboxes/{name}/metrics", get(get_metrics))
        .route("/v1/sandboxes/{name}/fs", get(read_file).put(write_file))
        .route("/v1/sandboxes/{name}/fs/list", post(list_dir))
        .route("/v1/sandboxes/{name}/fs/stat", post(stat_path))
        .route("/v1/sandboxes/{name}/fs/mkdir", post(mkdir))
        .route("/v1/sandboxes/{name}/fs/remove", post(remove_path))
        .route("/v1/sandboxes/{name}/fs/remove-dir", post(remove_dir))
        .route("/v1/sandboxes/{name}/fs/copy", post(copy_path))
        .route("/v1/sandboxes/{name}/fs/rename", post(rename_path))
        .route("/v1/sandboxes/{name}/fs/symlink", post(symlink_path))
        .route("/v1/sandboxes/{name}/fs/readlink", post(read_link))
        .route("/v1/sandboxes/{name}/fs/realpath", post(real_path))
        .route("/v1/images", get(list_images))
        .route(
            "/v1/images/{*reference}",
            get(get_image).delete(remove_image),
        )
        .route("/v1/volumes", get(list_volumes).post(create_volume))
        .route("/v1/volumes/{name}", get(get_volume).delete(remove_volume))
        .route("/v1/snapshots", get(list_snapshots).post(create_snapshot))
        .route(
            "/v1/snapshots/{*name_or_digest}",
            get(get_snapshot).delete(remove_snapshot),
        )
}

async fn health() -> Json<StatusResponse> {
    Json(StatusResponse { status: "ok" })
}

async fn list_sandboxes() -> ApiResult<Json<Vec<SandboxResponse>>> {
    Ok(Json(
        Sandbox::list().await?.into_iter().map(Into::into).collect(),
    ))
}

async fn create_sandbox(
    Json(request): Json<CreateSandboxRequest>,
) -> ApiResult<Json<SandboxResponse>> {
    Ok(Json(Sandbox::create(request.config).await?.into()))
}

async fn get_sandbox(Path(name): Path<String>) -> ApiResult<Json<SandboxResponse>> {
    Ok(Json(Sandbox::get(&name).await?.into()))
}

async fn start_sandbox(Path(name): Path<String>) -> ApiResult<Json<SandboxResponse>> {
    Ok(Json(Sandbox::start_detached(&name).await?.into()))
}

async fn stop_sandbox(Path(name): Path<String>) -> ApiResult<Json<StatusResponse>> {
    Sandbox::get(&name).await?.stop().await?;
    Ok(Json(StatusResponse { status: "stopped" }))
}

async fn kill_sandbox(Path(name): Path<String>) -> ApiResult<Json<StatusResponse>> {
    let mut handle = Sandbox::get(&name).await?;
    handle.kill().await?;
    Ok(Json(StatusResponse { status: "killed" }))
}

async fn remove_sandbox(Path(name): Path<String>) -> ApiResult<Json<StatusResponse>> {
    Sandbox::remove(&name).await?;
    Ok(Json(StatusResponse { status: "removed" }))
}

async fn exec_sandbox(
    Path(name): Path<String>,
    Json(request): Json<ExecRequest>,
) -> ApiResult<Json<ExecResponse>> {
    let command = request.command.clone();
    let sandbox = resolve_running(&name).await?;
    Ok(Json(
        sandbox
            .exec_with(command, |e| request.apply_to(e))
            .await?
            .into(),
    ))
}

async fn shell_sandbox(
    Path(name): Path<String>,
    Json(request): Json<ShellRequest>,
) -> ApiResult<Json<ExecResponse>> {
    let script = request.script.clone();
    let sandbox = resolve_running(&name).await?;
    Ok(Json(
        sandbox
            .shell_with(script, |e| request.apply_to(e))
            .await?
            .into(),
    ))
}

async fn get_logs(
    Path(name): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Json<Vec<LogEntryResponse>>> {
    let opts = LogOptions {
        tail: query.get("tail").and_then(|v| v.parse().ok()),
        since: query.get("since").and_then(|v| v.parse().ok()),
        until: query.get("until").and_then(|v| v.parse().ok()),
        sources: query
            .get("sources")
            .map(|value| value.split(',').filter_map(parse_log_source).collect())
            .unwrap_or_default(),
    };
    Ok(Json(
        microsandbox::logs::read_logs(&name, &opts)
            .await?
            .into_iter()
            .map(Into::into)
            .collect(),
    ))
}

async fn get_metrics(Path(name): Path<String>) -> ApiResult<Json<MetricsResponse>> {
    let metrics = Sandbox::get(&name).await?.metrics().await?;
    Ok(Json(metrics.into()))
}

async fn read_file(
    Path(name): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let path = query
        .get("path")
        .ok_or_else(|| anyhow::anyhow!("missing path query parameter"))?;
    let data = resolve_running(&name).await?.fs().read(path).await?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    Ok((headers, data).into_response())
}

async fn write_file(
    Path(name): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    body: Bytes,
) -> ApiResult<Json<StatusResponse>> {
    let path = query
        .get("path")
        .ok_or_else(|| anyhow::anyhow!("missing path query parameter"))?;
    resolve_running(&name).await?.fs().write(path, body).await?;
    Ok(Json(StatusResponse { status: "written" }))
}

async fn list_dir(
    Path(name): Path<String>,
    Json(request): Json<PathRequest>,
) -> ApiResult<Json<Vec<FsEntryResponse>>> {
    Ok(Json(
        resolve_running(&name)
            .await?
            .fs()
            .list(&request.path)
            .await?
            .into_iter()
            .map(Into::into)
            .collect(),
    ))
}

async fn stat_path(
    Path(name): Path<String>,
    Json(request): Json<PathRequest>,
) -> ApiResult<Json<FsMetadataResponse>> {
    Ok(Json(
        resolve_running(&name)
            .await?
            .fs()
            .stat(&request.path)
            .await?
            .into(),
    ))
}

async fn mkdir(
    Path(name): Path<String>,
    Json(request): Json<PathRequest>,
) -> ApiResult<Json<StatusResponse>> {
    resolve_running(&name)
        .await?
        .fs()
        .mkdir(&request.path)
        .await?;
    Ok(Json(StatusResponse { status: "created" }))
}

async fn remove_path(
    Path(name): Path<String>,
    Json(request): Json<PathRequest>,
) -> ApiResult<Json<StatusResponse>> {
    resolve_running(&name)
        .await?
        .fs()
        .remove(&request.path)
        .await?;
    Ok(Json(StatusResponse { status: "removed" }))
}

async fn remove_dir(
    Path(name): Path<String>,
    Json(request): Json<PathRequest>,
) -> ApiResult<Json<StatusResponse>> {
    resolve_running(&name)
        .await?
        .fs()
        .remove_dir(&request.path)
        .await?;
    Ok(Json(StatusResponse { status: "removed" }))
}

async fn copy_path(
    Path(name): Path<String>,
    Json(request): Json<TwoPathRequest>,
) -> ApiResult<Json<StatusResponse>> {
    resolve_running(&name)
        .await?
        .fs()
        .copy(&request.from, &request.to)
        .await?;
    Ok(Json(StatusResponse { status: "copied" }))
}

async fn rename_path(
    Path(name): Path<String>,
    Json(request): Json<TwoPathRequest>,
) -> ApiResult<Json<StatusResponse>> {
    resolve_running(&name)
        .await?
        .fs()
        .rename(&request.from, &request.to)
        .await?;
    Ok(Json(StatusResponse { status: "renamed" }))
}

async fn symlink_path(
    Path(name): Path<String>,
    Json(request): Json<SymlinkRequest>,
) -> ApiResult<Json<StatusResponse>> {
    resolve_running(&name)
        .await?
        .fs()
        .symlink(&request.target, &request.link_path)
        .await?;
    Ok(Json(StatusResponse { status: "created" }))
}

async fn read_link(
    Path(name): Path<String>,
    Json(request): Json<PathRequest>,
) -> ApiResult<Json<HashMap<&'static str, String>>> {
    let target = resolve_running(&name)
        .await?
        .fs()
        .read_link(&request.path)
        .await?;
    Ok(Json(HashMap::from([("target", target)])))
}

async fn real_path(
    Path(name): Path<String>,
    Json(request): Json<PathRequest>,
) -> ApiResult<Json<HashMap<&'static str, String>>> {
    let path = resolve_running(&name)
        .await?
        .fs()
        .real_path(&request.path)
        .await?;
    Ok(Json(HashMap::from([("path", path)])))
}

async fn list_images() -> ApiResult<Json<Vec<ImageResponse>>> {
    Ok(Json(
        Image::list().await?.into_iter().map(Into::into).collect(),
    ))
}

async fn get_image(Path(reference): Path<String>) -> ApiResult<Json<ImageDetailResponse>> {
    Ok(Json(Image::inspect(&reference).await?.into()))
}

async fn remove_image(
    Path(reference): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Json<StatusResponse>> {
    let force = query_bool(&query, "force");
    Image::remove(&reference, force).await?;
    Ok(Json(StatusResponse { status: "removed" }))
}

async fn list_volumes() -> ApiResult<Json<Vec<VolumeResponse>>> {
    Ok(Json(
        Volume::list().await?.into_iter().map(Into::into).collect(),
    ))
}

async fn create_volume(
    Json(request): Json<CreateVolumeRequest>,
) -> ApiResult<Json<VolumeResponse>> {
    let mut builder = Volume::builder(request.name);
    if let Some(quota_mib) = request.quota_mib {
        builder = builder.quota(quota_mib);
    }
    for (key, value) in request.labels {
        builder = builder.label(key, value);
    }
    let volume = builder.create().await?;
    Ok(Json(Volume::get(volume.name()).await?.into()))
}

async fn get_volume(Path(name): Path<String>) -> ApiResult<Json<VolumeResponse>> {
    Ok(Json(Volume::get(&name).await?.into()))
}

async fn remove_volume(Path(name): Path<String>) -> ApiResult<Json<StatusResponse>> {
    Volume::remove(&name).await?;
    Ok(Json(StatusResponse { status: "removed" }))
}

async fn list_snapshots() -> ApiResult<Json<Vec<crate::types::SnapshotResponse>>> {
    Ok(Json(
        Snapshot::list()
            .await?
            .into_iter()
            .map(Into::into)
            .collect(),
    ))
}

async fn create_snapshot(
    Json(request): Json<CreateSnapshotRequest>,
) -> ApiResult<Json<crate::types::CreatedSnapshotResponse>> {
    Ok(Json(request.into_builder().create().await?.into()))
}

async fn get_snapshot(
    Path(name_or_digest): Path<String>,
) -> ApiResult<Json<crate::types::SnapshotResponse>> {
    Ok(Json(Snapshot::get(&name_or_digest).await?.into()))
}

async fn remove_snapshot(
    Path(name_or_digest): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Json<StatusResponse>> {
    Snapshot::remove(&name_or_digest, query_bool(&query, "force")).await?;
    Ok(Json(StatusResponse { status: "removed" }))
}

async fn resolve_running(name: &str) -> anyhow::Result<Sandbox> {
    let handle = Sandbox::get(name).await?;
    Ok(match handle.status() {
        microsandbox::sandbox::SandboxStatus::Running
        | microsandbox::sandbox::SandboxStatus::Draining => handle.connect().await?,
        microsandbox::sandbox::SandboxStatus::Stopped
        | microsandbox::sandbox::SandboxStatus::Crashed => handle.start().await?,
        microsandbox::sandbox::SandboxStatus::Paused => {
            anyhow::bail!("sandbox {name:?} is paused and cannot be started")
        }
    })
}

fn parse_log_source(value: &str) -> Option<LogSource> {
    match value.trim() {
        "stdout" => Some(LogSource::Stdout),
        "stderr" => Some(LogSource::Stderr),
        "output" => Some(LogSource::Output),
        "system" => Some(LogSource::System),
        _ => None,
    }
}

fn query_bool(query: &HashMap<String, String>, key: &str) -> bool {
    query
        .get(key)
        .is_some_and(|value| matches!(value.as_str(), "1" | "true" | "yes"))
}
