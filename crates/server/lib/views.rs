//! Response views shared across routes.

use std::collections::BTreeMap;

use microsandbox::sandbox::{RootfsSource, SandboxHandle, SandboxStatus};
use serde::Serialize;

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Public JSON representation of a sandbox.
#[derive(Serialize)]
pub struct SandboxView {
    /// Unique sandbox name.
    pub name: String,

    /// Lifecycle status: `running`, `draining`, `paused`, `stopped`, or `crashed`.
    pub status: &'static str,

    /// Image or rootfs source the sandbox was created from.
    pub image: String,

    /// Number of virtual CPUs.
    pub cpus: u8,

    /// Memory in MiB.
    pub memory_mib: u32,

    /// Default working directory for commands, if configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workdir: Option<String>,

    /// Default user commands run as, if configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,

    /// Labels attached to the sandbox.
    pub labels: BTreeMap<String, String>,

    /// When the sandbox was first created, RFC 3339.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,

    /// When the sandbox record was last updated, RFC 3339.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

impl SandboxView {
    /// Build a view from a [`SandboxHandle`].
    ///
    /// Configuration fields are best-effort: if the stored config JSON
    /// cannot be parsed (e.g. it predates a schema change) the view
    /// still reports the name, status, and timestamps.
    pub fn from_handle(handle: &SandboxHandle) -> Self {
        let config = handle.config().ok();
        let (image, cpus, memory_mib, workdir, user, labels) = match config {
            Some(c) => (
                rootfs_to_string(&c.image),
                c.cpus,
                c.memory_mib,
                c.workdir.clone(),
                c.user.clone(),
                c.labels.into_iter().collect(),
            ),
            None => (String::new(), 0, 0, None, None, BTreeMap::new()),
        };

        Self {
            name: handle.name().to_string(),
            status: status_str(handle.status()),
            image,
            cpus,
            memory_mib,
            workdir,
            user,
            labels,
            created_at: handle.created_at().map(|dt| dt.to_rfc3339()),
            updated_at: handle.updated_at().map(|dt| dt.to_rfc3339()),
        }
    }
}

/// Stable lowercase string for a [`SandboxStatus`].
pub fn status_str(status: SandboxStatus) -> &'static str {
    match status {
        SandboxStatus::Running => "running",
        SandboxStatus::Draining => "draining",
        SandboxStatus::Paused => "paused",
        SandboxStatus::Stopped => "stopped",
        SandboxStatus::Crashed => "crashed",
    }
}

/// Render a [`RootfsSource`] as a human-readable string.
fn rootfs_to_string(source: &RootfsSource) -> String {
    match source {
        RootfsSource::Oci(oci) => oci.reference.clone(),
        RootfsSource::Bind(path) => path.display().to_string(),
        RootfsSource::DiskImage { path, .. } => path.display().to_string(),
    }
}
