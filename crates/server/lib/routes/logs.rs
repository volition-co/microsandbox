//! Log retrieval endpoint (`/v1/sandboxes/{name}/logs`).

use axum::{
    Json, Router,
    extract::{Path, Query},
    routing::get,
};
use microsandbox::logs::{LogEntry, LogOptions, LogSource};
use microsandbox::sandbox::Sandbox;
use serde::{Deserialize, Serialize};

use crate::{error::ApiError, state::AppState};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Query for `GET /v1/sandboxes/{name}/logs`.
#[derive(Deserialize)]
struct LogsQuery {
    /// Return only the last N entries.
    tail: Option<usize>,

    /// Filter by source: `stdout`, `stderr`, `output`, or `system`.
    source: Option<String>,

    /// Inclusive lower bound on entry timestamp (RFC 3339).
    since: Option<String>,

    /// Exclusive upper bound on entry timestamp (RFC 3339).
    until: Option<String>,
}

/// Response for a log query.
#[derive(Serialize)]
struct LogsResponse {
    /// Matching log entries in chronological order.
    entries: Vec<LogEntryView>,
}

/// A single captured log entry.
#[derive(Serialize)]
struct LogEntryView {
    /// Capture time, RFC 3339.
    timestamp: String,

    /// Source: `stdout`, `stderr`, `output`, or `system`.
    source: &'static str,

    /// Originating exec session id, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<u64>,

    /// Entry body, UTF-8 lossily decoded.
    message: String,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Routes for log retrieval.
pub fn router() -> Router<AppState> {
    Router::new().route("/v1/sandboxes/:name/logs", get(logs))
}

/// `GET /v1/sandboxes/{name}/logs` — read captured output.
///
/// Backed by the on-disk capture log, so it works for running and
/// stopped sandboxes alike.
async fn logs(
    Path(name): Path<String>,
    Query(query): Query<LogsQuery>,
) -> Result<Json<LogsResponse>, ApiError> {
    let handle = Sandbox::get(&name).await?;

    let mut opts = LogOptions {
        tail: query.tail,
        ..Default::default()
    };
    if let Some(source) = query.source.as_deref() {
        opts.sources = vec![parse_source(source)?];
    }
    if let Some(since) = query.since.as_deref() {
        opts.since = Some(parse_timestamp("since", since)?);
    }
    if let Some(until) = query.until.as_deref() {
        opts.until = Some(parse_timestamp("until", until)?);
    }

    let entries = handle.logs(&opts).await?;
    Ok(Json(LogsResponse {
        entries: entries.iter().map(entry_view).collect(),
    }))
}

fn parse_source(value: &str) -> Result<LogSource, ApiError> {
    match value {
        "stdout" => Ok(LogSource::Stdout),
        "stderr" => Ok(LogSource::Stderr),
        "output" => Ok(LogSource::Output),
        "system" => Ok(LogSource::System),
        other => Err(ApiError::bad_request(format!(
            "invalid source '{other}' (expected stdout, stderr, output, or system)"
        ))),
    }
}

fn parse_timestamp(field: &str, value: &str) -> Result<chrono::DateTime<chrono::Utc>, ApiError> {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .map_err(|e| ApiError::bad_request(format!("invalid '{field}' timestamp: {e}")))
}

fn source_str(source: LogSource) -> &'static str {
    match source {
        LogSource::Stdout => "stdout",
        LogSource::Stderr => "stderr",
        LogSource::Output => "output",
        LogSource::System => "system",
    }
}

fn entry_view(entry: &LogEntry) -> LogEntryView {
    LogEntryView {
        timestamp: entry.timestamp.to_rfc3339(),
        source: source_str(entry.source),
        session_id: entry.session_id,
        message: String::from_utf8_lossy(&entry.data).into_owned(),
    }
}
