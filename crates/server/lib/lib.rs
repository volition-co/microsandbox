//! `microsandbox-server` exposes microsandbox's sandbox-management
//! capabilities over an HTTP REST API.
//!
//! The API surface is modeled after the Runloop devbox API: sandboxes
//! are created, listed, and controlled through resource-oriented
//! endpoints, and commands, filesystem access, logs, and metrics are
//! reached through sub-resources of a sandbox.
//!
//! The server is a thin layer over the [`microsandbox`] SDK. It owns no
//! persistent state of its own: every request resolves sandboxes,
//! images, volumes, and snapshots through the same global catalog the
//! `msb` CLI uses, so the API and CLI stay consistent.

#![warn(missing_docs)]

mod error;
mod routes;
mod server;
mod state;
mod views;

//--------------------------------------------------------------------------------------------------
// Exports
//--------------------------------------------------------------------------------------------------

pub use error::{ApiError, ApiResult};
pub use server::{ServerConfig, router, serve};
pub use state::AppState;
