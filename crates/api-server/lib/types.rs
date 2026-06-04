//! API request and response types.

use std::{collections::HashMap, path::PathBuf, time::Duration};

use chrono::{DateTime, Utc};
use microsandbox::{
    ImageConfigDetail, ImageDetail, ImageHandle, ImageLayerDetail, SandboxConfig, Snapshot,
    SnapshotDestination, SnapshotFormat, SnapshotHandle,
    logs::{LogEntry, LogSource},
    sandbox::{
        ExecOptionsBuilder, FsEntry, FsEntryKind, FsMetadata, Rlimit, SandboxHandle, SandboxMetrics,
    },
    volume::VolumeHandle,
};
use serde::{Deserialize, Serialize};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Generic status response.
#[derive(Debug, Serialize)]
pub struct StatusResponse {
    /// Operation status.
    pub status: &'static str,
}

/// Error response body.
#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    /// Error message.
    pub error: String,
}

/// Sandbox creation request.
#[derive(Debug, Deserialize)]
pub struct CreateSandboxRequest {
    /// Full sandbox configuration.
    pub config: SandboxConfig,
}

/// Sandbox response.
#[derive(Debug, Serialize)]
pub struct SandboxResponse {
    /// Sandbox name.
    pub name: String,
    /// Current status.
    pub status: String,
    /// Persisted sandbox config, if it can be decoded.
    pub config: Option<SandboxConfig>,
    /// Creation timestamp.
    pub created_at: Option<DateTime<Utc>>,
    /// Last update timestamp.
    pub updated_at: Option<DateTime<Utc>>,
}

/// Command execution request.
#[derive(Debug, Deserialize)]
pub struct ExecRequest {
    /// Executable path or name.
    pub command: String,
    /// Command arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Working directory.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Guest user.
    #[serde(default)]
    pub user: Option<String>,
    /// Environment variables.
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Timeout in milliseconds.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// Allocate a PTY.
    #[serde(default)]
    pub tty: bool,
    /// Stdin as UTF-8 text.
    #[serde(default)]
    pub stdin: Option<String>,
    /// Per-exec resource limits.
    #[serde(default)]
    pub rlimits: Vec<Rlimit>,
}

/// Shell execution request.
#[derive(Debug, Deserialize)]
pub struct ShellRequest {
    /// Script body.
    pub script: String,
    /// Working directory.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Guest user.
    #[serde(default)]
    pub user: Option<String>,
    /// Environment variables.
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Timeout in milliseconds.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

/// Command execution response.
#[derive(Debug, Serialize)]
pub struct ExecResponse {
    /// Exit code.
    pub exit_code: i32,
    /// Whether the command exited successfully.
    pub success: bool,
    /// Stdout decoded as UTF-8 lossily.
    pub stdout: String,
    /// Stderr decoded as UTF-8 lossily.
    pub stderr: String,
}

/// Log response entry.
#[derive(Debug, Serialize)]
pub struct LogEntryResponse {
    /// Entry timestamp.
    pub timestamp: DateTime<Utc>,
    /// Log source.
    pub source: String,
    /// Session ID.
    pub session_id: Option<u64>,
    /// Log bytes decoded as UTF-8 lossily.
    pub data: String,
    /// Opaque resume cursor.
    pub cursor: String,
}

/// Filesystem path request.
#[derive(Debug, Deserialize)]
pub struct PathRequest {
    /// Guest path.
    pub path: String,
}

/// Rename or copy filesystem request.
#[derive(Debug, Deserialize)]
pub struct TwoPathRequest {
    /// Source path.
    pub from: String,
    /// Destination path.
    pub to: String,
}

/// Symlink request.
#[derive(Debug, Deserialize)]
pub struct SymlinkRequest {
    /// Symlink target.
    pub target: String,
    /// Symlink path.
    pub link_path: String,
}

/// Filesystem entry response.
#[derive(Debug, Serialize)]
pub struct FsEntryResponse {
    /// Path.
    pub path: String,
    /// Entry kind.
    pub kind: String,
    /// Size in bytes.
    pub size: u64,
    /// Unix mode.
    pub mode: u32,
    /// User ID.
    pub uid: u32,
    /// Group ID.
    pub gid: u32,
    /// Access timestamp.
    pub accessed: Option<DateTime<Utc>>,
    /// Modification timestamp.
    pub modified: Option<DateTime<Utc>>,
}

/// Filesystem metadata response.
#[derive(Debug, Serialize)]
pub struct FsMetadataResponse {
    /// Entry kind.
    pub kind: String,
    /// Size in bytes.
    pub size: u64,
    /// Unix mode.
    pub mode: u32,
    /// User ID.
    pub uid: u32,
    /// Group ID.
    pub gid: u32,
    /// Whether the entry is read-only.
    pub readonly: bool,
    /// Access timestamp.
    pub accessed: Option<DateTime<Utc>>,
    /// Modification timestamp.
    pub modified: Option<DateTime<Utc>>,
    /// Creation timestamp.
    pub created: Option<DateTime<Utc>>,
}

/// Image response.
#[derive(Debug, Serialize)]
pub struct ImageResponse {
    /// Image reference.
    pub reference: String,
    /// Manifest digest.
    pub manifest_digest: Option<String>,
    /// Architecture.
    pub architecture: Option<String>,
    /// Operating system.
    pub os: Option<String>,
    /// Layer count.
    pub layer_count: usize,
    /// Total image size.
    pub size_bytes: Option<i64>,
    /// Creation timestamp.
    pub created_at: Option<DateTime<Utc>>,
    /// Last-used timestamp.
    pub last_used_at: Option<DateTime<Utc>>,
}

/// Image detail response.
#[derive(Debug, Serialize)]
pub struct ImageDetailResponse {
    /// Image handle.
    pub image: ImageResponse,
    /// OCI config detail.
    pub config: Option<ImageConfigDetailResponse>,
    /// Image layers.
    pub layers: Vec<ImageLayerResponse>,
}

/// Image config detail response.
#[derive(Debug, Serialize)]
pub struct ImageConfigDetailResponse {
    /// Config digest.
    pub digest: String,
    /// Environment variables.
    pub env: Vec<String>,
    /// Default command.
    pub cmd: Option<Vec<String>>,
    /// Entrypoint.
    pub entrypoint: Option<Vec<String>>,
    /// Working directory.
    pub working_dir: Option<String>,
    /// Default user.
    pub user: Option<String>,
    /// Labels.
    pub labels: Option<serde_json::Value>,
    /// Stop signal.
    pub stop_signal: Option<String>,
}

/// Image layer response.
#[derive(Debug, Serialize)]
pub struct ImageLayerResponse {
    /// Uncompressed diff ID.
    pub diff_id: String,
    /// Compressed blob digest.
    pub blob_digest: String,
    /// OCI media type.
    pub media_type: Option<String>,
    /// Compressed size in bytes.
    pub compressed_size_bytes: Option<i64>,
    /// EROFS size in bytes.
    pub erofs_size_bytes: Option<i64>,
    /// Layer position.
    pub position: i32,
}

/// Volume creation request.
#[derive(Debug, Deserialize)]
pub struct CreateVolumeRequest {
    /// Volume name.
    pub name: String,
    /// Optional quota in MiB.
    #[serde(default)]
    pub quota_mib: Option<u32>,
    /// Labels.
    #[serde(default)]
    pub labels: HashMap<String, String>,
}

/// Volume response.
#[derive(Debug, Serialize)]
pub struct VolumeResponse {
    /// Volume name.
    pub name: String,
    /// Optional quota in MiB.
    pub quota_mib: Option<u32>,
    /// Used bytes.
    pub used_bytes: u64,
    /// Labels.
    pub labels: HashMap<String, String>,
    /// Creation timestamp.
    pub created_at: Option<DateTime<Utc>>,
}

/// Snapshot creation request.
#[derive(Debug, Deserialize)]
pub struct CreateSnapshotRequest {
    /// Source sandbox name.
    pub source_sandbox: String,
    /// Destination name under the snapshots directory.
    #[serde(default)]
    pub name: Option<String>,
    /// Explicit destination path.
    #[serde(default)]
    pub path: Option<PathBuf>,
    /// Labels.
    #[serde(default)]
    pub labels: HashMap<String, String>,
    /// Overwrite an existing snapshot artifact.
    #[serde(default)]
    pub force: bool,
    /// Record upper-layer integrity.
    #[serde(default)]
    pub record_integrity: bool,
}

/// Snapshot response.
#[derive(Debug, Serialize)]
pub struct SnapshotResponse {
    /// Snapshot digest.
    pub digest: String,
    /// Optional name.
    pub name: Option<String>,
    /// Parent snapshot digest.
    pub parent_digest: Option<String>,
    /// Image reference.
    pub image_ref: String,
    /// Upper format.
    pub format: String,
    /// Size in bytes.
    pub size_bytes: Option<u64>,
    /// Creation timestamp.
    pub created_at: String,
    /// Artifact path.
    pub path: PathBuf,
}

/// Created snapshot response.
#[derive(Debug, Serialize)]
pub struct CreatedSnapshotResponse {
    /// Snapshot digest.
    pub digest: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// Artifact path.
    pub path: PathBuf,
}

/// Metrics response.
#[derive(Debug, Serialize)]
pub struct MetricsResponse {
    /// CPU percentage.
    pub cpu_percent: f32,
    /// Resident memory bytes.
    pub memory_bytes: u64,
    /// Memory limit bytes.
    pub memory_limit_bytes: u64,
    /// Disk read bytes.
    pub disk_read_bytes: u64,
    /// Disk write bytes.
    pub disk_write_bytes: u64,
    /// Network receive bytes.
    pub net_rx_bytes: u64,
    /// Network transmit bytes.
    pub net_tx_bytes: u64,
    /// Uptime in milliseconds.
    pub uptime_ms: u128,
    /// Sample timestamp.
    pub timestamp: DateTime<Utc>,
}

//--------------------------------------------------------------------------------------------------
// Methods
//--------------------------------------------------------------------------------------------------

impl ExecRequest {
    /// Apply request options to an SDK exec options builder.
    pub fn apply_to(self, builder: ExecOptionsBuilder) -> ExecOptionsBuilder {
        builder
            .args(self.args)
            .envs(self.env)
            .maybe_cwd(self.cwd)
            .maybe_user(self.user)
            .maybe_timeout_ms(self.timeout_ms)
            .tty(self.tty)
            .maybe_stdin(self.stdin)
            .rlimits(self.rlimits)
    }
}

impl ShellRequest {
    /// Apply request options to an SDK exec options builder.
    pub fn apply_to(self, builder: ExecOptionsBuilder) -> ExecOptionsBuilder {
        builder
            .envs(self.env)
            .maybe_cwd(self.cwd)
            .maybe_user(self.user)
            .maybe_timeout_ms(self.timeout_ms)
    }
}

impl CreateSnapshotRequest {
    /// Convert the request into a snapshot builder.
    pub fn into_builder(self) -> microsandbox::SnapshotBuilder {
        let destination = match (self.name, self.path) {
            (Some(name), _) => SnapshotDestination::Name(name),
            (None, Some(path)) => SnapshotDestination::Path(path),
            (None, None) => SnapshotDestination::Name(self.source_sandbox.clone()),
        };

        let mut builder =
            microsandbox::Snapshot::builder(self.source_sandbox).destination(destination);
        for (key, value) in self.labels {
            builder = builder.label(key, value);
        }

        if self.force {
            builder = builder.force();
        }
        if self.record_integrity {
            builder = builder.record_integrity();
        }
        builder
    }
}

//--------------------------------------------------------------------------------------------------
// Trait Implementations
//--------------------------------------------------------------------------------------------------

impl From<microsandbox::sandbox::ExecOutput> for ExecResponse {
    fn from(output: microsandbox::sandbox::ExecOutput) -> Self {
        let status = output.status();
        Self {
            exit_code: status.code,
            success: status.success,
            stdout: String::from_utf8_lossy(output.stdout_bytes()).into_owned(),
            stderr: String::from_utf8_lossy(output.stderr_bytes()).into_owned(),
        }
    }
}

impl From<LogEntry> for LogEntryResponse {
    fn from(entry: LogEntry) -> Self {
        Self {
            timestamp: entry.timestamp,
            source: log_source_name(entry.source).to_string(),
            session_id: entry.session_id,
            data: String::from_utf8_lossy(&entry.data).into_owned(),
            cursor: entry.cursor.to_string(),
        }
    }
}

impl From<FsEntry> for FsEntryResponse {
    fn from(entry: FsEntry) -> Self {
        Self {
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
}

impl From<FsMetadata> for FsMetadataResponse {
    fn from(metadata: FsMetadata) -> Self {
        Self {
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
}

impl From<ImageHandle> for ImageResponse {
    fn from(handle: ImageHandle) -> Self {
        Self {
            reference: handle.reference().to_string(),
            manifest_digest: handle.manifest_digest().map(str::to_string),
            architecture: handle.architecture().map(str::to_string),
            os: handle.os().map(str::to_string),
            layer_count: handle.layer_count(),
            size_bytes: handle.size_bytes(),
            created_at: handle.created_at(),
            last_used_at: handle.last_used_at(),
        }
    }
}

impl From<ImageDetail> for ImageDetailResponse {
    fn from(detail: ImageDetail) -> Self {
        Self {
            image: detail.handle.into(),
            config: detail.config.map(Into::into),
            layers: detail.layers.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<ImageConfigDetail> for ImageConfigDetailResponse {
    fn from(config: ImageConfigDetail) -> Self {
        Self {
            digest: config.digest,
            env: config.env,
            cmd: config.cmd,
            entrypoint: config.entrypoint,
            working_dir: config.working_dir,
            user: config.user,
            labels: config.labels,
            stop_signal: config.stop_signal,
        }
    }
}

impl From<ImageLayerDetail> for ImageLayerResponse {
    fn from(layer: ImageLayerDetail) -> Self {
        Self {
            diff_id: layer.diff_id,
            blob_digest: layer.blob_digest,
            media_type: layer.media_type,
            compressed_size_bytes: layer.compressed_size_bytes,
            erofs_size_bytes: layer.erofs_size_bytes,
            position: layer.position,
        }
    }
}

impl From<VolumeHandle> for VolumeResponse {
    fn from(handle: VolumeHandle) -> Self {
        Self {
            name: handle.name().to_string(),
            quota_mib: handle.quota_mib(),
            used_bytes: handle.used_bytes(),
            labels: handle.labels().iter().cloned().collect(),
            created_at: handle.created_at(),
        }
    }
}

impl From<SnapshotHandle> for SnapshotResponse {
    fn from(handle: SnapshotHandle) -> Self {
        Self {
            digest: handle.digest().to_string(),
            name: handle.name().map(str::to_string),
            parent_digest: handle.parent_digest().map(str::to_string),
            image_ref: handle.image_ref().to_string(),
            format: snapshot_format_name(handle.format()).to_string(),
            size_bytes: handle.size_bytes(),
            created_at: handle.created_at().to_string(),
            path: handle.path().to_path_buf(),
        }
    }
}

impl From<Snapshot> for CreatedSnapshotResponse {
    fn from(snapshot: Snapshot) -> Self {
        Self {
            digest: snapshot.digest().to_string(),
            size_bytes: snapshot.size_bytes(),
            path: snapshot.path().to_path_buf(),
        }
    }
}

impl From<SandboxMetrics> for MetricsResponse {
    fn from(metrics: SandboxMetrics) -> Self {
        Self {
            cpu_percent: metrics.cpu_percent,
            memory_bytes: metrics.memory_bytes,
            memory_limit_bytes: metrics.memory_limit_bytes,
            disk_read_bytes: metrics.disk_read_bytes,
            disk_write_bytes: metrics.disk_write_bytes,
            net_rx_bytes: metrics.net_rx_bytes,
            net_tx_bytes: metrics.net_tx_bytes,
            uptime_ms: metrics.uptime.as_millis(),
            timestamp: metrics.timestamp,
        }
    }
}

impl From<SandboxHandle> for SandboxResponse {
    fn from(handle: SandboxHandle) -> Self {
        Self {
            name: handle.name().to_string(),
            status: format!("{:?}", handle.status()).to_lowercase(),
            config: handle.config().ok(),
            created_at: handle.created_at(),
            updated_at: handle.updated_at(),
        }
    }
}

impl From<microsandbox::Sandbox> for SandboxResponse {
    fn from(sandbox: microsandbox::Sandbox) -> Self {
        Self {
            name: sandbox.name().to_string(),
            status: "running".to_string(),
            config: Some(sandbox.config().clone()),
            created_at: None,
            updated_at: None,
        }
    }
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

fn fs_kind_name(kind: FsEntryKind) -> &'static str {
    match kind {
        FsEntryKind::File => "file",
        FsEntryKind::Directory => "directory",
        FsEntryKind::Symlink => "symlink",
        FsEntryKind::Other => "other",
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

fn snapshot_format_name(format: SnapshotFormat) -> &'static str {
    match format {
        SnapshotFormat::Raw => "raw",
        SnapshotFormat::Qcow2 => "qcow2",
    }
}

//--------------------------------------------------------------------------------------------------
// Traits
//--------------------------------------------------------------------------------------------------

trait ExecOptionsBuilderExt {
    fn maybe_cwd(self, cwd: Option<String>) -> Self;
    fn maybe_user(self, user: Option<String>) -> Self;
    fn maybe_timeout_ms(self, timeout_ms: Option<u64>) -> Self;
    fn maybe_stdin(self, stdin: Option<String>) -> Self;
    fn rlimits(self, rlimits: Vec<Rlimit>) -> Self;
}

impl ExecOptionsBuilderExt for ExecOptionsBuilder {
    fn maybe_cwd(self, cwd: Option<String>) -> Self {
        match cwd {
            Some(cwd) => self.cwd(cwd),
            None => self,
        }
    }

    fn maybe_user(self, user: Option<String>) -> Self {
        match user {
            Some(user) => self.user(user),
            None => self,
        }
    }

    fn maybe_timeout_ms(self, timeout_ms: Option<u64>) -> Self {
        match timeout_ms {
            Some(ms) => self.timeout(Duration::from_millis(ms)),
            None => self,
        }
    }

    fn maybe_stdin(self, stdin: Option<String>) -> Self {
        match stdin {
            Some(stdin) => self.stdin_bytes(stdin.into_bytes()),
            None => self,
        }
    }

    fn rlimits(mut self, rlimits: Vec<Rlimit>) -> Self {
        for rlimit in rlimits {
            self = self.rlimit_range(rlimit.resource, rlimit.soft, rlimit.hard);
        }
        self
    }
}
