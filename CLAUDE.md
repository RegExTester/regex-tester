# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Overview

RegEx Tester is a mono-repo containing one frontend SPA and five backend APIs that provide real-time regex testing with match highlighting, group/capture extraction, and URL-based sharing via Base64Url encoding.

### Projects

| Project | Tech Stack | Directory |
|---------|-----------|-----------|
| **api-dotnet** | .NET 10.0 Web API | `api-dotnet/` |
| **api-nodejs** | Node.js 22+ / Express 5 | `api-nodejs/` |
| **api-python** | Python 3.13 / FastAPI | `api-python/` |
| **api-java** | Java 21 / Javalin 6.7 | `api-java/` |
| **api-rust** | Rust (edition 2024) / axum 0.8 / `regex` 1.13 | `api-rust/` |
| **ui-vuejs** | Vue 3 / Vite 6 SPA | `ui-vuejs/` |

The Vue.js frontend supports switching between all five backends at runtime via an engine dropdown, driven by each backend's `GET /api/capabilities` response.

See [README.md](README.md) for a quick start, [ARCHITECTURE.md](ARCHITECTURE.md) for the system-level
design (diagrams, cross-cutting concerns, engine divergences), and [DEPLOYMENT.md](DEPLOYMENT.md) for
the Azure/GitHub Pages deployment runbook.

## Commands

### api-dotnet

```bash
dotnet build                   # Build the project
dotnet run                     # Dev server at http://localhost:5000 / https://localhost:5001
dotnet publish -c Release      # Production publish
```

### api-nodejs

```bash
npm install                    # Install dependencies
npm start                      # Server at http://localhost:5100
npm run dev                    # Dev server with --watch
```

### api-python

```bash
pip install -r requirements.txt   # Install dependencies
python -m uvicorn src.main:app --port 5200        # Server at http://localhost:5200
python -m uvicorn src.main:app --reload --port 5200  # Dev server with reload
```

### api-java

```bash
mvn package -DskipTests        # Build; produces target/app.jar
java -jar target/app.jar       # Server at http://localhost:5300 (also the dev server)
```

### api-rust

```bash
cargo build --release          # Build; produces target/release/api-rust (api-rust.exe on Windows)
cargo run --release            # Server at http://localhost:5400 (also the dev server)
cargo test                     # Unit tests (option registry, flag effects, offsets, CORS rule)
```

### ui-vuejs

```bash
npm start                      # Vite dev server at http://localhost:4000
npm run dev                    # Alias for npm start
npm run build                  # Production build to dist/
npm run build-prod             # Optimized production build
npm run preview                # Preview production build
```

## Architecture

### API Contract (shared by all five backends)

Every backend implements the same canonical v1 contract, so any frontend can talk to any engine
without engine-specific branching. The source of truth is
[docs/design/api-contract.md](docs/design/api-contract.md) (narrative spec) and
[docs/open-api/regex-tester-api.v1.yaml](docs/open-api/regex-tester-api.v1.yaml) (canonical
OpenAPI 3.1.1 document).

**POST /api/regex** — Run a regex and return all matches.

- Request: `{ pattern, text, replace?, options }` (pattern ≤512, text/replace ≤1024 chars, options = bitwise flags)
- Response: `{ error, replace, matches[] }` where each match has `{ name, index, length, value, groups[], captures[] }`
- All fields are always emitted (no null-omission); `matches` is `[]` (never `null`), including on error
- Regex errors and the 15-second regex timeout return in the `error` field (HTTP 200), not as HTTP error codes
- The 5-second HTTP request timeout also returns HTTP 200 with an `error`-populated body — never HTTP 408
- `ShowCaptures` flag (32768) enables capture arrays; stripped before regex execution
- Unsupported option bits are ignored silently, never rejected, so a single bitmask stays portable across engines
- An over-length field returns HTTP 400 with an RFC 9457 `ProblemDetails` body (`errors: { field: string[] }`)
- A raw request body larger than `maxRequestBodyBytes` (8192 bytes) returns **HTTP 413** with an RFC 9457
  `ProblemDetails` JSON body — checked before the body is parsed or any field's `maxLength` is validated
- An empty or `null` `pattern` returns `{ "error": null, "replace": null, "matches": [] }`

**GET /api/capabilities** — Reports engine identity, `runtime` (`os`, `framework`), limits, features, and
the full option flag registry (cached 24h) so the frontend can render option checkboxes dynamically
instead of hard-coding a list per engine. See [docs/design/api-contract.md](docs/design/api-contract.md)
for the full response shape. The frontend issues this call with **no client timeout** (it is the
warm-up call for a cold App Service instance) and applies a 15 s timeout to every other API call.

**GET /** — 302 redirect to `https://regextester.github.io/`.

**CORS** — No backend ever returns `Access-Control-Allow-Origin: *`. Each allows
`https://regextester.github.io` plus a configurable allow-list, and additionally reflects
`http(s)://localhost[:port]` origins only in development.

### Request Flow

1. User types in the frontend — inputs are debounced (800ms)
2. Pattern and text are Base64Url-encoded for the shareable URL, then POSTed to `POST /api/regex`
3. Backend runs the regex match with a 15-second timeout, extracts groups/captures
4. Results are returned and rendered with match highlighting; the URL is updated for shareability

### api-dotnet Key Files

- `Controllers/RegexController.cs` — POST endpoint, model validation
- `Controllers/CapabilitiesController.cs` — GET /api/capabilities
- `Services/RegExProcessor.cs` — core regex logic with 15s timeout
- `Services/TelemetryService.cs` — optional Cosmos DB usage logging
- `Models/RegExTesterOptions.cs` — flags enum + the shared option registry mapping `RegexOptions` + `ShowCaptures`
- `Startup.cs` — CORS, DI, 5s request timeout (200 response, not 408), 413 body-too-large handling, OpenAPI (Scalar UI at `/scalar/v1`)

### api-nodejs Key Files

- `src/index.js` — Express app, CORS, routes, Swagger UI at `/scalar/v1`
- `src/controllers/regexController.js` — POST endpoint with validation
- `src/services/regexProcessor.js` — JS regex engine, flag mapping, 15s timeout, always applies `g`/`d` internally
- `src/services/capabilities.js` — GET /api/capabilities option registry and limits
- `src/middleware/requestTimeout.js` — 5s HTTP timeout
- `src/openapi.js` — auto-generates OpenAPI spec from `@openapi` JSDoc annotations
- `src/schemas.js` — OpenAPI component schemas via JSDoc

### api-python Key Files

- `src/main.py` — FastAPI app, CORS, middleware, exception handlers, uvicorn entry point
- `src/routers/regex.py` — POST /api/regex
- `src/routers/home.py` — GET /, GET /api/capabilities
- `src/services/regex_processor.py` — stdlib `re` engine, 15s deadline
- `src/services/capabilities.py` — GET /api/capabilities option registry and limits
- `src/options.py` — bitmask -> `re` flag mapping and the shared option registry
- `src/middleware/request_timeout.py` — 5s HTTP timeout
- `src/middleware/max_body_size.py` — enforces `maxRequestBodyBytes` (8192) -> HTTP 413

### api-java Key Files

- `src/main/java/io/github/regextester/api/App.java` — entry point: routes, CORS (`before` handler, never `*`), explicit length validation, 5s timeout via `Future.get` (200 response, not 408), 413 mapping, OpenAPI/Swagger at `/openapi/v1.json` + `/scalar/v1`, telemetry lifecycle
- `src/main/java/io/github/regextester/api/service/RegexProcessor.java` — `java.util.regex` engine, 15s deadline
- `src/main/java/io/github/regextester/api/service/TimeLimitedCharSequence.java` — deadline-checking `CharSequence` that preempts a runaway match mid-scan
- `src/main/java/io/github/regextester/api/service/CapabilitiesService.java` — GET /api/capabilities option registry and limits
- `src/main/java/io/github/regextester/api/options/RegexOptions.java` — bitmask -> `Pattern` flag mapping and the shared option registry
- `src/main/resources/simplelogger.properties` — routes slf4j-simple to stdout (it defaults to stderr, which App Service reads as errors)
- `pom.xml` — `<finalName>app</finalName>` so App Service's default `java -jar app.jar` works unchanged

There is no DI container: every HTTP concern lives in `App`, and the services are plain objects.
Javalin enforces the 8192-byte body limit *during* the body read, so the `bodyAsClass` catch must
rethrow `HttpResponseException` or a 413 silently becomes a 400.

### api-rust Key Files

- `src/main.rs` — entry point: stdout tracing, `ring` TLS provider install, bounded telemetry init, CORS layer, listener on `0.0.0.0:$PORT` (default 5400), graceful shutdown; owns the contract limit constants (`MAX_REQUEST_BODY_BYTES`, `PATTERN_MAX_LENGTH`, `TEXT_MAX_LENGTH`, `REPLACE_MAX_LENGTH`, `REQUEST_TIMEOUT`)
- `src/routes/mod.rs` — router + `AppState`; `src/routes/home.rs` — GET /, GET /api/capabilities, GET /openapi/v1.json, GET /scalar/v1; `src/routes/regex.rs` — POST /api/regex (hand-parsed JSON so a wrongly typed field is a 400 ProblemDetails, UTF-16 length validation, matching on `spawn_blocking`)
- `src/middleware/cors.rs` — never `*`; localhost reflected unless `ENVIRONMENT=production`
- `src/middleware/max_body_size.rs` — `Content-Length` check plus a bounded read (`http_body_util::Limited`) -> HTTP 413 before parsing, chunked bodies included
- `src/middleware/request_timeout.rs` — 5s `tokio::time::timeout` (200 response, not 408)
- `src/services/regex_processor.rs` — `regex` crate engine, 15s deadline, UTF-8 byte -> UTF-16 offset conversion
- `src/services/capabilities.rs` — GET /api/capabilities document and the single `ENGINE_KEY` constant
- `src/services/telemetry.rs` — Cosmos REST API with Entra ID (managed identity endpoint, Azure CLI locally); no SDK, no key
- `src/options.rs` — bitmask -> `RegexBuilder` settings (`build_regex`) and the shared option registry
- `src/problem.rs` — RFC 9457 bodies for 400 and 413
- `build.rs` — embeds the canonical `docs/open-api/regex-tester-api.v1.yaml` (as JSON) and the `rustc`/`regex` versions reported in `runtime.framework`

There is no DI container. `/openapi/v1.json` is the canonical contract served byte-for-byte, so
editing the canonical YAML changes what api-rust serves on its next build.

### ui-vuejs Key Files

- `src/components/RegexTester.vue` — main component with engine switching and capability-driven options
- `src/config.js` — registers all five engines; `src/config.dotnet.js` / `config.nodejs.js` / `config.python.js` / `config.java.js` / `config.rust.js` hold per-engine bundled fallback config
- `src/utils/encodeUriHelper.js` — Base64Url encode/decode (RFC7515)
- `.env` / `.env.production` — API base URLs for .NET (port 5000), Node.js (port 5100), Python (port 5200), Java (port 5300), and Rust (port 5400)

### Regex Options (bitwise flags)

128 is permanently reserved (historically .NET's internal `RegexOptions.Debug` bit) and MUST NOT
be allocated to any future flag.

| Flag | Value | .NET | Node.js | Python | Java | Rust |
|------|-------|------|---------|--------|------|------|
| IgnoreCase | 1 | `RegexOptions.IgnoreCase` | `i` flag | `re.IGNORECASE` | `CASE_INSENSITIVE` | `case_insensitive` |
| Multiline | 2 | `RegexOptions.Multiline` | `m` flag | `re.MULTILINE` | `MULTILINE` | `multi_line` |
| ExplicitCapture | 4 | `RegexOptions.ExplicitCapture` | no-op | no-op | no-op | no-op |
| Compiled | 8 | `RegexOptions.Compiled` | no-op | no-op | no-op | no-op (always compiled to automata) |
| Singleline | 16 | `RegexOptions.Singleline` | `s` flag | `re.DOTALL` | `DOTALL` | `dot_matches_new_line` |
| IgnorePatternWhitespace | 32 | `RegexOptions.IgnorePatternWhitespace` | strip whitespace/comments | `re.VERBOSE` | `COMMENTS` | `ignore_whitespace` |
| RightToLeft | 64 | `RegexOptions.RightToLeft` | no-op | no-op | no-op | no-op |
| *(128 reserved)* | 128 | — | — | — | — | — |
| ECMAScript | 256 | `RegexOptions.ECMAScript` | no-op (default) | no-op | no-op | no-op |
| CultureInvariant | 512 | `RegexOptions.CultureInvariant` | no-op | no-op | no-op | no-op |
| NonBacktracking | 1024 | `RegexOptions.NonBacktracking` | no-op | no-op | no-op | no-op (never backtracks anyway) |
| HasIndices | 2048 | no-op | `d` flag (always applied internally; display-only) | no-op | no-op | no-op |
| Global | 4096 | no-op | `g` flag (always applied internally; display-only) | no-op | no-op | no-op |
| Unicode | 8192 | no-op | `u` flag | no-op | `UNICODE_CHARACTER_CLASS` | no-op (Unicode is the default) |
| UnicodeSets | 16384 | no-op | `v` flag | no-op | no-op | no-op |
| ShowCaptures | 32768 | custom (stripped before execution) | custom (stripped before execution) | custom (stripped before execution) | custom (stripped before execution) | custom (stripped before execution) |
| Sticky | 65536 | no-op | `y` flag | no-op | no-op | no-op |
| Ascii | 131072 | no-op | no-op | `re.ASCII` | no-op | `unicode(false)` |
| UnixLines | 262144 | no-op | no-op | no-op | `UNIX_LINES` | no-op |
| Literal | 524288 | no-op | no-op | no-op | `LITERAL` | no-op |
| UnicodeCase | 1048576 | no-op | no-op | no-op | `UNICODE_CASE` | no-op |
| CanonicalEquivalence | 2097152 | no-op | no-op | no-op | `CANON_EQ` | no-op |
| SwapGreed | 4194304 | no-op | no-op | no-op | no-op | `swap_greed` |
| Crlf | 8388608 | no-op | no-op | no-op | no-op | `crlf` |
| Octal | 16777216 | no-op | no-op | no-op | no-op | `octal` |

api-nodejs always applies the `g` and `d` flags internally regardless of the `Global`/`HasIndices`
bits, so it returns every match and full index data unconditionally; those two bits remain in the
capability list purely for display purposes.

api-java supports `Unicode` but not `Ascii` — the inverse of api-python. Java's `Pattern` is
ASCII-oriented by default and opts *in* to Unicode character classes, whereas Python's `re` is
Unicode by default and opts *out*. api-rust has the Python shape: the `regex` crate is Unicode by
default and `Ascii` maps to `unicode(false)` — and, exactly as `regex::Regex` does, it then rejects a
pattern that could match invalid UTF-8 (`.`, `[^a]`, `\xFF`) with "pattern can match invalid
UTF-8". Java also restricts named-group names to `[a-zA-Z][a-zA-Z0-9]*`, so `(?<my_group>x)`
compiles on the other four engines but is a pattern error on Java (returned as a normal `error`
string with HTTP 200).

The bits 262144–2097152 are Java-only: `java.util.regex.Pattern` is the only one of the five
engines offering them. Note that `UnicodeCase` (1048576) overlaps `Unicode` (8192) — Java's
`UNICODE_CHARACTER_CLASS` implies `UNICODE_CASE`, so the separate bit exists only to request
Unicode case folding *without* making `\w`, `\d`, `\s` and `\b` Unicode-aware.

The top three bits (4194304–16777216) are Rust-only `RegexBuilder` switches, added with api-rust as
an additive change (`contractVersion` stays `"1.0"`). `SwapGreed` swaps greedy and lazy quantifiers;
`Crlf` makes `^`/`$` (with `Multiline`) treat `\r`, `\n` and `\r\n` as line terminators and keeps
`.` off both `\r` and `\n`; `Octal` allows `\141`-style escapes (off by default so `\1` stays a
"backreferences are not supported" error). Java already handles `\r\n`, and .NET, Node.js and Python
already accept `\141`, so there they are no-ops. On api-rust the capability `flag` is the
`RegexBuilder` method name.

api-rust also diverges in ways no bit controls: the crate has **no look-around and no
backreferences** (compile errors, returned with HTTP 200), it guarantees linear-time search, its
replace templates are native (`$1a` is a group named `1a`; write `${1}a`; a missing group expands
to `""`), and its `index`/`length` are converted from UTF-8 bytes to UTF-16 code units — the same
unit as .NET, Node.js and Java (api-python reports code points).

Python's `re.LOCALE` and `re.DEBUG` are deliberately left unallocated — the former cannot be used
with `str` patterns at all, and the latter only writes to server stdout. So are Rust's numeric
`size_limit`/`dfa_size_limit`/`nest_limit` and the byte-valued `line_terminator`. See
[docs/design/api-contract.md](docs/design/api-contract.md) §7.

### Deployment

All five backends run in resource group `regex-tester`, region **West US 2**, each on its own `F1`
(Free) App Service plan so each gets its own daily CPU/memory quota:

- **api-dotnet**: Azure App Service, Windows plan `regex-tester-windows-dotnet` (`regex-tester-api-dotnet.azurewebsites.net`)
- **api-nodejs**: Azure App Service, Linux plan `regex-tester-linux-nodejs` (`regex-tester-api-nodejs.azurewebsites.net`)
- **api-python**: Azure App Service, Linux plan `regex-tester-linux-python` (`regex-tester-api-python.azurewebsites.net`)
- **api-java**: Azure App Service, Linux plan `regex-tester-linux-java` (`regex-tester-api-java.azurewebsites.net`)
- **api-rust**: Azure App Service, Linux plan `regex-tester-linux-rust` (`regex-tester-api-rust.azurewebsites.net`). App Service has no Rust stack, so CI builds a static `x86_64-unknown-linux-musl` binary and runs it on a Linux `NODE|24-lts` app with a startup command — see [DEPLOYMENT.md](DEPLOYMENT.md)
- **Frontend**: GitHub Pages (`https://regextester.github.io/`)
- **Budget guard**: a $1/month subscription budget emails at 50 % / 90 % and at 100 % stops all five web apps via the Automation runbook `Manage-RegexTesterApps` ([ops/budget-guard/Manage-RegexTesterApps.ps1](ops/budget-guard/Manage-RegexTesterApps.ps1); default starts the apps, `-Stop` stops them) — see [DEPLOYMENT.md](DEPLOYMENT.md) §11
- **Telemetry**: Azure Cosmos DB account `regex-tester-cosmos` (free tier, region West US 2; all five backends, optional — disabled when the endpoint setting is empty). Authenticated with Entra ID and a system-assigned managed identity; there is no account key or connection string anywhere. api-dotnet/api-python/api-java use `DefaultAzureCredential`; api-nodejs uses the managed identity endpoint + Cosmos REST API over `fetch` (no SDK in production — it was 95% of its installed files), and api-rust does the same over `reqwest`.

### Testing

- `tests/contract/` — a language-agnostic conformance suite (vitest + ajv), run against a single
  backend at a time via the `BASE_URL` environment variable, e.g.
  `BASE_URL=http://localhost:5200 npx vitest run`. It has 46 tests in 10 spec files and validates every
  `/api/regex` response against the canonical OpenAPI schema plus the behavioural MUST rules in
  [docs/design/api-contract.md](docs/design/api-contract.md). See
  [tests/contract/README.md](tests/contract/README.md).
- `.github/workflows/contract-tests.yml` runs this suite against all five backends in CI on every
  push/PR.

### Documentation

- OpenAPI specs: served at `/openapi/v1.json` and an explorer at `/scalar/v1` (all five backends; api-rust serves the canonical document verbatim with Scalar)
- Design docs: `docs/design/`
