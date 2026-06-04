# Microsandbox API server

`msb-api` is a local HTTP API for managing microsandbox resources without driving the terminal CLI.

By default it binds to `127.0.0.1:5555`. Override that with `MSB_API_ADDR`, for example:

```bash
MSB_API_ADDR=127.0.0.1:8080 cargo run -p microsandbox-api-server --bin msb-api
```

The server intentionally has no authentication in this first version and should be treated as a local developer API. Do not bind it to a public interface without putting an authenticated reverse proxy in front of it.

Sandbox boot still uses the normal microsandbox runtime launcher. Make sure `msb` is available through the standard resolution chain, or set `MSB_PATH` to the `msb` binary before starting `msb-api`.

## Endpoint summary

Sandbox lifecycle:

- `GET /health`
- `GET /v1/sandboxes`
- `POST /v1/sandboxes`
- `GET /v1/sandboxes/{name}`
- `POST /v1/sandboxes/{name}/start`
- `POST /v1/sandboxes/{name}/stop`
- `POST /v1/sandboxes/{name}/kill`
- `DELETE /v1/sandboxes/{name}`

Sandbox execution and inspection:

- `POST /v1/sandboxes/{name}/exec`
- `POST /v1/sandboxes/{name}/shell`
- `GET /v1/sandboxes/{name}/logs`
- `GET /v1/sandboxes/{name}/metrics`

Sandbox filesystem:

- `GET /v1/sandboxes/{name}/fs?path=/guest/path`
- `PUT /v1/sandboxes/{name}/fs?path=/guest/path`
- `POST /v1/sandboxes/{name}/fs/list`
- `POST /v1/sandboxes/{name}/fs/stat`
- `POST /v1/sandboxes/{name}/fs/mkdir`
- `POST /v1/sandboxes/{name}/fs/remove`
- `POST /v1/sandboxes/{name}/fs/remove-dir`
- `POST /v1/sandboxes/{name}/fs/copy`
- `POST /v1/sandboxes/{name}/fs/rename`
- `POST /v1/sandboxes/{name}/fs/symlink`
- `POST /v1/sandboxes/{name}/fs/readlink`
- `POST /v1/sandboxes/{name}/fs/realpath`

Local resources:

- `GET /v1/images`
- `GET /v1/images/{reference}`
- `DELETE /v1/images/{reference}?force=true`
- `GET /v1/volumes`
- `POST /v1/volumes`
- `GET /v1/volumes/{name}`
- `DELETE /v1/volumes/{name}`
- `GET /v1/snapshots`
- `POST /v1/snapshots`
- `GET /v1/snapshots/{name_or_digest}`
- `DELETE /v1/snapshots/{name_or_digest}?force=true`

## Examples

Create a sandbox:

```bash
curl -X POST http://127.0.0.1:5555/v1/sandboxes \
  -H 'content-type: application/json' \
  -d '{"config":{"name":"api-demo","image":{"Oci":{"reference":"python:3.12"}}}}'
```

Run a command:

```bash
curl -X POST http://127.0.0.1:5555/v1/sandboxes/api-demo/exec \
  -H 'content-type: application/json' \
  -d '{"command":"python3","args":["--version"]}'
```

Read a file:

```bash
curl 'http://127.0.0.1:5555/v1/sandboxes/api-demo/fs?path=/etc/os-release'
```

## Runloop parity notes

Runloop supports several hosted-devbox features that microsandbox does not currently expose or does not currently implement:

- Hosted authentication, API keys, restricted keys, accounts, and organization-level access controls.
- Server-side devbox metadata key/value indexes and metadata query endpoints.
- Blueprints, agents, scenarios, benchmarks, objects, axons, MCP configs, and gateway configs.
- Hosted network policy management APIs independent of sandbox creation.
- Long-lived asynchronous execution records with separate wait, status, kill, stdin, stdout-tail, and stderr-tail endpoints.
- Runloop-style PTY sessions with reconnectable WebSocket data planes and idle TTLs.
- Ephemeral public tunnels and tunnel lifecycle endpoints.
- Devbox suspend, resume, idle timer reset, and wait-for-status endpoints.
- Hosted SSH key provisioning endpoint.
- Public disk snapshot catalogs and snapshot metadata query endpoints.
- Binary object storage and signed download URL APIs.

Microsandbox functionality that remains CLI-only in this first API server:

- Pulling, loading, and saving OCI image archives as standalone operations.
- Registry credential login/logout management.
- Installing or uninstalling sandbox commands on the host.
- Updating the `msb` installation itself.
