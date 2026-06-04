//! Sandbox lifecycle endpoints (`/v1/sandboxes`).

use std::collections::BTreeMap;

use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::{get, post},
};
use microsandbox::sandbox::{PullPolicy, Sandbox, SandboxFilter, SandboxMetrics, SandboxStatus};
use serde::{Deserialize, Serialize};

use crate::{error::ApiError, state::AppState, views::SandboxView};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Body for `POST /v1/sandboxes`.
#[derive(Deserialize)]
struct CreateRequest {
    /// Image or rootfs source (e.g. `python`, `alpine:3.20`).
    image: String,

    /// Sandbox name. Auto-generated when omitted.
    name: Option<String>,

    /// Number of virtual CPUs.
    cpus: Option<u8>,

    /// Memory in MiB.
    memory_mib: Option<u32>,

    /// Environment variables.
    #[serde(default)]
    env: BTreeMap<String, String>,

    /// Labels attached to the sandbox.
    #[serde(default)]
    labels: BTreeMap<String, String>,

    /// Default working directory for commands.
    workdir: Option<String>,

    /// Shell used for `shell`-style execution.
    shell: Option<String>,

    /// Default user commands run as.
    user: Option<String>,

    /// Guest hostname.
    hostname: Option<String>,

    /// Override the image's default entrypoint.
    entrypoint: Option<Vec<String>>,

    /// When to pull the image: `always`, `if-missing`, or `never`.
    pull_policy: Option<String>,

    /// Hard cap on total sandbox lifetime, in seconds.
    max_duration_secs: Option<u64>,

    /// Stop the sandbox after this many seconds of inactivity.
    idle_timeout_secs: Option<u64>,

    /// Host-to-guest port forwards (requires the `net` feature).
    #[serde(default)]
    ports: Vec<PortMapping>,

    /// Replace an existing sandbox with the same name.
    #[serde(default)]
    replace: bool,
}

/// A single host-to-guest port forward.
#[derive(Deserialize)]
struct PortMapping {
    /// Host port to bind on the loopback interface.
    host: u16,

    /// Guest port to forward to.
    guest: u16,

    /// Transport protocol: `tcp` (default) or `udp`.
    protocol: Option<String>,
}

/// Query for `GET /v1/sandboxes`.
#[derive(Deserialize)]
struct ListQuery {
    /// Optional `key=value` label selector.
    label: Option<String>,
}

/// Query for `DELETE /v1/sandboxes/{name}`.
#[derive(Deserialize)]
struct RemoveQuery {
    /// Stop the sandbox first if it is still running.
    #[serde(default)]
    force: bool,
}

/// Public JSON representation of sandbox metrics.
#[derive(Serialize)]
struct MetricsView {
    cpu_percent: f32,
    memory_bytes: u64,
    memory_limit_bytes: u64,
    disk_read_bytes: u64,
    disk_write_bytes: u64,
    net_rx_bytes: u64,
    net_tx_bytes: u64,
    uptime_secs: u64,
    timestamp: String,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Routes for sandbox lifecycle management.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/sandboxes", post(create).get(list))
        .route("/v1/sandboxes/:name", get(retrieve).delete(remove))
        .route("/v1/sandboxes/:name/start", post(start))
        .route("/v1/sandboxes/:name/stop", post(stop))
        .route("/v1/sandboxes/:name/kill", post(kill))
        .route("/v1/sandboxes/:name/metrics", get(metrics))
}

/// `POST /v1/sandboxes` — create and boot a sandbox in the background.
async fn create(
    Json(req): Json<CreateRequest>,
) -> Result<(StatusCode, Json<SandboxView>), ApiError> {
    let name = req.name.unwrap_or_else(generate_name);
    let mut builder = Sandbox::builder(name.as_str()).image(req.image.as_str());

    if let Some(cpus) = req.cpus {
        builder = builder.cpus(cpus);
    }
    if let Some(mib) = req.memory_mib {
        builder = builder.memory(mib);
    }
    for (key, value) in req.env {
        builder = builder.env(key, value);
    }
    for (key, value) in req.labels {
        builder = builder.label(key, value);
    }
    if let Some(workdir) = req.workdir {
        builder = builder.workdir(workdir);
    }
    if let Some(shell) = req.shell {
        builder = builder.shell(shell);
    }
    if let Some(user) = req.user {
        builder = builder.user(user);
    }
    if let Some(hostname) = req.hostname {
        builder = builder.hostname(hostname);
    }
    if let Some(entrypoint) = req.entrypoint {
        builder = builder.entrypoint(entrypoint);
    }
    if let Some(policy) = req.pull_policy.as_deref() {
        builder = builder.pull_policy(parse_pull_policy(policy)?);
    }
    if let Some(secs) = req.max_duration_secs {
        builder = builder.max_duration(secs);
    }
    if let Some(secs) = req.idle_timeout_secs {
        builder = builder.idle_timeout(secs);
    }
    if req.replace {
        builder = builder.replace();
    }

    for mapping in &req.ports {
        builder = apply_port(builder, mapping)?;
    }

    let sandbox = builder.detached(true).create().await?;
    // Release lifecycle ownership so the sandbox keeps running after
    // this request completes.
    sandbox.detach().await;

    let handle = Sandbox::get(&name).await?;
    Ok((StatusCode::CREATED, Json(SandboxView::from_handle(&handle))))
}

/// `GET /v1/sandboxes` — list sandboxes, optionally filtered by label.
async fn list(Query(query): Query<ListQuery>) -> Result<Json<Vec<SandboxView>>, ApiError> {
    let handles = match query.label {
        Some(label) => {
            let (key, value) = parse_label(&label)?;
            Sandbox::list_with(SandboxFilter::new().label(key, value)).await?
        }
        None => Sandbox::list().await?,
    };

    let views = handles.iter().map(SandboxView::from_handle).collect();
    Ok(Json(views))
}

/// `GET /v1/sandboxes/{name}` — retrieve a single sandbox.
async fn retrieve(Path(name): Path<String>) -> Result<Json<SandboxView>, ApiError> {
    let handle = Sandbox::get(&name).await?;
    Ok(Json(SandboxView::from_handle(&handle)))
}

/// `POST /v1/sandboxes/{name}/start` — start a stopped sandbox.
async fn start(Path(name): Path<String>) -> Result<Json<SandboxView>, ApiError> {
    let handle = Sandbox::get(&name).await?;
    match handle.status() {
        SandboxStatus::Running | SandboxStatus::Draining => {}
        SandboxStatus::Stopped | SandboxStatus::Crashed => {
            let sandbox = handle.start_detached().await?;
            sandbox.detach().await;
        }
        SandboxStatus::Paused => {
            return Err(ApiError::conflict(format!(
                "sandbox '{name}' is paused and cannot be started"
            )));
        }
    }

    let handle = Sandbox::get(&name).await?;
    Ok(Json(SandboxView::from_handle(&handle)))
}

/// `POST /v1/sandboxes/{name}/stop` — gracefully stop a sandbox.
async fn stop(Path(name): Path<String>) -> Result<Json<SandboxView>, ApiError> {
    let handle = Sandbox::get(&name).await?;
    handle.stop().await?;

    let handle = Sandbox::get(&name).await?;
    Ok(Json(SandboxView::from_handle(&handle)))
}

/// `POST /v1/sandboxes/{name}/kill` — force-kill a sandbox immediately.
async fn kill(Path(name): Path<String>) -> Result<Json<SandboxView>, ApiError> {
    let mut handle = Sandbox::get(&name).await?;
    handle.kill().await?;

    let handle = Sandbox::get(&name).await?;
    Ok(Json(SandboxView::from_handle(&handle)))
}

/// `DELETE /v1/sandboxes/{name}` — remove a stopped sandbox.
async fn remove(
    Path(name): Path<String>,
    Query(query): Query<RemoveQuery>,
) -> Result<StatusCode, ApiError> {
    let handle = Sandbox::get(&name).await?;
    if query.force
        && matches!(
            handle.status(),
            SandboxStatus::Running | SandboxStatus::Draining
        )
    {
        handle.stop().await?;
    }

    // Re-resolve so removal sees the reconciled, post-stop status.
    let handle = Sandbox::get(&name).await?;
    handle.remove().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /v1/sandboxes/{name}/metrics` — latest metrics snapshot.
async fn metrics(Path(name): Path<String>) -> Result<Json<MetricsView>, ApiError> {
    let handle = Sandbox::get(&name).await?;
    let metrics = handle.metrics().await?;
    Ok(Json(metrics_view(&metrics)))
}

fn apply_port(
    builder: microsandbox::sandbox::SandboxBuilder,
    mapping: &PortMapping,
) -> Result<microsandbox::sandbox::SandboxBuilder, ApiError> {
    match mapping.protocol.as_deref() {
        None | Some("tcp") => Ok(builder.port(mapping.host, mapping.guest)),
        Some("udp") => Ok(builder.port_udp(mapping.host, mapping.guest)),
        Some(other) => Err(ApiError::bad_request(format!(
            "invalid port protocol '{other}' (expected 'tcp' or 'udp')"
        ))),
    }
}

/// Parse a pull policy string into a [`PullPolicy`].
fn parse_pull_policy(value: &str) -> Result<PullPolicy, ApiError> {
    match value {
        "always" => Ok(PullPolicy::Always),
        "if-missing" => Ok(PullPolicy::IfMissing),
        "never" => Ok(PullPolicy::Never),
        other => Err(ApiError::bad_request(format!(
            "invalid pull_policy '{other}' (expected 'always', 'if-missing', or 'never')"
        ))),
    }
}

/// Split a `key=value` label selector. A bare `key` matches an empty value.
fn parse_label(label: &str) -> Result<(String, String), ApiError> {
    match label.split_once('=') {
        Some((key, _)) if key.is_empty() => {
            Err(ApiError::bad_request("label key must not be empty"))
        }
        Some((key, value)) => Ok((key.to_string(), value.to_string())),
        None => Ok((label.to_string(), String::new())),
    }
}

/// Generate a random sandbox name (`msb-XXXXXXXX`).
fn generate_name() -> String {
    use rand::RngExt;
    let id: u32 = rand::rng().random();
    format!("msb-{id:08x}")
}

fn metrics_view(metrics: &SandboxMetrics) -> MetricsView {
    MetricsView {
        cpu_percent: metrics.cpu_percent,
        memory_bytes: metrics.memory_bytes,
        memory_limit_bytes: metrics.memory_limit_bytes,
        disk_read_bytes: metrics.disk_read_bytes,
        disk_write_bytes: metrics.disk_write_bytes,
        net_rx_bytes: metrics.net_rx_bytes,
        net_tx_bytes: metrics.net_tx_bytes,
        uptime_secs: metrics.uptime.as_secs(),
        timestamp: metrics.timestamp.to_rfc3339(),
    }
}
