//! Command execution endpoint (`/v1/sandboxes/{name}/exec`).

use std::collections::BTreeMap;
use std::time::Duration;

use axum::{Json, Router, extract::Path, routing::post};
use microsandbox::sandbox::{ExecOptionsBuilder, ExecOutput};
use serde::{Deserialize, Serialize};

use crate::{error::ApiError, routes::connect_running, state::AppState};

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Body for `POST /v1/sandboxes/{name}/exec`.
#[derive(Deserialize)]
struct ExecRequest {
    /// Program to run, or the script body when `shell` is `true`.
    command: String,

    /// Arguments passed to `command`. Ignored when `shell` is `true`.
    #[serde(default)]
    args: Vec<String>,

    /// Working directory for the command.
    cwd: Option<String>,

    /// User to run the command as.
    user: Option<String>,

    /// Additional environment variables.
    #[serde(default)]
    env: BTreeMap<String, String>,

    /// Optional timeout in milliseconds. The command is killed if it
    /// runs longer than this.
    timeout_ms: Option<u64>,

    /// Run `command` through the sandbox's shell (`<shell> -c <command>`)
    /// instead of executing it directly.
    #[serde(default)]
    shell: bool,
}

/// Response for a completed command.
#[derive(Serialize)]
struct ExecResponse {
    /// Process exit code.
    exit_code: i32,

    /// Whether the process exited successfully (code `0`).
    success: bool,

    /// Captured stdout (UTF-8, lossily decoded).
    stdout: String,

    /// Captured stderr (UTF-8, lossily decoded).
    stderr: String,
}

//--------------------------------------------------------------------------------------------------
// Functions
//--------------------------------------------------------------------------------------------------

/// Routes for command execution.
pub fn router() -> Router<AppState> {
    Router::new().route("/v1/sandboxes/:name/exec", post(exec))
}

/// `POST /v1/sandboxes/{name}/exec` — run a command and wait for it to finish.
async fn exec(
    Path(name): Path<String>,
    Json(req): Json<ExecRequest>,
) -> Result<Json<ExecResponse>, ApiError> {
    let sandbox = connect_running(&name).await?;

    let ExecRequest {
        command,
        args,
        cwd,
        user,
        env,
        timeout_ms,
        shell,
    } = req;

    let apply = move |mut b: ExecOptionsBuilder| {
        b = b.args(args);
        if let Some(cwd) = cwd {
            b = b.cwd(cwd);
        }
        if let Some(user) = user {
            b = b.user(user);
        }
        for (key, value) in env {
            b = b.env(key, value);
        }
        if let Some(ms) = timeout_ms {
            b = b.timeout(Duration::from_millis(ms));
        }
        b
    };

    let output = if shell {
        sandbox.shell_with(command, apply).await?
    } else {
        sandbox.exec_with(command, apply).await?
    };

    Ok(Json(to_response(&output)))
}

fn to_response(output: &ExecOutput) -> ExecResponse {
    let status = output.status();
    ExecResponse {
        exit_code: status.code,
        success: status.success,
        stdout: String::from_utf8_lossy(output.stdout_bytes()).into_owned(),
        stderr: String::from_utf8_lossy(output.stderr_bytes()).into_owned(),
    }
}
