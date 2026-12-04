# TASK-32 — New backend: `api-rust` (axum + `regex`)

| | |
|---|---|
| **Phase** | 15 |
| **Depends on** | TASK-02, TASK-14, TASK-28 |
| **Blocks** | TASK-34, TASK-35, TASK-36 |
| **Plan** | [docs/plan/2026-12-04-add-rust-backend.md](../plan/2026-12-04-add-rust-backend.md) |
| **Status** | Done |

## Context

Adds the fifth engine on **port 5400** with engine key **`RUST`**, so patterns can be tested
against Rust's `regex` crate. It mirrors the separation of concerns of the other backends
(entry point, routes, services, options, middleware). The contract's MUST rules do not change.

## Decisions

See the plan. The load-bearing ones: D1 (axum, Cosmos over REST, `ring` TLS provider), D3 (flag
mapping, Ascii keeps the crate's native strictness), D5 (UTF-16 offsets), D6 (timeouts and 413),
D8 (canonical OpenAPI embedded by `build.rs`).

## Deliverables

| File | Purpose |
|---|---|
| `api-rust/Cargo.toml`, `Cargo.lock` | Pinned dependencies, `rust-version = "1.89"`, release profile. |
| `api-rust/build.rs` | Embeds the canonical spec as JSON; records `rustc` and `regex` versions. |
| `api-rust/.gitignore` | Ignore `target/`. |
| `src/main.rs` | Entry point: limits, bounded telemetry init, CORS layer, listener. |
| `src/routes/{mod,home,regex}.rs` | Router; `GET /`, capabilities, OpenAPI, Scalar; `POST /api/regex`. |
| `src/middleware/{cors,max_body_size,request_timeout}.rs` | CORS without `*`; 413 before parsing; 5 s timeout as HTTP 200. |
| `src/options.rs` | Bit constants, `build_regex`, the full option registry. |
| `src/services/regex_processor.rs` | Matching, groups, captures, replace, 15 s deadline, UTF-16 offsets. |
| `src/services/capabilities.rs` | Capability document; declares `ENGINE_KEY`. |
| `src/services/telemetry.rs` | Cosmos REST + managed identity, fire-and-forget writes. |
| `src/problem.rs`, `src/models.rs` | RFC 9457 bodies; wire types with no null-omission. |

## Acceptance criteria

- `cargo build --release` and `cargo test` succeed; the binary serves on 5400.
- `GET /` → 302; `GET /api/version` → 404; `/openapi/v1.json` and `/scalar/v1` → 200.
- **`tests/contract` passes against `BASE_URL=http://localhost:5400`** with no change made to
  accommodate the engine.
- A body over 8192 bytes, including a chunked one, gets 413 `application/problem+json`.
- With an unreachable `COSMOS_ENDPOINT`, the app starts and `POST /api/regex` returns HTTP 200.

## Out of scope

The new bits on the other engines (TASK-33), frontend (TASK-34), workflows (TASK-35), docs (TASK-36).
