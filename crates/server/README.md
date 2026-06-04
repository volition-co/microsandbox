# microsandbox-server

`msb-server` is an HTTP REST API in front of the microsandbox SDK. It lets you
create and manage sandboxes, run commands, read and write files, stream logs,
and manage images, volumes, and snapshots without driving the `msb` CLI
directly.

The API surface is modeled after the [Runloop devbox
API](https://docs.runloop.ai/api-reference/devbox): sandboxes are
resource-oriented (`/v1/sandboxes`), and execution, filesystem, logs, and
metrics hang off a sandbox as sub-resources.

The server keeps no state of its own. Every request goes through the same global
microsandbox catalog the CLI uses, so sandboxes created via the API are visible
to `msb` and vice versa.

See [`RUNLOOP_PARITY.md`](./RUNLOOP_PARITY.md) for the list of Runloop features
microsandbox does not yet support.

## Running

The server spawns sandbox VMs by invoking the `msb` binary, so `msb` must be
resolvable at runtime: installed under `~/.microsandbox/bin`, on your `PATH`, or
pointed at by the `MSB_PATH` environment variable.

```bash
# Build (workspace root)
cargo build -p microsandbox-server

# Run, bound to localhost:5555 by default
./target/debug/msb-server --bind 127.0.0.1:5555

# Require a bearer token on every request
./target/debug/msb-server --api-key "$(openssl rand -hex 16)"
# or
MSB_SERVER_API_KEY=secret ./target/debug/msb-server
```

When an API key is configured, every request (including `/health`) must send
`Authorization: Bearer <token>`. Without a key, the API is unauthenticated —
bind it to loopback or a trusted network only.

Logging honors `RUST_LOG` (defaults to `info`).

## Endpoints

All request and response bodies are JSON. Errors return
`{ "error": { "code": "...", "message": "..." } }` with an appropriate HTTP
status (`400`, `401`, `404`, `409`, `408`, or `500`).

### Health

| Method | Path      | Description       |
| ------ | --------- | ----------------- |
| GET    | `/health` | Liveness probe.   |

### Sandboxes

| Method | Path                              | Description                                  |
| ------ | --------------------------------- | -------------------------------------------- |
| POST   | `/v1/sandboxes`                   | Create and boot a sandbox in the background. |
| GET    | `/v1/sandboxes`                   | List sandboxes (`?label=key=value` filter).  |
| GET    | `/v1/sandboxes/{name}`            | Retrieve a sandbox.                          |
| POST   | `/v1/sandboxes/{name}/start`      | Start a stopped sandbox.                     |
| POST   | `/v1/sandboxes/{name}/stop`       | Gracefully stop a sandbox.                   |
| POST   | `/v1/sandboxes/{name}/kill`       | Force-kill a sandbox.                        |
| DELETE | `/v1/sandboxes/{name}`            | Remove a sandbox (`?force=true` to stop it). |
| GET    | `/v1/sandboxes/{name}/metrics`    | Latest CPU/memory/disk/network metrics.      |

Create body (only `image` is required):

```json
{
  "image": "python",
  "name": "my-box",
  "cpus": 2,
  "memory_mib": 1024,
  "env": { "KEY": "value" },
  "labels": { "team": "research" },
  "workdir": "/app",
  "shell": "/bin/bash",
  "user": "root",
  "hostname": "my-box",
  "entrypoint": ["/usr/bin/env"],
  "pull_policy": "if-missing",
  "max_duration_secs": 3600,
  "idle_timeout_secs": 300,
  "ports": [{ "host": 8080, "guest": 80, "protocol": "tcp" }],
  "replace": false
}
```

### Execution

| Method | Path                         | Description                          |
| ------ | ---------------------------- | ------------------------------------ |
| POST   | `/v1/sandboxes/{name}/exec`  | Run a command and wait for it.       |

```json
{ "command": "python", "args": ["-c", "print('hi')"], "timeout_ms": 10000 }
```

Set `"shell": true` to run `command` through the sandbox's shell. The response is
`{ "exit_code", "success", "stdout", "stderr" }`.

### Filesystem

File contents cross the API as base64 so binary files round-trip safely.

| Method | Path                              | Body                          |
| ------ | --------------------------------- | ----------------------------- |
| POST   | `/v1/sandboxes/{name}/fs/read`    | `{ "path" }`                  |
| POST   | `/v1/sandboxes/{name}/fs/write`   | `{ "path", "content" }` or `{ "path", "content_base64" }` |
| POST   | `/v1/sandboxes/{name}/fs/list`    | `{ "path" }`                  |
| POST   | `/v1/sandboxes/{name}/fs/mkdir`   | `{ "path" }`                  |
| POST   | `/v1/sandboxes/{name}/fs/remove`  | `{ "path" }`                  |
| POST   | `/v1/sandboxes/{name}/fs/stat`    | `{ "path" }`                  |
| POST   | `/v1/sandboxes/{name}/fs/rename`  | `{ "from", "to" }`            |
| POST   | `/v1/sandboxes/{name}/fs/copy`    | `{ "from", "to" }`            |

`read` returns `{ "path", "size", "content_base64" }`.

### Logs

| Method | Path                         | Description                                  |
| ------ | ---------------------------- | -------------------------------------------- |
| GET    | `/v1/sandboxes/{name}/logs`  | Captured output. Works for stopped sandboxes. |

Query params: `tail`, `source` (`stdout`/`stderr`/`output`/`system`), `since`,
`until` (RFC 3339).

### Snapshots

| Method | Path                               | Description                            |
| ------ | ---------------------------------- | -------------------------------------- |
| POST   | `/v1/sandboxes/{name}/snapshot`    | Snapshot a stopped sandbox.            |
| GET    | `/v1/snapshots`                    | List snapshots.                        |
| GET    | `/v1/snapshots/{name}`             | Retrieve a snapshot by name or digest. |
| DELETE | `/v1/snapshots/{name}`             | Remove a snapshot (`?force=true`).     |

### Images

References can contain slashes and tags, so they travel in the request body.

| Method | Path                  | Body                                          |
| ------ | --------------------- | --------------------------------------------- |
| GET    | `/v1/images`          | —                                             |
| POST   | `/v1/images/pull`     | `{ "reference", "force", "insecure" }`        |
| POST   | `/v1/images/remove`   | `{ "reference", "force" }`                    |

### Volumes

| Method | Path                  | Description                                    |
| ------ | --------------------- | ---------------------------------------------- |
| POST   | `/v1/volumes`         | Create a named volume.                         |
| GET    | `/v1/volumes`         | List volumes.                                  |
| GET    | `/v1/volumes/{name}`  | Retrieve a volume.                             |
| DELETE | `/v1/volumes/{name}`  | Remove a volume.                               |

## Example

```bash
BASE=http://127.0.0.1:5555

# Create a sandbox
curl -s $BASE/v1/sandboxes \
  -H 'content-type: application/json' \
  -d '{"image":"python","name":"demo"}'

# Run a command
curl -s $BASE/v1/sandboxes/demo/exec \
  -H 'content-type: application/json' \
  -d '{"command":"python","args":["-c","print(2+2)"]}'

# Write and read a file
curl -s $BASE/v1/sandboxes/demo/fs/write \
  -H 'content-type: application/json' \
  -d '{"path":"/tmp/hello.txt","content":"hi"}'
curl -s $BASE/v1/sandboxes/demo/fs/read \
  -H 'content-type: application/json' \
  -d '{"path":"/tmp/hello.txt"}'

# Stop and remove
curl -s -X POST $BASE/v1/sandboxes/demo/stop
curl -s -X DELETE "$BASE/v1/sandboxes/demo?force=true"
```
