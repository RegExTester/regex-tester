# Plan — add a Rust backend (`api-rust`)

| | |
|---|---|
| **Date** | 2026-12-04 |
| **Status** | Done |
| **Goal** | Add a fifth engine, `api-rust`, so users can test patterns against Rust's `regex` crate, without changing the behaviour of the four existing backends. |
| **Tasks** | TASK-32 … TASK-37 |

## 1. Context

The v1 contract is engine-agnostic and contract §6 describes adding a backend as a drop-in
exercise; `api-java` was the last engine added that way
([2026-07-25-add-java-backend.md](2026-07-25-add-java-backend.md)). Rust is named in the contract
itself as the example "future engine".

Rust's standard regex library is the [`regex`](https://docs.rs/regex) crate. It differs from the
other four engines in ways that matter for this contract:

| Question | Answer for `regex` 1.13 |
|---|---|
| Algorithm | Finite automata (lazy DFA / PikeVM / one-pass / backtracker only for small inputs where it is bounded). **Linear-time search is guaranteed**; there is no catastrophic backtracking. |
| Look-around, backreferences | **Not supported** — rejected at compile time with an explanatory error. This is the defining trait of the engine, not a gap to paper over. |
| Named groups | `(?<name>…)` and `(?P<name>…)`, both native. Names allow letters, digits, `_`, `.`, `[`, `]`. |
| Multiple captures per group | No — `Captures` keeps the last one, so `features.captures` is `single`. |
| Native timeout | None, and none is needed for correctness: search is linear in the input. A deadline is still checked between matches so the 15 s contract limit holds. |
| Offsets | UTF-8 byte offsets on a `&str`. |
| Replace templates | `$1`, `${1}`, `$name`, `${name}`, `$$`. `$1a` names a group called `1a`. A missing group expands to the empty string. |
| Unicode | **On by default**; `(?-u)` / `RegexBuilder::unicode(false)` opts out. |

## 2. Decisions

### D1 — axum 0.8 on tokio, `regex` 1.13, no Azure SDK

axum is the de-facto standard Rust HTTP framework and composes with plain `tower` middleware, which
maps one-to-one onto the middleware the other backends already have (CORS, body limit, request
timeout). Telemetry follows api-nodejs rather than api-dotnet/api-python/api-java: Cosmos REST over
`reqwest` with an Entra token from the App Service managed identity endpoint, and the Azure CLI as
the local-development fallback. The Rust Azure SDK crates are still pre-1.0, and api-nodejs proved
the REST path in production.

`reqwest` is built with `rustls-no-provider` plus `rustls`'s `ring` provider. The default `rustls`
feature pulls in `aws-lc-sys`, which needs CMake/NASM and complicates the static musl build (D7).

### D2 — Port 5400, engine key `RUST`

The next free port after api-java's 5300. `ENGINE_KEY` is one constant in
`src/services/capabilities.rs`, reused by telemetry.

### D3 — Flag mapping

| Value | Name | Rust | Notes |
|---|---|---|---|
| 1 | IgnoreCase | `case_insensitive` (`i`) | Unicode folding unless Ascii is set |
| 2 | Multiline | `multi_line` (`m`) | |
| 16 | Singleline | `dot_matches_new_line` (`s`) | |
| 32 | IgnorePatternWhitespace | `ignore_whitespace` (`x`) | |
| 131072 | Ascii | `unicode(false)` (`-u`) | Python-shaped: Unicode is the default, ASCII the opt-out |
| 32768 | ShowCaptures | custom, stripped | |
| 4194304 | **SwapGreed** (new) | `swap_greed` (`U`) | |
| 8388608 | **Crlf** (new) | `crlf` (`R`) | |
| 16777216 | **Octal** (new) | `octal` | |
| every other bit | — | ignored, `supported: false` | `Unicode`, `UnicodeCase`, `UnixLines`, `NonBacktracking`, `Compiled` are already Rust's default behaviour |

`defaultOptions` is `3` (IgnoreCase | Multiline), as on Python and Java.

**Ascii keeps the crate's native strictness.** With Unicode off, a pattern that could match
invalid UTF-8 (`.`, `[^a]`, `\xFF`) is rejected by `regex::Regex` with "pattern can match invalid
UTF-8". Switching to `regex::bytes::Regex` would accept it, but could then report matches that
split a multi-byte character, which have no meaningful character index. Reporting the native error
is faithful to what a Rust program would see. **Rejected:** silently rewriting `.` to an
ASCII-only class.

### D4 — Three new contract bits

Three `RegexBuilder` switches have no bit: `swap_greed`, `crlf` and `octal`. Following the
[Java-flags precedent](2026-07-25-java-pattern-flags.md), they take the next free powers of two
(`1<<22`, `1<<23`, `1<<24`) and are added to **every** engine's registry, as `supported: false` on
the other four, with a description of why each is ignored there. The change is purely additive:
no existing bit moves, `defaultOptions` is unchanged everywhere, and `contractVersion` stays `"1.0"`
exactly as it did when the four Java bits were added.

`size_limit`, `dfa_size_limit`, `nest_limit` and `line_terminator(u8)` are deliberately left
without a bit: they are numeric resource limits or take a byte value, not behaviour switches a user
toggles.

### D5 — Index and length in UTF-16 code units

The crate reports byte offsets. `index`/`length` are converted to UTF-16 code units, the unit of
`String.length` in the browser that highlights the matches, and the unit .NET, Node.js and Java
already report. Field-length validation (512/1024/1024) counts the same unit. (api-python reports
code points; that pre-existing divergence is documented, not changed.)

### D6 — Timeouts

- **15 s regex deadline:** checked between matches, like api-nodejs and api-python. Linear-time
  search bounds a single match, so there is no Java-style mid-match preemption to build.
- **5 s request timeout:** a `tokio::time::timeout` middleware around the handler returns HTTP 200
  with an `error` body. Matching runs on `spawn_blocking`; an abandoned blocking task cannot be
  killed but always finishes on its own, for the same linearity reason.
- **413:** a middleware checks `Content-Length` and bounds the actual read with
  `http_body_util::Limited`, so chunked bodies are caught too, before any parsing.

### D7 — Deployment: static musl binary on a Linux built-in stack

App Service has no Rust runtime stack, and a container deployment would need a registry and new
secrets (forbidden). The deploy workflow builds a fully static `x86_64-unknown-linux-musl`
binary and zip-deploys that single file to a Linux App Service (runtime stack `NODE|22-lts`, which
reliably injects `PORT`) with the startup command
`chmod +x /home/site/wwwroot/api-rust && /home/site/wwwroot/api-rust`. A static binary has no glibc
dependency, so it runs on whatever Debian release that image uses.

### D8 — Serve the canonical OpenAPI document verbatim

`build.rs` converts `docs/open-api/regex-tester-api.v1.yaml` to JSON at compile time and the binary
serves it at `/openapi/v1.json`. The contract allows "this document (or an identical copy)", and an
embedded copy cannot drift. `/scalar/v1` is a static page that loads Scalar from a CDN.

## 3. Breaking-change assessment

None for clients or for the other engines. Every existing backend gains three registry entries
(`supported: false`), which the frontend renders as hidden options and every engine already ignores.
The conformance suite gains four tests, all of which pass on all five engines.

## 4. Task breakdown

| Task | Scope |
|---|---|
| TASK-32 | New backend `api-rust` |
| TASK-33 | Contract + existing backends: the three new bits, their conformance tests |
| TASK-34 | Frontend: register the Rust engine |
| TASK-35 | CI/CD: deploy workflow + contract-test matrix |
| TASK-36 | Documentation and OpenAPI snapshot |
| TASK-37 | Fix the api-dotnet `Microsoft.OpenApi` pin that broke `dotnet build` |
