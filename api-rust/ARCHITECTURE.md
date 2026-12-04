# api-rust — Architecture

Internal structure of the Rust backend. For the shared cross-engine contract (endpoints, schemas,
error semantics, the full option flag registry), see
[docs/design/api-contract.md](../docs/design/api-contract.md). For a narrative walkthrough of this
backend specifically, see [docs/design/api-rust.md](../docs/design/api-rust.md).

## 1. Purpose and Tech Stack

One of five interchangeable backends implementing the shared v1 API contract, using Rust's
[`regex`](https://docs.rs/regex) crate as its regex engine — a finite-automata engine that
guarantees linear-time search and therefore never backtracks.

- **Language**: Rust, edition 2024. `rust-version = "1.89"` is the declared MSRV; built and tested
  with rustc 1.99.1
- **Framework**: axum `0.8.9` on tokio `1.54` (no DI container)
- **Regex**: `regex` `1.13.2`, through `regex::RegexBuilder` on `&str`
- **JSON**: `serde` / `serde_json`
- **HTTP client** (telemetry only): `reqwest` `0.13` over `rustls` with the `ring` crypto provider
- **Other**: `chrono`, `uuid`, `os_info`, `http-body-util`, `tracing` + `tracing-subscriber`
- **Build-time**: `serde_norway` + `serde_json` (`preserve_order`) in `build.rs` (§8)
- **Telemetry**: no Azure SDK — the Cosmos DB REST API with an Entra ID token (§7)

`Cargo.lock` is committed and CI builds with `--locked`, so every build resolves the same crate
versions. The release profile enables LTO, a single codegen unit and symbol stripping; the result is
one self-contained executable, `target/release/api-rust` (`api-rust.exe` on Windows).

`reqwest` is built with `rustls-no-provider` and `rustls` with only the `ring` provider. The default
`rustls` provider, `aws-lc-rs`, needs CMake and NASM to build, which complicates the static
`x86_64-unknown-linux-musl` build that deployment relies on (§9 and
[DEPLOYMENT.md](../DEPLOYMENT.md)).

## 2. Directory Layout

```
api-rust/
├── src/
│   ├── main.rs                    # Entry point: tracing, TLS provider, telemetry init, CORS, listener (§3)
│   ├── models.rs                  # Wire types mirroring the v1 contract schemas
│   ├── options.rs                 # Option flag registry + bitmask -> RegexBuilder settings (§4)
│   ├── problem.rs                 # RFC 9457 ProblemDetails bodies for 400 and 413 (§6)
│   ├── routes/
│   │   ├── mod.rs                 # Router and AppState; per-route middleware order
│   │   ├── home.rs                # GET /, GET /api/capabilities, GET /openapi/v1.json, GET /scalar/v1
│   │   └── regex.rs               # POST /api/regex: parse, validate, match, telemetry dispatch
│   ├── middleware/
│   │   ├── cors.rs                # Allow-list CORS, never `*` (§3)
│   │   ├── max_body_size.rs       # maxRequestBodyBytes (8192) -> HTTP 413 (§6)
│   │   └── request_timeout.rs     # 5 s HTTP timeout -> HTTP 200 with an error body (§5)
│   └── services/
│       ├── regex_processor.rs     # Core matching/replace engine, 15 s deadline, UTF-16 offsets (§4, §5)
│       ├── capabilities.rs        # Builds the capability document; owns ENGINE_KEY
│       └── telemetry.rs           # Cosmos DB telemetry (§7)
├── build.rs                       # Embeds the canonical OpenAPI document and version strings (§8)
├── Cargo.toml
└── Cargo.lock
```

There is no DI container and no controller layer: handlers are plain `async fn`s, the only shared
state is an `AppState { telemetry }`, and the contract limits are `const`s in `main.rs`
(`MAX_REQUEST_BODY_BYTES`, `PATTERN_MAX_LENGTH`, `TEXT_MAX_LENGTH`, `REPLACE_MAX_LENGTH`,
`REQUEST_TIMEOUT`) that `capabilities.rs` reports, so the enforced and the advertised values cannot
diverge.

## 3. Request Pipeline

```mermaid
flowchart TD
    A[Request] --> B["CORS middleware, outermost (§3)"]
    B --> C["Router: GET /, GET /api/capabilities, GET /openapi/v1.json, GET /scalar/v1"]
    B --> D["POST /api/regex: max_body_size -> 413 (§6)"]
    D --> E["request_timeout: 5 s -> HTTP 200 (§5)"]
    E --> F["handler: parse -> validate -> spawn_blocking(match) -> telemetry send"]
```

1. **CORS** is applied with `.layer(...)` on the whole router, so it is the outermost layer and also
   decorates 400 and 413 responses. It reflects the *specific* `Origin` — never `*` — for
   `https://regextester.github.io`, anything in `ALLOW_CORS` (comma-separated), and
   `http(s)://localhost[:port]` unless `ENVIRONMENT=production`. The default is `development`, as on
   api-python and api-java, so production must set the app setting. A disallowed origin simply
   receives no CORS header. Any `OPTIONS` request is answered `200` by the middleware itself, without
   reaching the router, carrying the CORS headers when the origin is permitted.
2. **`max_body_size`** is the outer of the two route layers on `POST /api/regex` (in axum the last
   `.layer()` added is the outermost), so nothing reads the body before the 8192-byte check.
3. **`request_timeout`** wraps parsing, validation and matching.
4. **The handler** parses the JSON by hand, validates the field lengths, runs the match on tokio's
   blocking pool (`spawn_blocking`) because it is CPU-bound, hands the telemetry document to a
   spawned task, and returns.

## 4. Regex Engine Specifics

`options.rs`'s `build_regex()` feeds the bitmask to a `RegexBuilder` and maps exactly eight contract
bits: `IgnoreCase`→`case_insensitive`, `Multiline`→`multi_line`, `Singleline`→`dot_matches_new_line`,
`IgnorePatternWhitespace`→`ignore_whitespace`, `Ascii`→`unicode(false)`, `SwapGreed`→`swap_greed`,
`Crlf`→`crlf` and `Octal`→`octal`. Every other bit is never read, so it is silently ignored rather
than rejected — including `ShowCaptures` (32768), which only `show_captures()` looks at and which
therefore never reaches the builder. `REGISTRY` reports each supported bit's `flag` as the
`RegexBuilder` method name (`unicode(false)` for `Ascii`) and `defaultOptions` is `3`
(`IgnoreCase | Multiline`).

The last three bits are supported *only* here: they were added to the contract with this engine
(next free powers of two, `1 << 22` … `1 << 24`), and every other engine lists them as
`supported: false`.

Engine-specific notes:

- **Unicode is the default, `Ascii` is the opt-out** — the Python shape, and the inverse of Java's.
  `Unicode` (8192) and `UnicodeCase` (1048576) are therefore no-ops. With `Ascii` set, `\w`, `\d`,
  `\s`, `\b` and case folding become ASCII-only, and the crate rejects any pattern that could then
  match invalid UTF-8 — `.`, `[^a]`, `\xFF` — with `pattern can match invalid UTF-8`. That is kept
  deliberately: it is exactly what `regex::Regex` does, and switching to `regex::bytes::Regex` could
  report matches that split a multi-byte character, which have no character index. Write
  `(?-u:\w)` for a local opt-out instead.
- **No look-around, no backreferences.** `(?=…)`, `(?<=…)` and `\1` are compile errors
  (`look-around, including look-ahead and look-behind, is not supported`; `backreferences are not
  supported`), returned as a normal `error` with HTTP 200. They are the price of the linear-time
  guarantee, so they are not emulated.
- **`Octal`** is off by default because it turns `\1` into the character U+0001 instead of the
  backreference error above.
- **`Crlf`** makes `^`/`$` (with `Multiline`) treat `\r`, `\n` and `\r\n` as line terminators and
  never match between `\r` and `\n`; `.` then matches neither. Without it `\n` is the only
  terminator, which is why `UnixLines` is a no-op.
- **No pattern translation is needed.** `(?<name>…)` and `(?P<name>…)` are both native. Names may
  contain letters, digits, `_`, `.`, `[` and `]`, so `(?<my_group>x)` — a syntax error on Java — is
  valid here.

`regex_processor.rs` builds each match from `Regex::captures_iter`. Group names come from
`Regex::capture_names()`; unnamed groups are reported by their number. A group that did not
participate in a match is omitted, as on api-python and api-java.

**Offsets are converted.** The crate reports UTF-8 byte offsets; `index` and `length` are reported
in UTF-16 code units, through a byte→UTF-16 lookup table built once per request, because that is
the unit of `String.length` in the browser that highlights the matches — and the unit .NET, Node.js
and Java already report. (api-python reports code points; that divergence predates this engine.)

**Replacement uses the crate's native template syntax**, passed straight to `Regex::replace_all`:
`$1`, `${1}`, `$name`, `${name}` and `$$`. Two consequences differ from other engines: `$1a` refers
to a group named `1a` (which expands to nothing) — write `${1}a`; and a reference to a group that
does not exist expands to the empty string rather than failing.

`GET /api/capabilities` reports `features.captures = "single"` — `regex::Captures` keeps only the
last capture of a repeated group, so `ShowCaptures` yields a single-element `captures` array per
group/match, the same as api-nodejs, api-python and api-java.

The full contract-wide option flag table lives in [CLAUDE.md](../CLAUDE.md) and
[docs/design/api-contract.md](../docs/design/api-contract.md); `options::REGISTRY` is the runtime
source of truth for what this engine actually reports.

## 5. Timeout Implementation

- **Regex timeout (15 s)**: one `Instant` deadline covers the matching loop and the replacement
  pass. It is checked between matches, like api-nodejs and api-python, and on expiry the result is
  `"The regex match timed out (exceeded 15 seconds)."` with `matches: []`. Unlike those engines,
  nothing more is needed: the crate guarantees linear-time search in the size of the input, so a
  single match cannot run away the way a backtracking engine's can, and there is no equivalent of
  api-java's mid-match `CharSequence` to build.
- **Request timeout (5 s)**: the `request_timeout` middleware wraps the handler in
  `tokio::time::timeout(REQUEST_TIMEOUT, ...)`. On expiry the response is
  `200 { "error": "The request timed out (exceeded 5 seconds).", "replace": null, "matches": [] }` —
  never 408. Dropping the handler future abandons the `spawn_blocking` task rather than killing it
  (blocking tasks cannot be cancelled), which is safe for the same linearity reason: over at most
  1024 characters the abandoned match always finishes on its own.

## 6. Error Handling, and the 400 / 413 Paths

- **400 (validation)**: `routes/regex.rs` parses the body into a `serde_json::Value` by hand rather
  than through axum's typed `Json<T>` extractor, whose rejections are plain text. That way every
  input problem uses the contract's RFC 9457 shape with `errors: { field: string[] }`: an
  unreadable body (`body`), a field of the wrong type (`pattern`/`text`/`replace` must be a string or
  `null`, `options` a 32-bit integer), and a field over its limit — `pattern` ≤ 512, `text` and
  `replace` ≤ 1024, counted in **UTF-16 code units** like `String.length` on .NET, Node.js, Java and
  the browser. Any `int32` `options` value is accepted; unknown bits are ignored later, never
  rejected.
- **413 (body too large)**: `max_body_size` rejects a declared `Content-Length` over 8192 at once,
  then reads the body through `http_body_util::Limited`, so a chunked body or an understated
  `Content-Length` is caught too. Either way the response is `413 application/problem+json` before
  any parsing — so an oversized body is 413 even when one of its fields would also have failed
  validation.
- **Regex errors**: a `regex::Error` from `RegexBuilder::build()` is returned through `error` with
  HTTP 200, using the crate's own multi-line `Display` text, which points at the offending span
  (e.g. `regex parse error:\n    ([\n     ^\nerror: unclosed character class`). A pattern whose
  compiled program exceeds the crate's default 10 MiB size limit — `(\w{100}){50}`, for instance —
  is reported the same way: `Compiled regex exceeds size limit of 10485760 bytes.` Replacement
  itself cannot fail (§4).

## 7. Telemetry Integration

`services/telemetry.rs` mirrors api-nodejs: Entra ID over the Cosmos REST API, with **no Azure SDK
and no account key**. The Rust Azure SDK crates are still pre-1.0, and api-nodejs had already proven
the REST path in production.

`Telemetry::init()` runs from `main` **on the startup path, before the listener binds**. It reads
`COSMOS_ENDPOINT` / `COSMOS_DATABASE` / `COSMOS_CONTAINER` (defaulting to
`regex-tester-db` / `telemetry`):

- an empty endpoint disables telemetry (one info log line, nothing else);
- an endpoint that is not `https://` disables it with a warning;
- otherwise it issues one metadata read, `GET dbs/{db}/colls/{container}`, bounded by
  `tokio::time::timeout` at **10 s**, with a 5 s timeout on each HTTP call underneath. That round
  trip surfaces token acquisition and any 403 from a missing role assignment at startup rather than
  losing them in the first write. A failure or timeout logs a warning and leaves telemetry disabled
  for the life of the process; **it never fails startup**.

Verified against a blackholed endpoint (`COSMOS_ENDPOINT=https://10.255.255.1:443/` and an
unreachable `IDENTITY_ENDPOINT`): the server started and answered `POST /api/regex` with a correct
HTTP 200 after 5.2 s.

**Tokens.** In App Service the token comes from the managed identity endpoint
(`IDENTITY_ENDPOINT` + `X-IDENTITY-HEADER: $IDENTITY_HEADER`, `api-version=2019-08-01`, resource
`https://<account-host>`). Locally, without those variables, it falls back to the developer's
`az login` session via `az account get-access-token --resource https://<account-host>` — through
`cmd /C az` on Windows, where `az` is a `.cmd` shim. Tokens are cached and refreshed 5 minutes before
expiry; the cache mutex is held across a refresh, so a burst of writes shares one token request.
Each data-plane call sends `Authorization: type=aad&ver=1.0&sig=<token>`, URL-encoded as a whole.

The identity holds only the Cosmos DB Built-in Data Contributor data-plane role, so the database and
container are **never created** — the container must already exist, partitioned on `/timestamp`
(DEPLOYMENT.md §2).

**Writes** are strictly fire-and-forget: `send()` `tokio::spawn`s the POST and returns immediately;
the task logs any error as a warning and swallows it. Over REST the partition key must be explicit,
so each write carries `x-ms-documentdb-partitionkey: ["<timestamp>"]`, matching the container's
`/timestamp` path — a mismatch would fail every write silently.

The document has the standard 12 camelCase fields: `id` (UUID v4), `engineKey` (`ENGINE_KEY` from
`services/capabilities.rs` = `"RUST"` — the same constant `GET /api/capabilities` uses), `timestamp`
(UTC ISO-8601 with milliseconds and `Z`), `host`, `userAgent`, `pattern`, `text`, `replace`,
`options` (integer), `durationMs`, `matchCount`, `error`.

## 8. OpenAPI Generation and Where the Document Is Served

api-rust generates **no** OpenAPI document from its code. `build.rs` reads the canonical
[docs/open-api/regex-tester-api.v1.yaml](../docs/open-api/regex-tester-api.v1.yaml), converts it to
JSON (`serde_norway` → `serde_json` with `preserve_order`, so key order survives), and the binary
embeds the result with `include_str!`. `GET /openapi/v1.json` serves it byte-for-byte — the
contract's "this document (or an identical copy)" — so it can never drift from the contract.

The consequence is the reverse of every other engine: **editing the canonical YAML changes what
api-rust serves** on its next build. That is why `deploy-api-rust.yml`'s path filter includes the
YAML, and why
[docs/open-api/api-rust.v1.json](../docs/open-api/api-rust.v1.json) must be regenerated after any
contract edit.

`GET /scalar/v1` is a small static HTML page that loads Scalar's API reference from the jsDelivr CDN
and points it at `/openapi/v1.json`.

`build.rs` also records `rustc --version` and the `regex` version locked in `Cargo.lock`, which
`GET /api/capabilities` reports as `runtime.framework` — e.g. `Rust 1.99.1 (regex 1.13.2)`.
`runtime.os` comes from `os_info` plus the target architecture, e.g.
`Windows 10.0.26300 x86_64`.

## 9. Rust and axum Pitfalls

Traps that are easy to reintroduce when editing this project:

- **Layer order is reversed.** In axum the last `.layer()` added is the outermost. On
  `POST /api/regex`, `max_body_size` must stay the outer layer, or the 5 s timeout and the parser
  would run before the 413 check; CORS must stay on the whole router, or 400/413 responses lose
  their CORS headers and the browser reports an opaque network error instead.
- **Do not switch to the `Json<T>` extractor.** Its rejections are plain-text 400/415/422 responses,
  not the contract's ProblemDetails with `errors: { field: string[] }` (§6).
- **Install the `ring` provider first.** `reqwest` is built without a bundled crypto provider, so
  `main` installs `ring` as the process default before telemetry builds its client; without it the
  client cannot do TLS.
- **Keep matching on `spawn_blocking`.** It is CPU-bound; running it on an async worker would stall
  every other request on that thread.
- **Logs go to stdout.** `tracing-subscriber` is pinned to stdout because App Service's log stream
  classifies stderr as errors.
- **`build.rs` reads `../docs/open-api/regex-tester-api.v1.yaml`**, so the crate only builds inside
  this mono-repo; a build that cannot find the file fails rather than serving a stale contract.
- **Zip deploy drops the executable bit.** The startup command is
  `chmod +x /home/site/wwwroot/api-rust && /home/site/wwwroot/api-rust`, set by
  `deploy-api-rust.yml`. App Service has no Rust stack, so the static musl binary runs on a Linux
  `NODE|24-lts` app (any Linux built-in stack works; Node reliably injects `PORT`). See
  [DEPLOYMENT.md](../DEPLOYMENT.md) §3.

## 10. Related documents

- [docs/design/api-rust.md](../docs/design/api-rust.md) — narrative design document
- [docs/design/api-contract.md](../docs/design/api-contract.md) — the shared v1 contract
- [docs/open-api/regex-tester-api.v1.yaml](../docs/open-api/regex-tester-api.v1.yaml) — canonical OpenAPI document, served verbatim by this backend
- [docs/plan/2026-12-04-add-rust-backend.md](../docs/plan/2026-12-04-add-rust-backend.md) — why this engine, framework and deployment model were chosen
