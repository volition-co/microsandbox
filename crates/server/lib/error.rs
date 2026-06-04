//! API error type and its mapping to HTTP responses.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use microsandbox::MicrosandboxError;
use serde::Serialize;

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Convenience alias for handler results.
pub type ApiResult<T> = Result<T, ApiError>;

/// An error returned to an API client.
///
/// Carries an HTTP status, a short machine-readable `code`, and a
/// human-readable `message`. SDK errors are mapped to appropriate
/// statuses via [`From<MicrosandboxError>`].
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

/// JSON body shape for an error response: `{ "error": { ... } }`.
#[derive(Serialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Serialize)]
struct ErrorDetail {
    code: &'static str,
    message: String,
}

//--------------------------------------------------------------------------------------------------
// Methods
//--------------------------------------------------------------------------------------------------

impl ApiError {
    /// Build an error with an explicit status and code.
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    /// 400 Bad Request — the request was malformed or invalid.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request", message)
    }

    /// 404 Not Found — the addressed resource does not exist.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", message)
    }

    /// 409 Conflict — the request conflicts with current resource state.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, "conflict", message)
    }

    /// 401 Unauthorized — authentication failed or was not supplied.
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthorized", message)
    }

    /// 500 Internal Server Error — an unexpected failure.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            message,
        )
    }
}

//--------------------------------------------------------------------------------------------------
// Trait Implementations
//--------------------------------------------------------------------------------------------------

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if self.status.is_server_error() {
            tracing::error!(code = self.code, message = %self.message, "request failed");
        } else {
            tracing::debug!(code = self.code, message = %self.message, "request rejected");
        }
        let body = ErrorBody {
            error: ErrorDetail {
                code: self.code,
                message: self.message,
            },
        };
        (self.status, Json(body)).into_response()
    }
}

impl From<MicrosandboxError> for ApiError {
    fn from(err: MicrosandboxError) -> Self {
        use MicrosandboxError as E;
        let status = match &err {
            E::SandboxNotFound(_)
            | E::ImageNotFound(_)
            | E::VolumeNotFound(_)
            | E::SnapshotNotFound(_)
            | E::SnapshotImageMissing(_) => StatusCode::NOT_FOUND,

            E::SandboxAlreadyExists(_)
            | E::VolumeAlreadyExists(_)
            | E::SnapshotAlreadyExists(_)
            | E::SandboxStillRunning(_)
            | E::SnapshotSandboxRunning(_)
            | E::ImageInUse(_)
            | E::MetricsDisabled(_) => StatusCode::CONFLICT,

            E::InvalidConfig(_) | E::InvalidCursor(_) => StatusCode::BAD_REQUEST,

            E::ExecTimeout(_) => StatusCode::REQUEST_TIMEOUT,

            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };

        let code = match status {
            StatusCode::NOT_FOUND => "not_found",
            StatusCode::CONFLICT => "conflict",
            StatusCode::BAD_REQUEST => "bad_request",
            StatusCode::REQUEST_TIMEOUT => "timeout",
            _ => "internal_error",
        };

        Self::new(status, code, err.to_string())
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        // Prefer the typed mapping when the chain carries an SDK error.
        match err.downcast::<MicrosandboxError>() {
            Ok(sdk) => sdk.into(),
            Err(other) => ApiError::internal(other.to_string()),
        }
    }
}
