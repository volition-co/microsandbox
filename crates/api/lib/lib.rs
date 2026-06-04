//! HTTP API server for managing microsandbox resources.

#![warn(missing_docs)]

use std::{net::SocketAddr, time::Duration};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use microsandbox::{
    Image, ImageHandle, MicrosandboxError, Sandbox, SandboxConfig, Snapshot, SnapshotDestination,
    SnapshotHandle, Volume,
    logs::{LogOptions, LogSource},
    sandbox::{
        ExecOptionsBuilder, FsEntry, FsEntryKind, FsMetadata, SandboxHandle, SandboxMetrics,
    },
    volume::VolumeHandle,
};
use serde::{Deserialize, Serialize};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// API server configuration.
#[derive(Debug, Clone)]
pub struct ApiServerConfig {
    /// Socket address to bind.
    pub bind: SocketAddr,

    /// Optional bearer token required for all API requests except `/healthz`.
    pub bearer_token: Option<String>,
}

#[derive(Clone)]
struct AppState {
    bearer_token: Option<String>,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: ApiErrorDetail,
}

#[derive(Debug, Serialize)]
struct ApiErrorDetail {
    code: &'static str,
    message: String,
}

#[derive(Debug, thiserror::Error)]
enum ApiError {
    #[error("authorization header is missing or invalid")]
    Unauthorized,

    #[error("{0}")]
    BadRequest(String),

    #[error(transparent)]
    Microsandbox(#[from] MicrosandboxError),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Base64(#[from] base64::DecodeError),
}

#[derive(Debug, Serialize)]
struct HealthView {
    status: &'static str,
}

#[derive(Debug, Serialize)]
struct SandboxView {
    name: String,
    status: String,
    config: SandboxConfig,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    updated_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Serialize)]
struct SandboxCreatedView {
    sandbox: SandboxView,
}

#[derive(Debug, Deserialize)]
struct StopRequest {
    timeout_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct ExecRequest {
    command: String,
    #[serde(default)]
    args: Vec<String>,
    cwd: Option<String>,
    user: Option<String>,
    #[serde(default)]
    env: Vec<(String, String)>,
    timeout_ms: Option<u64>,
    stdin: Option<String>,
    stdin_base64: Option<String>,
    #[serde(default)]
    tty: bool,
}

#[derive(Debug, Deserialize)]
struct ShellRequest {
    script: String,
    cwd: Option<String>,
    user: Option<String>,
    #[serde(default)]
    env: Vec<(String, String)>,
    timeout_ms: Option<u64>,
    stdin: Option<String>,
    stdin_base64: Option<String>,
    #[serde(default)]
    tty: bool,
}

#[derive(Debug, Serialize)]
struct ExecOutputView {
    exit_code: i32,
    success: bool,
    stdout: String,
    stderr: String,
    stdout_base64: String,
    stderr_base64: String,
}

#[derive(Debug, Deserialize)]
struct FsPathQuery {
    path: String,
}

#[derive(Debug, Deserialize)]
struct FsWriteRequest {
    path: String,
    content: Option<String>,
    content_base64: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FsMoveRequest {
    from: String,
    to: String,
}

#[derive(Debug, Deserialize)]
struct FsSymlinkRequest {
    target: String,
    link_path: String,
}

#[derive(Debug, Serialize)]
struct FsReadView {
    path: String,
    content: String,
    content_base64: String,
}

#[derive(Debug, Serialize)]
struct FsEntryView {
    path: String,
    kind: String,
    size: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    accessed: Option<chrono::DateTime<chrono::Utc>>,
    modified: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Serialize)]
struct FsMetadataView {
    kind: String,
    size: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    readonly: bool,
    accessed: Option<chrono::DateTime<chrono::Utc>>,
    modified: Option<chrono::DateTime<chrono::Utc>>,
    created: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Deserialize)]
struct LogsQuery {
    tail: Option<usize>,
    since: Option<chrono::DateTime<chrono::Utc>>,
    until: Option<chrono::DateTime<chrono::Utc>>,
    source: Option<String>,
}

#[derive(Debug, Serialize)]
struct LogEntryView {
    timestamp: chrono::DateTime<chrono::Utc>,
    source: String,
    session_id: Option<u64>,
    data: String,
    data_base64: String,
}

#[derive(Debug, Serialize)]
struct MetricsView {
    cpu_percent: f32,
    memory_bytes: u64,
    memory_limit_bytes: u64,
    disk_read_bytes: u64,
    disk_write_bytes: u64,
    net_rx_bytes: u64,
    net_tx_bytes: u64,
    uptime_ms: u64,
    timestamp: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize)]
struct ImageView {
    reference: String,
    manifest_digest: Option<String>,
    architecture: Option<String>,
    os: Option<String>,
    layer_count: usize,
    size_bytes: Option<i64>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Deserialize)]
struct ImageRemoveQuery {
    force: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct VolumeCreateRequest {
    name: String,
    quota_mib: Option<u32>,
    #[serde(default)]
    labels: Vec<(String, String)>,
}

#[derive(Debug, Serialize)]
struct VolumeView {
    name: String,
    quota_mib: Option<u32>,
    used_bytes: u64,
    labels: Vec<(String, String)>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Deserialize)]
struct SnapshotCreateRequest {
    source_sandbox: String,
    name: Option<String>,
    path: Option<String>,
    #[serde(default)]
    labels: Vec<(String, String)>,
    #[serde(default)]
    force: bool,
    #[serde(default)]
    record_integrity: bool,
}

#[derive(Debug, Deserialize)]
struct SnapshotRemoveQuery {
    force: Option<bool>,
}

#[derive(Debug, Serialize)]
struct SnapshotView {
    digest: String,
    name: Option<String>,
    parent_digest: Option<String>,
    image_ref: String,
    format: String,
    size_bytes: Option<u64>,
    created_at: chrono::NaiveDateTime,
    path: String,
}

//--------------------------------------------------------------------------------------------------
// Functions: Public
//--------------------------------------------------------------------------------------------------

/// Run the API server until the process is interrupted.
pub async fn serve(config: ApiServerConfig) -> anyhow::Result<()> {
    let state = AppState {
        bearer_token: config.bearer_token,
    };
    let app = router(state);
    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(addr = %listener.local_addr()?, "microsandbox API server listening");
    axum::serve(listener, app).await?;
    Ok(())
}

fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/v1/sandboxes", get(list_sandboxes).post(create_sandbox))
        .route(
            "/v1/sandboxes/:name",
            get(get_sandbox).delete(remove_sandbox),
        )
        .route("/v1/sandboxes/:name/start", post(start_sandbox))
        .route("/v1/sandboxes/:name/stop", post(stop_sandbox))
        .route("/v1/sandboxes/:name/kill", post(kill_sandbox))
        .route("/v1/sandboxes/:name/exec", post(exec_sandbox))
        .route("/v1/sandboxes/:name/shell", post(shell_sandbox))
        .route("/v1/sandboxes/:name/logs", get(get_logs))
        .route("/v1/sandboxes/:name/metrics", get(get_metrics))
        .route("/v1/sandboxes/:name/fs/read", get(read_sandbox_file))
        .route("/v1/sandboxes/:name/fs/write", post(write_sandbox_file))
        .route("/v1/sandboxes/:name/fs/list", get(list_sandbox_dir))
        .route("/v1/sandboxes/:name/fs/stat", get(stat_sandbox_path))
        .route("/v1/sandboxes/:name/fs/mkdir", post(mkdir_sandbox_path))
        .route("/v1/sandboxes/:name/fs/remove", delete(remove_sandbox_path))
        .route(
            "/v1/sandboxes/:name/fs/remove_dir",
            delete(remove_sandbox_dir),
        )
        .route("/v1/sandboxes/:name/fs/copy", post(copy_sandbox_path))
        .route("/v1/sandboxes/:name/fs/rename", post(rename_sandbox_path))
        .route("/v1/sandboxes/:name/fs/symlink", post(symlink_sandbox_path))
        .route("/v1/sandboxes/:name/fs/read_link", get(read_sandbox_link))
        .route("/v1/sandboxes/:name/fs/real_path", get(real_sandbox_path))
        .route("/v1/images", get(list_images))
        .route("/v1/images/:reference", get(get_image).delete(remove_image))
        .route("/v1/volumes", get(list_volumes).post(create_volume))
        .route("/v1/volumes/:name", get(get_volume).delete(remove_volume))
        .route("/v1/volumes/:name/fs/read", get(read_volume_file))
        .route("/v1/volumes/:name/fs/write", post(write_volume_file))
        .route("/v1/volumes/:name/fs/list", get(list_volume_dir))
        .route("/v1/volumes/:name/fs/remove", delete(remove_volume_path))
        .route("/v1/volumes/:name/fs/remove_dir", delete(remove_volume_dir))
        .route("/v1/snapshots", get(list_snapshots).post(create_snapshot))
        .route(
            "/v1/snapshots/:name",
            get(get_snapshot).delete(remove_snapshot),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_bearer_token,
        ));

    Router::new()
        .route("/healthz", get(healthz))
        .merge(protected)
        .with_state(state)
}

//--------------------------------------------------------------------------------------------------
// Functions: Middleware
//--------------------------------------------------------------------------------------------------

async fn require_bearer_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: Next,
) -> Result<Response, ApiError> {
    let Some(expected) = state.bearer_token else {
        return Ok(next.run(request).await);
    };

    let authorized = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .is_some_and(|token| token == expected);

    if !authorized {
        return Err(ApiError::Unauthorized);
    }

    Ok(next.run(request).await)
}

//--------------------------------------------------------------------------------------------------
// Functions: Handlers
//--------------------------------------------------------------------------------------------------

async fn healthz() -> Json<HealthView> {
    Json(HealthView { status: "ok" })
}

async fn list_sandboxes() -> Result<Json<Vec<SandboxView>>, ApiError> {
    Ok(Json(
        Sandbox::list()
            .await?
            .into_iter()
            .map(sandbox_view)
            .collect::<Result<Vec<_>, _>>()?,
    ))
}

async fn create_sandbox(
    Json(config): Json<SandboxConfig>,
) -> Result<Json<SandboxCreatedView>, ApiError> {
    let name = config.name.clone();
    let _sandbox = Sandbox::create_detached(config).await?;
    let handle = Sandbox::get(&name).await?;
    Ok(Json(SandboxCreatedView {
        sandbox: sandbox_view(handle)?,
    }))
}

async fn get_sandbox(Path(name): Path<String>) -> Result<Json<SandboxView>, ApiError> {
    Ok(Json(sandbox_view(Sandbox::get(&name).await?)?))
}

async fn start_sandbox(Path(name): Path<String>) -> Result<Json<SandboxView>, ApiError> {
    let _sandbox = Sandbox::start_detached(&name).await?;
    Ok(Json(sandbox_view(Sandbox::get(&name).await?)?))
}

async fn stop_sandbox(
    Path(name): Path<String>,
    Json(request): Json<StopRequest>,
) -> Result<StatusCode, ApiError> {
    let handle = Sandbox::get(&name).await?;
    if let Some(ms) = request.timeout_ms {
        handle.stop_with_timeout(Duration::from_millis(ms)).await?;
    } else {
        handle.stop().await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn kill_sandbox(Path(name): Path<String>) -> Result<StatusCode, ApiError> {
    let mut handle = Sandbox::get(&name).await?;
    handle.kill().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_sandbox(Path(name): Path<String>) -> Result<StatusCode, ApiError> {
    Sandbox::remove(&name).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn exec_sandbox(
    Path(name): Path<String>,
    Json(request): Json<ExecRequest>,
) -> Result<Json<ExecOutputView>, ApiError> {
    let sandbox = connect_sandbox(&name).await?;
    let mut builder = exec_options(&request)?;
    builder = builder.args(request.args);
    let output = sandbox.exec_with(request.command, |_| builder).await?;
    Ok(Json(exec_output_view(output)))
}

async fn shell_sandbox(
    Path(name): Path<String>,
    Json(request): Json<ShellRequest>,
) -> Result<Json<ExecOutputView>, ApiError> {
    let sandbox = connect_sandbox(&name).await?;
    let builder = shell_options(&request)?;
    let output = sandbox.shell_with(request.script, |_| builder).await?;
    Ok(Json(exec_output_view(output)))
}

async fn get_logs(
    Path(name): Path<String>,
    Query(query): Query<LogsQuery>,
) -> Result<Json<Vec<LogEntryView>>, ApiError> {
    let opts = LogOptions {
        tail: query.tail,
        since: query.since,
        until: query.until,
        sources: parse_log_sources(query.source.as_deref())?,
    };
    let entries = microsandbox::logs::read_logs(&name, &opts).await?;
    Ok(Json(entries.into_iter().map(log_entry_view).collect()))
}

async fn get_metrics(Path(name): Path<String>) -> Result<Json<MetricsView>, ApiError> {
    let handle = Sandbox::get(&name).await?;
    Ok(Json(metrics_view(handle.metrics().await?)))
}

async fn read_sandbox_file(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<Json<FsReadView>, ApiError> {
    let data = connect_sandbox(&name).await?.fs().read(&query.path).await?;
    Ok(Json(fs_read_view(query.path, data)))
}

async fn write_sandbox_file(
    Path(name): Path<String>,
    Json(request): Json<FsWriteRequest>,
) -> Result<StatusCode, ApiError> {
    connect_sandbox(&name)
        .await?
        .fs()
        .write(&request.path, request.body()?)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_sandbox_dir(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<Json<Vec<FsEntryView>>, ApiError> {
    Ok(Json(
        connect_sandbox(&name)
            .await?
            .fs()
            .list(&query.path)
            .await?
            .into_iter()
            .map(fs_entry_view)
            .collect(),
    ))
}

async fn stat_sandbox_path(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<Json<FsMetadataView>, ApiError> {
    Ok(Json(fs_metadata_view(
        connect_sandbox(&name).await?.fs().stat(&query.path).await?,
    )))
}

async fn mkdir_sandbox_path(
    Path(name): Path<String>,
    Json(request): Json<FsPathQuery>,
) -> Result<StatusCode, ApiError> {
    connect_sandbox(&name)
        .await?
        .fs()
        .mkdir(&request.path)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_sandbox_path(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<StatusCode, ApiError> {
    connect_sandbox(&name)
        .await?
        .fs()
        .remove(&query.path)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_sandbox_dir(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<StatusCode, ApiError> {
    connect_sandbox(&name)
        .await?
        .fs()
        .remove_dir(&query.path)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn copy_sandbox_path(
    Path(name): Path<String>,
    Json(request): Json<FsMoveRequest>,
) -> Result<StatusCode, ApiError> {
    connect_sandbox(&name)
        .await?
        .fs()
        .copy(&request.from, &request.to)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn rename_sandbox_path(
    Path(name): Path<String>,
    Json(request): Json<FsMoveRequest>,
) -> Result<StatusCode, ApiError> {
    connect_sandbox(&name)
        .await?
        .fs()
        .rename(&request.from, &request.to)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn symlink_sandbox_path(
    Path(name): Path<String>,
    Json(request): Json<FsSymlinkRequest>,
) -> Result<StatusCode, ApiError> {
    connect_sandbox(&name)
        .await?
        .fs()
        .symlink(&request.target, &request.link_path)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn read_sandbox_link(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let path = connect_sandbox(&name)
        .await?
        .fs()
        .read_link(&query.path)
        .await?;
    Ok(Json(serde_json::json!({ "path": path })))
}

async fn real_sandbox_path(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let path = connect_sandbox(&name)
        .await?
        .fs()
        .real_path(&query.path)
        .await?;
    Ok(Json(serde_json::json!({ "path": path })))
}

async fn list_images() -> Result<Json<Vec<ImageView>>, ApiError> {
    Ok(Json(
        Image::list().await?.into_iter().map(image_view).collect(),
    ))
}

async fn get_image(Path(reference): Path<String>) -> Result<Json<ImageView>, ApiError> {
    Ok(Json(image_view(Image::get(&reference).await?)))
}

async fn remove_image(
    Path(reference): Path<String>,
    Query(query): Query<ImageRemoveQuery>,
) -> Result<StatusCode, ApiError> {
    Image::remove(&reference, query.force.unwrap_or(false)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_volumes() -> Result<Json<Vec<VolumeView>>, ApiError> {
    Ok(Json(
        Volume::list().await?.into_iter().map(volume_view).collect(),
    ))
}

async fn create_volume(
    Json(request): Json<VolumeCreateRequest>,
) -> Result<Json<VolumeView>, ApiError> {
    let mut builder = Volume::builder(request.name);
    if let Some(quota_mib) = request.quota_mib {
        builder = builder.quota(quota_mib);
    }
    for (key, value) in request.labels {
        builder = builder.label(key, value);
    }
    let volume = builder.create().await?;
    Ok(Json(volume_view(Volume::get(volume.name()).await?)))
}

async fn get_volume(Path(name): Path<String>) -> Result<Json<VolumeView>, ApiError> {
    Ok(Json(volume_view(Volume::get(&name).await?)))
}

async fn remove_volume(Path(name): Path<String>) -> Result<StatusCode, ApiError> {
    Volume::remove(&name).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn read_volume_file(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<Json<FsReadView>, ApiError> {
    let data = Volume::get(&name).await?.fs().read(&query.path).await?;
    Ok(Json(fs_read_view(query.path, data)))
}

async fn write_volume_file(
    Path(name): Path<String>,
    Json(request): Json<FsWriteRequest>,
) -> Result<StatusCode, ApiError> {
    Volume::get(&name)
        .await?
        .fs()
        .write(&request.path, request.body()?)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_volume_dir(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<Json<Vec<FsEntryView>>, ApiError> {
    Ok(Json(
        Volume::get(&name)
            .await?
            .fs()
            .list(&query.path)
            .await?
            .into_iter()
            .map(fs_entry_view)
            .collect(),
    ))
}

async fn remove_volume_path(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<StatusCode, ApiError> {
    Volume::get(&name).await?.fs().remove(&query.path).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_volume_dir(
    Path(name): Path<String>,
    Query(query): Query<FsPathQuery>,
) -> Result<StatusCode, ApiError> {
    Volume::get(&name)
        .await?
        .fs()
        .remove_dir(&query.path)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_snapshots() -> Result<Json<Vec<SnapshotView>>, ApiError> {
    Ok(Json(
        Snapshot::list()
            .await?
            .into_iter()
            .map(snapshot_view)
            .collect(),
    ))
}

async fn create_snapshot(
    Json(request): Json<SnapshotCreateRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let destination = match (request.name, request.path) {
        (Some(name), None) => SnapshotDestination::Name(name),
        (None, Some(path)) => SnapshotDestination::Path(path.into()),
        _ => {
            return Err(ApiError::BadRequest(
                "exactly one of name or path is required".into(),
            ));
        }
    };
    let mut builder = Snapshot::builder(request.source_sandbox).destination(destination);
    for (key, value) in request.labels {
        builder = builder.label(key, value);
    }
    if request.force {
        builder = builder.force();
    }
    if request.record_integrity {
        builder = builder.record_integrity();
    }
    let snapshot = builder.create().await?;
    Ok(Json(serde_json::json!({
        "digest": snapshot.digest(),
        "path": snapshot.path(),
        "size_bytes": snapshot.size_bytes()
    })))
}

async fn get_snapshot(Path(name): Path<String>) -> Result<Json<SnapshotView>, ApiError> {
    Ok(Json(snapshot_view(Snapshot::get(&name).await?)))
}

async fn remove_snapshot(
    Path(name): Path<String>,
    Query(query): Query<SnapshotRemoveQuery>,
) -> Result<StatusCode, ApiError> {
    Snapshot::remove(&name, query.force.unwrap_or(false)).await?;
    Ok(StatusCode::NO_CONTENT)
}

//--------------------------------------------------------------------------------------------------
// Functions: Helpers
//--------------------------------------------------------------------------------------------------

async fn connect_sandbox(name: &str) -> Result<Sandbox, ApiError> {
    Ok(Sandbox::get(name).await?.connect().await?)
}

fn sandbox_view(handle: SandboxHandle) -> Result<SandboxView, ApiError> {
    Ok(SandboxView {
        name: handle.name().to_string(),
        status: format!("{:?}", handle.status()),
        config: handle.config()?,
        created_at: handle.created_at(),
        updated_at: handle.updated_at(),
    })
}

fn exec_options(request: &ExecRequest) -> Result<ExecOptionsBuilder, ApiError> {
    let mut builder = ExecOptionsBuilder::default();
    if let Some(cwd) = &request.cwd {
        builder = builder.cwd(cwd);
    }
    if let Some(user) = &request.user {
        builder = builder.user(user);
    }
    builder = builder.envs(request.env.clone()).tty(request.tty);
    if let Some(ms) = request.timeout_ms {
        builder = builder.timeout(Duration::from_millis(ms));
    }
    if let Some(stdin) = stdin_bytes(request.stdin.as_deref(), request.stdin_base64.as_deref())? {
        builder = builder.stdin_bytes(stdin);
    }
    Ok(builder)
}

fn shell_options(request: &ShellRequest) -> Result<ExecOptionsBuilder, ApiError> {
    let mut builder = ExecOptionsBuilder::default();
    if let Some(cwd) = &request.cwd {
        builder = builder.cwd(cwd);
    }
    if let Some(user) = &request.user {
        builder = builder.user(user);
    }
    builder = builder.envs(request.env.clone()).tty(request.tty);
    if let Some(ms) = request.timeout_ms {
        builder = builder.timeout(Duration::from_millis(ms));
    }
    if let Some(stdin) = stdin_bytes(request.stdin.as_deref(), request.stdin_base64.as_deref())? {
        builder = builder.stdin_bytes(stdin);
    }
    Ok(builder)
}

fn stdin_bytes(text: Option<&str>, encoded: Option<&str>) -> Result<Option<Vec<u8>>, ApiError> {
    match (text, encoded) {
        (Some(_), Some(_)) => Err(ApiError::BadRequest(
            "only one of stdin or stdin_base64 may be set".into(),
        )),
        (Some(value), None) => Ok(Some(value.as_bytes().to_vec())),
        (None, Some(value)) => Ok(Some(BASE64.decode(value)?)),
        (None, None) => Ok(None),
    }
}

fn exec_output_view(output: microsandbox::ExecOutput) -> ExecOutputView {
    let status = output.status();
    ExecOutputView {
        exit_code: status.code,
        success: status.success,
        stdout: String::from_utf8_lossy(output.stdout_bytes()).into_owned(),
        stderr: String::from_utf8_lossy(output.stderr_bytes()).into_owned(),
        stdout_base64: BASE64.encode(output.stdout_bytes()),
        stderr_base64: BASE64.encode(output.stderr_bytes()),
    }
}

fn parse_log_source(source: &str) -> Result<LogSource, ApiError> {
    match source {
        "stdout" => Ok(LogSource::Stdout),
        "stderr" => Ok(LogSource::Stderr),
        "output" => Ok(LogSource::Output),
        "system" => Ok(LogSource::System),
        _ => Err(ApiError::BadRequest(format!(
            "unknown log source '{source}'"
        ))),
    }
}

fn parse_log_sources(sources: Option<&str>) -> Result<Vec<LogSource>, ApiError> {
    let Some(sources) = sources else {
        return Ok(Vec::new());
    };

    sources
        .split(',')
        .filter(|source| !source.is_empty())
        .map(parse_log_source)
        .collect()
}

fn log_entry_view(entry: microsandbox::logs::LogEntry) -> LogEntryView {
    LogEntryView {
        timestamp: entry.timestamp,
        source: log_source_name(entry.source).to_string(),
        session_id: entry.session_id,
        data: String::from_utf8_lossy(&entry.data).into_owned(),
        data_base64: BASE64.encode(&entry.data),
    }
}

fn log_source_name(source: LogSource) -> &'static str {
    match source {
        LogSource::Stdout => "stdout",
        LogSource::Stderr => "stderr",
        LogSource::Output => "output",
        LogSource::System => "system",
    }
}

fn metrics_view(metrics: SandboxMetrics) -> MetricsView {
    MetricsView {
        cpu_percent: metrics.cpu_percent,
        memory_bytes: metrics.memory_bytes,
        memory_limit_bytes: metrics.memory_limit_bytes,
        disk_read_bytes: metrics.disk_read_bytes,
        disk_write_bytes: metrics.disk_write_bytes,
        net_rx_bytes: metrics.net_rx_bytes,
        net_tx_bytes: metrics.net_tx_bytes,
        uptime_ms: metrics.uptime.as_millis().min(u128::from(u64::MAX)) as u64,
        timestamp: metrics.timestamp,
    }
}

fn image_view(image: ImageHandle) -> ImageView {
    ImageView {
        reference: image.reference().to_string(),
        manifest_digest: image.manifest_digest().map(ToOwned::to_owned),
        architecture: image.architecture().map(ToOwned::to_owned),
        os: image.os().map(ToOwned::to_owned),
        layer_count: image.layer_count(),
        size_bytes: image.size_bytes(),
        created_at: image.created_at(),
        last_used_at: image.last_used_at(),
    }
}

fn volume_view(volume: VolumeHandle) -> VolumeView {
    VolumeView {
        name: volume.name().to_string(),
        quota_mib: volume.quota_mib(),
        used_bytes: volume.used_bytes(),
        labels: volume.labels().to_vec(),
        created_at: volume.created_at(),
    }
}

fn snapshot_view(snapshot: SnapshotHandle) -> SnapshotView {
    SnapshotView {
        digest: snapshot.digest().to_string(),
        name: snapshot.name().map(ToOwned::to_owned),
        parent_digest: snapshot.parent_digest().map(ToOwned::to_owned),
        image_ref: snapshot.image_ref().to_string(),
        format: format!("{:?}", snapshot.format()),
        size_bytes: snapshot.size_bytes(),
        created_at: snapshot.created_at(),
        path: snapshot.path().display().to_string(),
    }
}

fn fs_read_view(path: String, data: Bytes) -> FsReadView {
    FsReadView {
        path,
        content: String::from_utf8_lossy(&data).into_owned(),
        content_base64: BASE64.encode(&data),
    }
}

fn fs_entry_view(entry: FsEntry) -> FsEntryView {
    FsEntryView {
        path: entry.path,
        kind: fs_kind_name(entry.kind).to_string(),
        size: entry.size,
        mode: entry.mode,
        uid: entry.uid,
        gid: entry.gid,
        accessed: entry.accessed,
        modified: entry.modified,
    }
}

fn fs_metadata_view(metadata: FsMetadata) -> FsMetadataView {
    FsMetadataView {
        kind: fs_kind_name(metadata.kind).to_string(),
        size: metadata.size,
        mode: metadata.mode,
        uid: metadata.uid,
        gid: metadata.gid,
        readonly: metadata.readonly,
        accessed: metadata.accessed,
        modified: metadata.modified,
        created: metadata.created,
    }
}

fn fs_kind_name(kind: FsEntryKind) -> &'static str {
    match kind {
        FsEntryKind::File => "file",
        FsEntryKind::Directory => "directory",
        FsEntryKind::Symlink => "symlink",
        FsEntryKind::Other => "other",
    }
}

impl FsWriteRequest {
    fn body(&self) -> Result<Vec<u8>, ApiError> {
        match (&self.content, &self.content_base64) {
            (Some(_), Some(_)) => Err(ApiError::BadRequest(
                "only one of content or content_base64 may be set".into(),
            )),
            (Some(value), None) => Ok(value.as_bytes().to_vec()),
            (None, Some(value)) => Ok(BASE64.decode(value)?),
            (None, None) => Ok(Vec::new()),
        }
    }
}

//--------------------------------------------------------------------------------------------------
// Trait Implementations
//--------------------------------------------------------------------------------------------------

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let message = self.to_string();
        let (status, code) = match &self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::BadRequest(_) | Self::Base64(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::Microsandbox(MicrosandboxError::SandboxNotFound(_))
            | Self::Microsandbox(MicrosandboxError::ImageNotFound(_))
            | Self::Microsandbox(MicrosandboxError::VolumeNotFound(_))
            | Self::Microsandbox(MicrosandboxError::SnapshotNotFound(_)) => {
                (StatusCode::NOT_FOUND, "not_found")
            }
            Self::Microsandbox(_) | Self::Io(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
            }
        };

        (
            status,
            Json(ErrorBody {
                error: ApiErrorDetail { code, message },
            }),
        )
            .into_response()
    }
}
