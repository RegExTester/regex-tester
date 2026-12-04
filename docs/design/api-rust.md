# api-rust — Design Document

> See also: [api-rust/ARCHITECTURE.md](../../api-rust/ARCHITECTURE.md) for the internal request pipeline, timeout implementation, and telemetry details.

## 1. Overview

axum backend for the RegEx Tester application. Implements the [canonical v1 API
contract](api-contract.md) using Rust's [`regex`](https://docs.rs/regex) crate, providing the same
endpoints and response shapes as `api-dotnet`, `api-nodejs`, `api-python` and `api-java`.

The `regex` crate is a finite-automata engine: it guarantees linear-time search and never
backtracks, and in exchange it supports no look-around and no backreferences. That trade is the
reason this engine is worth comparing side by side with the other four, and it is reported
faithfully rather than papered over (§5, §12).

## 2. Technology Stack

- **Language**: Rust, edition 2024; MSRV `rust-version = "1.89"` (built and tested with rustc 1.99.1)
- **Framework**: axum 0.8 on tokio 1.54, no DI container
- **Regex**: `regex` 1.13 (`regex::RegexBuilder` on `&str`)
- **Build**: Cargo; `cargo build --release` produces a single executable,
  `target/release/api-rust`. `Cargo.lock` is committed and CI builds with `--locked`
- **API Docs**: the canonical OpenAPI document, embedded at build time and served verbatim, with a
  Scalar explorer (§10)
- **Dependencies**: `axum`, `tokio`, `regex`, `serde`, `serde_json`, `reqwest` (rustls with the
  `ring` provider), `rustls`, `chrono`, `uuid`, `os_info`, `http-body-util`, `tracing`,
  `tracing-subscriber`; build-time `serde_norway` and `serde_json` (see `Cargo.toml`)

## 3. Project Structure

```
api-rust/
├── src/
│   ├── main.rs                    # Entry point: tracing, TLS provider, telemetry init, CORS, listener
│   ├── models.rs                  # Wire types mirroring the v1 contract schemas
│   ├── options.rs                 # Option flag registry and bitmask -> RegexBuilder settings
│   ├── problem.rs                 # RFC 9457 ProblemDetails for 400 and 413
│   ├── routes/                    # mod.rs (router), home.rs, regex.rs
│   ├── middleware/                # cors.rs, max_body_size.rs, request_timeout.rs
│   └── services/
│       ├── regex_processor.rs     # Core regex-crate matching/replace engine, 15s deadline
│       ├── capabilities.rs        # Builds the GET /api/capabilities response body; owns ENGINE_KEY
│       └── telemetry.rs           # Cosmos DB telemetry, standardized across all five backends (see §12)
├── build.rs                       # Embeds the canonical OpenAPI document and version strings
├── Cargo.toml
└── Cargo.lock
```

The layout mirrors the other backends' separation of concerns — routes, middleware, services and an
options module — without a DI container: handlers are plain functions and the only shared state is
the telemetry client.

## 4. API Endpoints

Same contract as the other four backends. See [api-contract.md](api-contract.md) and
[regex-tester-api.v1.yaml](../open-api/regex-tester-api.v1.yaml) for the full request/response
schemas.

### GET /

302 redirect to `https://regextester.github.io/`.

### GET /api/capabilities

Returns engine identity, runtime, limits, features, and the full option flag registry
(`Cache-Control: public, max-age=86400`).

```json
{
  "engineKey": "RUST",
  "engineName": "Rust",
  "contractVersion": "1.0",
  "runtime": {
    "os": "Windows 10.0.26300 x86_64",
    "framework": "Rust 1.99.1 (regex 1.13.2)"
  },
  "defaultOptions": 3
}
```

`runtime.framework` is recorded by `build.rs` from `rustc --version` and the `regex` version locked
in `Cargo.lock`. `features.captures` is `"single"` — see §12.

### POST /api/regex

Executes a `regex` crate pattern against `text`. Same request/response schema as the other
backends.

```json
{
  "pattern": "(?<word>\\w+)",
  "text": "hello world",
  "replace": "${word}!",
  "options": 0
}
```

An invalid or unsupported pattern, or a 15-second timeout, returns HTTP 200 with `error` populated
and `matches: []`. An empty or `null` `pattern` returns
`{ "error": null, "replace": null, "matches": [] }`.

### GET /openapi/v1.json and GET /scalar/v1

`build.rs` converts the canonical
[regex-tester-api.v1.yaml](../open-api/regex-tester-api.v1.yaml) to JSON at compile time and the
binary serves it unchanged at `/openapi/v1.json`. `/scalar/v1` is a static page that loads Scalar
from the jsDelivr CDN and points it at that document.

## 5. Core Service: regex_processor

`src/services/regex_processor.rs`:

- `process(pattern, text, replace, options)` returns a `RegexResult`.
- An empty/`null` `pattern` short-circuits to `{ error: null, replace: null, matches: [] }`
  before any compilation is attempted.
- **No pattern translation.** `(?<name>...)` and `(?P<name>...)` are both native syntax. Group
  names may contain letters, digits, `_`, `.`, `[` and `]`, so `(?<my_group>x)` is valid — unlike
  on api-java.
- **Unsupported syntax is an error, not a crash.** Look-around (`(?=…)`, `(?<=…)`) and
  backreferences (`\1`) are rejected by the crate at compile time and returned through `error`
  with the crate's multi-line message, e.g.
  `regex parse error:\n    (?=a)\n    ^^^\nerror: look-around, including look-ahead and look-behind, is not supported`.
  A pattern whose compiled form exceeds the crate's 10 MiB size limit (e.g. `(\w{100}){50}`)
  returns `Compiled regex exceeds size limit of 10485760 bytes.`
- Iterates `Regex::captures_iter`, checking a 15-second deadline between matches; on expiry returns
  `"The regex match timed out (exceeded 15 seconds)."` with `matches: []`.
- For each match, groups that did not participate are skipped, as on api-python and api-java.
- Named groups report their name; numbered groups fall back to their index as a string.
- **Offsets are UTF-16 code units.** The crate reports UTF-8 byte offsets; they are converted so
  `index`/`length` mean the same thing as on .NET, Node.js and Java and in the browser — `\d+`
  against `😀12` reports `index: 2`, `length: 2`.
- **Replacement uses the crate's native template syntax** (`Regex::replace_all`): `$1`, `${1}`,
  `$name`, `${name}` and `$$`. `$1a` names a group called `1a`, so write `${1}a`; a reference to a
  group that does not exist expands to the empty string, never an error.

## 6. Regex Options — contract flags to Rust `RegexBuilder` mapping

| Value | Name | `RegexBuilder` setting (inline flag) | Notes |
|---|---|---|---|
| 1 | IgnoreCase | `case_insensitive` (`i`) | Supported — folds with Unicode rules unless `Ascii` is set |
| 2 | Multiline | `multi_line` (`m`) | Supported |
| 4 | ExplicitCapture | — | No-op — use `(?:...)` for a non-capturing group |
| 8 | Compiled | — | No-op — every `Regex` is always compiled to finite automata |
| 16 | Singleline | `dot_matches_new_line` (`s`) | Supported |
| 32 | IgnorePatternWhitespace | `ignore_whitespace` (`x`) | Supported |
| 64 | RightToLeft | — | No-op |
| 256 | ECMAScript | — | No-op |
| 512 | CultureInvariant | — | No-op — case folding is never culture-specific |
| 1024 | NonBacktracking | — | No-op — the crate never backtracks anyway |
| 2048 | HasIndices | — | No-op — indices are always reported |
| 4096 | Global | — | No-op (this engine always returns every match; see api-contract.md §4) |
| 8192 | Unicode | — | No-op — Unicode mode is already the default; `Ascii` is the meaningful bit |
| 16384 | UnicodeSets | — | No-op — nested classes and the `&&`, `--`, `~~` set operators are always available |
| 32768 | ShowCaptures | custom, stripped | Supported — populates single-element `captures` arrays |
| 65536 | Sticky | — | No-op |
| 131072 | Ascii | `unicode(false)` (`-u`) | Supported — see below |
| 262144 | UnixLines | — | No-op — `\n` is already the only line terminator unless `Crlf` is set |
| 524288 | Literal | — | No-op — escape at the call site with `regex::escape` instead |
| 1048576 | UnicodeCase | — | No-op — Unicode case folding is already the default |
| 2097152 | CanonicalEquivalence | — | No-op |
| 4194304 | SwapGreed | `swap_greed` (`U`) | Supported — `a+` becomes lazy and `a+?` greedy |
| 8388608 | Crlf | `crlf` (`R`) | Supported — with `Multiline`, `^`/`$` treat `\r`, `\n` and `\r\n` as line terminators and never match between `\r` and `\n`; `.` matches neither `\r` nor `\n` |
| 16777216 | Octal | `octal` | Supported — allows `\141` for `a` |

The last three bits exist in the registry because of this engine: they were added with it as the
next free powers of two, and every other engine lists them as `supported: false` with an
explanation (api-contract.md §7). `GET /api/capabilities` reports the `RegexBuilder` method name as
each supported bit's `flag`; `defaultOptions` is `3` (`IgnoreCase | Multiline`), as on Python and
Java.

`Ascii` is the Python-shaped bit: the crate is Unicode-aware by default and this opts out, making
`\w`, `\d`, `\s`, `\b` and case folding ASCII-only. It deliberately keeps the crate's native
strictness — a pattern that could then match invalid UTF-8 (`.`, `[^a]`, `\xFF`) is rejected with
`pattern can match invalid UTF-8`, exactly as `regex::Regex` rejects it. Accepting it would require
`regex::bytes::Regex`, which can report matches that split a multi-byte character. To restrict just
one class, write `(?-u:\w)` and keep Unicode on.

`Octal` is off by default for a reason: with it, `\1` silently means the character U+0001 instead
of the `backreferences are not supported` error.

Four `RegexBuilder` options are deliberately **not** given a bit: `size_limit`, `dfa_size_limit` and
`nest_limit` are numeric resource limits (the crate's defaults are used), and `line_terminator`
takes a byte value rather than a boolean (`Crlf` covers the practical case). See api-contract.md §7.

`src/options.rs` is the single source of truth for this table (`build_regex` and `REGISTRY`);
unsupported/unknown bits are never read, so they are silently ignored rather than rejected.

## 7. Request Timeout

- **HTTP timeout**: 5 seconds. A middleware wraps the handler in `tokio::time::timeout`; on expiry
  the response is HTTP 200 with
  `{ "error": "The request timed out (exceeded 5 seconds).", "replace": null, "matches": [] }` —
  never HTTP 408.
- **Regex timeout**: 15 seconds, checked between matches like api-nodejs and api-python. That is
  sufficient here, unlike on those engines: linear-time search means no single match can run away,
  so there is nothing to preempt. The match runs on tokio's blocking pool; if the request timeout
  abandons it, it still finishes on its own.

## 8. Validation

- `pattern` ≤ 512, `text` ≤ 1024, `replace` ≤ 1024, counted in **UTF-16 code units** — the unit
  `String.length` uses on .NET, Node.js, Java and in the browser that enforces the same limits.
  `options` defaults to `0` and accepts any `int32`.
- The body is parsed by hand rather than with axum's `Json<T>` extractor, so every problem —
  unreadable JSON, a field of the wrong type, a field over its limit — produces an HTTP 400 RFC 9457
  `ProblemDetails` body with `errors: { field: string[] }`.
- Independently of field-level validation, a middleware rejects any raw body over 8192 bytes with
  HTTP 413 `application/problem+json`, before parsing. It checks `Content-Length` and also bounds
  the actual read, so a chunked body is caught too — an oversized body is always 413, never 400.

## 9. CORS Configuration

Applied as the outermost middleware, so 400 and 413 responses carry CORS headers too:

| Environment | Allowed origins |
|---|---|
| Always | `https://regextester.github.io`, plus any origin(s) listed in `ALLOW_CORS` (comma-separated) |
| `ENVIRONMENT` != `production` (default) | Additionally reflects `http(s)://localhost[:port]` origins |
| `ENVIRONMENT=production` | Only the allow-list above — no localhost reflection |

No environment ever emits a wildcard `Access-Control-Allow-Origin: *`, per
`docs/design/api-contract.md` §4. `OPTIONS` requests are answered `200` by the middleware itself.

## 10. OpenAPI Documentation

This is the one backend that does not generate its document: it serves the canonical contract
itself, converted to JSON by `build.rs` and embedded in the binary, so the served document cannot
drift from the contract. The flip side is that editing
[regex-tester-api.v1.yaml](../open-api/regex-tester-api.v1.yaml) changes what api-rust serves, which
is why `deploy-api-rust.yml` also triggers on that file and why
[api-rust.v1.json](../open-api/api-rust.v1.json) must be regenerated after a contract edit.

## 11. Configuration (environment variables)

| Variable | Default | Description |
|---|---|---|
| `PORT` | 5400 | HTTP listen port; binds `0.0.0.0` |
| `ENVIRONMENT` | `development` | `production` restricts CORS to the allow-list only (see §9); **must be set as an App Service app setting during provisioning — no deploy workflow sets it** |
| `ALLOW_CORS` | *(empty)* | Comma-separated extra allowed CORS origins |
| `COSMOS_ENDPOINT` | *(empty)* | Cosmos account URI; enables telemetry when set, empty disables it. Must be `https://`. Authenticated with Entra ID — the managed identity endpoint in App Service, the Azure CLI locally — not a key |
| `COSMOS_DATABASE` | `regex-tester-db` | Telemetry database name |
| `COSMOS_CONTAINER` | `telemetry` | Telemetry container name |
| `IDENTITY_ENDPOINT`, `IDENTITY_HEADER` | *(injected by App Service)* | Managed identity token endpoint; when absent, `az account get-access-token` is used |

## 12. Key Differences from the other backends

| Aspect | api-dotnet | api-nodejs | api-python | api-java | api-rust |
|---|---|---|---|---|---|
| Runtime | .NET 10.0 | Node.js 22+ | Python >= 3.11 | Java 21 | Rust (edition 2024, MSRV 1.89) |
| Port | 5000/5001 | 5100 | 5200 | 5300 | 5400 |
| Regex engine | `System.Text.RegularExpressions` | JavaScript `RegExp` | stdlib `re` | `java.util.regex` | `regex` crate (finite automata, linear time) |
| `features.captures` | `"multi"` | `"single"` | `"single"` | `"single"` | `"single"` — `regex::Captures` only keeps the last capture per group |
| Look-around, backreferences | Supported | Supported | Supported | Supported | **Not supported** — compile error, returned with HTTP 200 |
| `index`/`length` unit | UTF-16 code units | UTF-16 code units | Code points | UTF-16 code units | UTF-16 code units, converted from UTF-8 byte offsets |
| Replace template | Native .NET | Native JS | Converted to `re.sub` syntax | Converted to Java syntax | Native crate syntax; a missing group expands to `""` |
| Regex timeout enforcement | Native `Regex` timeout | Between-match deadline check | Between-match deadline check | Deadline-checking `CharSequence` — preempts mid-match | Between-match deadline check; linear-time search leaves nothing to preempt |
| Telemetry | Azure Cosmos DB | Azure Cosmos DB (REST) | Azure Cosmos DB | Azure Cosmos DB | Azure Cosmos DB — REST API with Entra ID like api-nodejs, standardized 12-field document, `/timestamp` partition key, fire-and-forget on a spawned tokio task |
| OpenAPI generation | Built-in ASP.NET OpenApi | Custom JSDoc parser | Built-in FastAPI/Pydantic generation | javalin-openapi, at compile time | None — the canonical document, embedded at build time |
| Named group syntax | `(?<name>...)` native | `(?<name>...)` native | Translated to `(?P<name>...)` | `(?<name>...)` native, names `[a-zA-Z][a-zA-Z0-9]*` | `(?<name>...)` and `(?P<name>...)` native; names may also use `_`, `.`, `[`, `]` |
| Unicode/Ascii flags | Neither | `Unicode` | `Ascii` only | `Unicode` only | `Ascii` only |
| Engine-only bits | — | — | — | `UnixLines`, `Literal`, `UnicodeCase`, `CanonicalEquivalence` | `SwapGreed`, `Crlf`, `Octal` |

The full cross-engine matrix, including how each engine treats the Rust-only bits, is in
[api-contract.md](api-contract.md) §7.

## 13. Deployment

- **Platform**: Azure App Service (Linux). App Service has no Rust stack, so the app runs as a
  static `x86_64-unknown-linux-musl` executable on the `NODE|22-lts` stack — any Linux built-in
  stack would do; Node is used because App Service reliably injects `PORT` there.
- **App**: `regex-tester-api-rust` — **not provisioned yet**. `ui-vuejs/.env.production` uses the
  placeholder `https://regex-tester-api-rust.azurewebsites.net` until the real hostname is known.
- **Port**: 5400 (dev). App Service injects `PORT`.
- **Startup command**: `chmod +x /home/site/wwwroot/api-rust && /home/site/wwwroot/api-rust`, set by
  the deploy workflow — zip deploy drops the executable bit.
- **Required app settings**: `ENVIRONMENT=production` (the code default of `development` is intended
  for local runs only) and `SCM_DO_BUILD_DURING_DEPLOYMENT=false`. No workflow sets them.
- **Deployment package**: the single binary, built with `cargo build --release --locked --target
  x86_64-unknown-linux-musl` and uploaded from a `deploy` folder via `azure/webapps-deploy@v3` by
  `.github/workflows/deploy-api-rust.yml`, gated on the contract suite.

See [DEPLOYMENT.md](../../DEPLOYMENT.md) for provisioning, app settings and verification.

## 14. Design decisions

The full rationale, with rejected alternatives, is in
[docs/plan/2026-12-04-add-rust-backend.md](../plan/2026-12-04-add-rust-backend.md). In short:

- **axum on tokio, no Azure SDK.** axum's middleware maps one-to-one onto the other backends' (CORS,
  body limit, request timeout). Telemetry copies api-nodejs's REST design, since the Rust Azure SDK
  crates are pre-1.0.
- **Report the engine faithfully.** Unsupported syntax and the `Ascii` strictness surface as the
  crate's own errors; nothing is emulated or rewritten.
- **UTF-16 offsets.** Converting from bytes makes highlighting correct in the browser and matches
  three of the four other engines.
- **Three new contract bits** (`SwapGreed`, `Crlf`, `Octal`), following the Java-flags precedent:
  additive, so `contractVersion` stays `"1.0"`.
- **Serve the canonical contract verbatim** instead of generating a second description of it.
- **Static musl binary** on a built-in Linux stack, because a container deployment would need a
  registry and new secrets.
