//! HTTP route handlers, grouped by resource.

pub mod exec;
pub mod fs;
pub mod health;
pub mod image;
pub mod logs;
pub mod sandbox;
pub mod snapshot;
pub mod volume;

use microsandbox::sandbox::{Sandbox, SandboxStatus};

use crate::error::ApiError;

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Resolve a running sandbox by name and connect to its agent.
///
/// Returns a connected [`Sandbox`] that does not own the process
/// lifecycle, so the sandbox keeps running after the request ends. Used
/// by routes that need live guest communication (exec, filesystem).
///
/// - 404 if no sandbox by that name exists.
/// - 409 if the sandbox exists but is not currently running.
pub(crate) async fn connect_running(name: &str) -> Result<Sandbox, ApiError> {
    let handle = Sandbox::get(name).await?;
    match handle.status() {
        SandboxStatus::Running | SandboxStatus::Draining => Ok(handle.connect().await?),
        other => Err(ApiError::conflict(format!(
            "sandbox '{name}' is not running (status: {})",
            crate::views::status_str(other)
        ))),
    }
}
