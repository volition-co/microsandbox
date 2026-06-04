//! Image endpoints (`/v1/images`).
//!
//! Image references can contain slashes and tags, so references are
//! carried in request bodies rather than path segments.

use axum::{Json, Router, http::StatusCode, routing::{get, post}};
use microsandbox::image::{Image, ImageHandle};
use microsandbox::{MicrosandboxError, MicrosandboxResult};
use microsandbox_image::{GlobalCache, Platform, PullOptions, PullPolicy, Reference, Registry};
use serde::{Deserialize, Serialize};

use crate::{error::ApiError, state::AppState};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Body for `POST /v1/images/pull`.
#[derive(Deserialize)]
struct PullRequest {
    /// Image reference to pull (e.g. `python`, `docker.io/library/alpine:3.20`).
    reference: String,

    /// Re-download even if the image is already cached.
    #[serde(default)]
    force: bool,

    /// Connect to the registry over plain HTTP instead of HTTPS.
    #[serde(default)]
    insecure: bool,
}

/// Body for `POST /v1/images/remove`.
#[derive(Deserialize)]
struct RemoveRequest {
    /// Image reference to remove from the local cache.
    reference: String,

    /// Remove even if the image is referenced by a sandbox.
    #[serde(default)]
    force: bool,
}

/// Public JSON representation of a cached image.
#[derive(Serialize)]
struct ImageView {
    /// Image reference.
    reference: String,

    /// Total on-disk size in bytes, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    size_bytes: Option<i64>,

    /// Manifest digest, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    manifest_digest: Option<String>,

    /// Image architecture, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    architecture: Option<String>,

    /// Image OS, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    os: Option<String>,

    /// Number of layers.
    layer_count: usize,

    /// When the image was pulled/created, RFC 3339.
    #[serde(skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,

    /// When the image was last used, RFC 3339.
    #[serde(skip_serializing_if = "Option::is_none")]
    last_used_at: Option<String>,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Routes for image management.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/images", get(list))
        .route("/v1/images/pull", post(pull))
        .route("/v1/images/remove", post(remove))
}

/// `GET /v1/images` — list cached images.
async fn list() -> Result<Json<Vec<ImageView>>, ApiError> {
    let handles = Image::list().await?;
    Ok(Json(handles.iter().map(image_view).collect()))
}

/// `POST /v1/images/pull` — download an image into the local cache.
async fn pull(Json(req): Json<PullRequest>) -> Result<Json<ImageView>, ApiError> {
    pull_image(&req.reference, req.force, req.insecure).await?;
    let handle = Image::get(&req.reference).await?;
    Ok(Json(image_view(&handle)))
}

/// `POST /v1/images/remove` — remove a cached image.
async fn remove(Json(req): Json<RemoveRequest>) -> Result<StatusCode, ApiError> {
    Image::remove(&req.reference, req.force).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Pull an image into the cache and persist its metadata to the catalog.
///
/// Mirrors the CLI pull path without the interactive progress display:
/// resolve from cache when possible, otherwise build a registry client
/// and download.
async fn pull_image(reference: &str, force: bool, insecure: bool) -> MicrosandboxResult<()> {
    let global = microsandbox::config::config();
    let platform = Platform::host_linux();
    let image_ref: Reference = reference
        .parse()
        .map_err(|e| MicrosandboxError::InvalidConfig(format!("invalid image reference: {e}")))?;

    let pull_policy = if force {
        PullPolicy::Always
    } else {
        PullPolicy::IfMissing
    };
    let options = PullOptions { pull_policy, force };

    // Fast path: resolve directly from the on-disk cache.
    let cache = GlobalCache::new(&global.cache_dir())?;
    if let Some((_, metadata)) = Registry::pull_cached(&cache, &image_ref, &options)? {
        if let Err(e) = Image::persist(reference, metadata).await {
            tracing::warn!(error = %e, "failed to persist image metadata");
        }
        return Ok(());
    }

    // Slow path: build a registry client and download.
    let auth = global.resolve_registry_auth(image_ref.registry())?;
    let ca_certs = global.resolve_ca_certs().await?;
    let mut insecure_registries = global.insecure_registries();
    if insecure {
        insecure_registries.push(image_ref.registry().to_string());
    }
    let registry = Registry::builder(platform, cache)
        .auth(auth)
        .extra_ca_certs(ca_certs)
        .add_insecure_registries(insecure_registries)
        .build()?;
    registry.pull(&image_ref, &options).await?;

    // Persist freshly downloaded metadata to the catalog.
    let cache = GlobalCache::new(&global.cache_dir())?;
    match cache.read_image_metadata(&image_ref) {
        Ok(Some(metadata)) => {
            if let Err(e) = Image::persist(reference, metadata).await {
                tracing::warn!(error = %e, "failed to persist image metadata");
            }
        }
        Ok(None) => {}
        Err(e) => tracing::warn!(error = %e, "failed to read cached image metadata"),
    }

    Ok(())
}

fn image_view(handle: &ImageHandle) -> ImageView {
    ImageView {
        reference: handle.reference().to_string(),
        size_bytes: handle.size_bytes(),
        manifest_digest: handle.manifest_digest().map(str::to_string),
        architecture: handle.architecture().map(str::to_string),
        os: handle.os().map(str::to_string),
        layer_count: handle.layer_count(),
        created_at: handle.created_at().map(|dt| dt.to_rfc3339()),
        last_used_at: handle.last_used_at().map(|dt| dt.to_rfc3339()),
    }
}
