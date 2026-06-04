# Runloop parity gaps

This API is modeled after the [Runloop devbox
API](https://docs.runloop.ai/api-reference/devbox). This document lists
capabilities Runloop exposes that microsandbox does **not** offer today — either
because the underlying capability does not exist in microsandbox, or because it
exists in the SDK but is not yet surfaced over HTTP.

It is meant as a roadmap reference, not a criticism: microsandbox and Runloop
have different shapes (microsandbox is a local, rootless, self-hosted runtime;
Runloop is a hosted cloud platform), so some gaps are intentional.

## What maps cleanly today

For context, these Runloop concepts already have a direct equivalent in this
API: create/list/get/shutdown a devbox, synchronous command execution, read /
write file contents, fetch logs, disk snapshots, and (microsandbox extras) live
metrics, named volumes, image pull/list/remove, and localhost port forwarding.

## Gaps

### Execution & sessions

- **Interactive PTY sessions.** Runloop has create-or-reconnect PTY sessions
  with resize and reconnect semantics. The microsandbox SDK can attach an
  interactive TTY (`Sandbox::attach`) and stream a PTY exec, but this server
  exposes only synchronous `exec`. There is no WebSocket/streaming PTY endpoint
  and no reconnectable session model.
- **Asynchronous execution.** Runloop's `execute_async` returns an execution id
  you can poll for status, stream output from, and kill. The SDK supports
  streaming exec with a kill control (`ExecHandle` / `ExecControl`), but this
  server does not expose async execution ids, polling, or kill.

### Lifecycle

- **Suspend / resume.** Runloop can suspend a running devbox (snapshot memory +
  disk) and resume it later. microsandbox snapshots capture a *stopped*
  sandbox's disk only; there is no live memory-state suspend/resume. The
  `Paused` status exists internally but is not driveable through the API.
- **keep-alive / heartbeats.** Runloop exposes explicit keep-alive and
  on-idle policies that can be adjusted over the lifetime of a devbox.
  microsandbox supports `idle_timeout` and `max_duration` at creation only —
  they cannot be changed afterward.
- **Mutating a sandbox after creation.** Runloop has a devbox `update` call
  (labels, name, metadata). microsandbox configuration is fixed at create time;
  there is no update endpoint.

### Networking

- **Public tunnels / preview URLs.** Runloop can expose a devbox port behind a
  public HTTPS URL (a tunnel). microsandbox forwards published ports to the host
  loopback interface only — there is no managed public tunneling or
  preview-URL service.

### Files

- **Binary upload / download streaming.** Runloop has multipart `upload_file`
  and streaming `download_file` endpoints suited to large or binary payloads.
  This server transfers file contents as base64 inside JSON, which is fine for
  modest files but not for streaming large blobs or whole directories.

### Images & builds

- **Blueprints (server-side image builds).** Runloop builds custom devbox images
  from a Dockerfile-like spec and exposes build logs and previews. microsandbox
  pulls prebuilt OCI images and can apply rootfs patches/copies at create time,
  but there is no server-side image-build API.

### Platform features without a microsandbox equivalent

These are product areas Runloop offers that microsandbox does not implement at
all:

- **Browsers** — managed headless browser instances for automation.
- **Scenarios / Benchmarks / Runs** — the agent-evaluation harness.
- **Account-level secrets store** — Runloop manages named secrets centrally.
  microsandbox can inject per-sandbox secrets at create time (via the SDK's
  network secrets feature), but there is no secrets store resource.
- **Managed code / repository mounts** — Runloop can clone a Git repo or mount
  object storage into a devbox. microsandbox offers named volumes and
  copy-at-build patches, but no managed Git/object-store integration.
- **GPU and size presets** — Runloop offers resource tiers and GPU options.
  microsandbox exposes raw `cpus` and `memory_mib`, with no GPU support.
- **Webhooks / lifecycle events** — Runloop can push devbox lifecycle events.
  microsandbox has no event/webhook delivery.
- **Hosted multi-region infrastructure** — Runloop is a hosted service;
  microsandbox runs locally on the host where the server process lives.
