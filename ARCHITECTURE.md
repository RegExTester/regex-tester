# Architecture

System-level view of RegEx Tester. For a single backend's internal structure, see its own
`ARCHITECTURE.md` ([api-dotnet](api-dotnet/ARCHITECTURE.md), [api-nodejs](api-nodejs/ARCHITECTURE.md),
[api-python](api-python/ARCHITECTURE.md), [api-java](api-java/ARCHITECTURE.md),
[api-rust](api-rust/ARCHITECTURE.md)). There is
deliberately **no** `ui-vuejs/ARCHITECTURE.md` —
the frontend has no meaningful internal "pipeline" to document beyond what's already covered here and
in [docs/design/ui-vuejs.md](docs/design/ui-vuejs.md); this file is its architecture document.

## Component overview

```mermaid
flowchart TD
    subgraph Pages["GitHub Pages (regextester.github.io)"]
        SPA["Browser SPA: ui-vuejs (Vue 3 + Vite)"]
    end

    subgraph Azure["Azure App Service"]
        Dotnet["api-dotnet: .NET 10 / ASP.NET Core"]
        Nodejs["api-nodejs: Node.js 22 / Express 5"]
        Python["api-python: Python 3.13 / FastAPI"]
        Java["api-java: Java 21 / Javalin 6.7"]
        Rust["api-rust: Rust / axum 0.8"]
    end

    Cosmos[("Azure Cosmos DB: regex-tester-db / telemetry")]

    SPA -->|"GET /api/capabilities, POST /api/regex"| Dotnet
    SPA -->|"GET /api/capabilities, POST /api/regex"| Nodejs
    SPA -->|"GET /api/capabilities, POST /api/regex"| Python
    SPA -->|"GET /api/capabilities, POST /api/regex"| Java
    SPA -->|"GET /api/capabilities, POST /api/regex"| Rust
    Dotnet -.->|"telemetry, fire-and-forget"| Cosmos
    Nodejs -.->|"telemetry, fire-and-forget"| Cosmos
    Python -.->|"telemetry, fire-and-forget"| Cosmos
    Java -.->|"telemetry, fire-and-forget"| Cosmos
    Rust -.->|"telemetry, fire-and-forget"| Cosmos
```

The SPA talks to exactly one backend at a time, selected via an engine dropdown; all five
backends are otherwise equivalent from the frontend's point of view because they all implement the
same contract (see below).

## Request flow: one regex evaluation

```mermaid
sequenceDiagram
    participant U as User
    participant B as Browser (ui-vuejs)
    participant A as Selected backend API

    U->>B: Types pattern / text / options
    B->>B: Debounce 800 ms
    B->>B: Base64Url-encode pattern+text, update shareable URL
    B->>A: POST /api/regex { pattern, text, replace, options }
    activate A
    Note over A: 5 s HTTP request timeout races the handler
    A->>A: Compile pattern, run match with a 15 s regex timeout
    alt match completes in time
        A-->>B: 200 { error: null, replace, matches: [...] }
    else regex error or 15 s regex timeout
        A-->>B: 200 { error: "message", replace: null, matches: [] }
    else 5 s request timeout elapses first
        A-->>B: 200 { error: "...timed out...", replace: null, matches: [] }
    end
    deactivate A
    B->>B: Render highlighted matches, groups, captures
```

Every outcome — success, a bad pattern, the 15 s regex timeout, or the 5 s request timeout — is an
HTTP 200 with the result carried in the `error` field. The client never has to special-case an HTTP
error status for a regex-level failure.

The browser applies its own 15 s budget to `POST /api/regex` — comfortably outside the backend's 5 s
request timeout, so it only fires when the transport is stuck. `GET /api/capabilities` is issued
**without** a client timeout: it is the warm-up call, and a cold App Service instance can take longer
to answer than any fixed budget, so aborting it would cancel the request that is waking the backend
up. See [docs/design/ui-vuejs.md](docs/design/ui-vuejs.md) for the full policy.

## Contract-first design

All five backends implement one canonical OpenAPI 3.1.1 document,
[docs/open-api/regex-tester-api.v1.yaml](docs/open-api/regex-tester-api.v1.yaml), described in
narrative form in [docs/design/api-contract.md](docs/design/api-contract.md). A single
language-agnostic conformance suite ([tests/contract/](tests/contract/), vitest + ajv) validates
every response against that schema plus the behavioural rules in the contract doc, run once per
backend via the `BASE_URL` environment variable. That suite is also the deployment gate: every
deploy workflow calls it as a reusable workflow and will not ship unless all five engines are green
for the commit being deployed (see [DEPLOYMENT.md](DEPLOYMENT.md#7-ci)). A new backend is
contract-compliant the moment this suite passes unmodified against it; no frontend change is
required beyond registering the engine. `api-java` and then `api-rust` were added exactly that way.
See
[docs/design/api-contract.md#6-adding-a-new-backend--checklist](docs/design/api-contract.md#6-adding-a-new-backend--checklist)
for the exact checklist.

## Runtime capability discovery

The frontend does not hard-code which options each engine supports. On every engine switch it
calls `GET /api/capabilities`, which reports `engineKey`, `engineName`, `contractVersion`,
`runtime` (`os`, `framework`), `limits`, `features`, and the full `options[]` registry (each entry
flagged `supported: true/false` for that engine). The UI renders checkboxes only for options the
selected engine actually supports, caches the response, and falls back to a bundled per-engine
config (`ui-vuejs/src/config.dotnet.js` / `config.nodejs.js` / `config.python.js` /
`config.java.js` / `config.rust.js`) if the capability call fails. Because option bits are a single shared bitmask,
bits the current engine doesn't expose are still preserved and re-sent if the user switches back —
switching engines never silently drops a URL's options.

## Cross-cutting concerns

### CORS

No backend ever returns a wildcard `Access-Control-Allow-Origin`. Each allows
`https://regextester.github.io` plus a configurable allow-list (`AllowCors` / `ALLOW_CORS`), and
additionally reflects `http(s)://localhost[:port]` origins only outside production.

### Timeouts

Two independent timeouts, enforced differently per engine (details in each backend's
`ARCHITECTURE.md` §5):

- **15 s regex timeout** — bounds the match/replace itself. Native in .NET
  (`RegexMatchTimeoutException`); a manual deadline check between matches in Node.js and Python,
  since neither `RegExp` nor `re` has a built-in timeout; and a deadline-checking `CharSequence` in
  Java, which — uniquely among the four non-native implementations — can also preempt a single
  catastrophically backtracking match rather than only the gap between matches. Rust also checks
  its deadline between matches, but needs nothing more: the `regex` crate guarantees linear-time
  search, so a single match cannot run away in the first place.
- **5 s HTTP request timeout** — bounds the whole request. All five return **HTTP 200** with
  `{ error: "...timed out...", replace: null, matches: [] }`, never HTTP 408.

### Request body limit and HTTP 413

Every backend caps the raw request body at **8192 bytes**, checked before the body is parsed and
before any field's `maxLength`/`StringLength` is validated. Exceeding it returns HTTP 413 with an
RFC 9457 `ProblemDetails` body. A field that parses but exceeds its own length limit (pattern ≤512,
text/replace ≤1024) returns HTTP 400 with a `ProblemDetails` body and `errors: { field: string[] }`
instead.

### Error semantics

Regex compilation errors and both timeouts are **not** HTTP error codes — they are HTTP 200 with
the `error` field populated and `matches: []`. Only oversized bodies (413) and over-length /
malformed fields (400) are real HTTP error statuses.

### Telemetry

All five backends write an identical 12-field document (`id`, `engineKey`, `timestamp`, `host`,
`userAgent`, `pattern`, `text`, `replace`, `options`, `durationMs`, `matchCount`, `error`) to one
shared Cosmos DB container, `regex-tester-db`/`telemetry`, partitioned on `/timestamp`. Writes are
fire-and-forget on every engine: a Cosmos outage can never affect the response already sent, and an
empty endpoint setting disables telemetry silently without preventing startup. No client IP is
collected. `engineKey` is a plain field on the document, so per-engine queries are cross-partition —
an intentional trade so the partition key stays unchanged and no container ever needs recreating.
See [DEPLOYMENT.md](DEPLOYMENT.md).

**Authentication is Entra ID, never an account key.** Each web app has a system-assigned managed
identity holding the Cosmos DB Built-in Data Contributor data-plane role. api-dotnet, api-python and
api-java build their client with `DefaultAzureCredential`; api-nodejs calls the App Service managed
identity endpoint and the Cosmos REST API directly with `fetch`, because the two `@azure/*` packages
were 95% of its installed files and App Service re-extracts `node_modules` on every cold start (see
[api-nodejs/ARCHITECTURE.md](api-nodejs/ARCHITECTURE.md) §7). api-rust copies that REST design with
`reqwest`, since the Rust Azure SDK crates are still pre-1.0 (see
[api-rust/ARCHITECTURE.md](api-rust/ARCHITECTURE.md) §7). Either way a developer's `az login`
session works locally. No secret exists in any app setting. A rotated account key silently disabled
telemetry for five weeks in 2026-07; removing the key removes that failure mode entirely.

That role deliberately grants no permission to create databases or containers, so **the backends
never create them** — they resolve a container handle and verify access with a single metadata read
at startup. The container is provisioned once, out of band.

**Initialization is the opposite of the writes: blocking, and bounded at 10 s.** Every engine
establishes its Cosmos client on the startup path, before it accepts requests, so the first request
after a restart is recorded rather than silently discarded — App Service recycles instances
routinely, so a warm-up window is continuous data loss, not an edge case. Each engine enforces the
bound itself (`Task.Wait` in .NET, `Promise.race` in Node.js, a joined thread in Python,
`Future.get` in Java, `tokio::time::timeout` in Rust) rather than trusting its SDK's cancellation or
timeout arguments, all of which
were measured overshooting a 10 s budget against a blackholed endpoint. On expiry the engine logs a
warning and starts anyway: telemetry is non-essential, and turning its outage into a failed start
would be strictly worse than the data loss it prevents.

## Known deliberate engine divergences

- **Captures**: `GET /api/capabilities` reports `features.captures = "multi"` for api-dotnet
  (`System.Text.RegularExpressions.Group.Captures` retains every capture of a repeated group) and
  `"single"` for api-nodejs, api-python, api-java and api-rust (`RegExp`/`re`/`Matcher`/
  `regex::Captures` only expose the last capture per group).
- **Always-on flags**: api-nodejs always applies the `g` and `d` regex flags internally regardless
  of the `Global`/`HasIndices` option bits, so it always returns every match with full index data;
  those two bits exist in its capability list for display only.
- **Unicode vs Ascii**: these two bits are opposites of each other and each is supported by exactly
  the engines where it means something. api-nodejs and api-java support `Unicode` (their engines are
  ASCII-by-default and opt in); api-python and api-rust support `Ascii` (their engines are
  Unicode-by-default and opt out); api-dotnet supports neither. On Rust, `Ascii` keeps the crate's
  native strictness: a pattern that could then match invalid UTF-8, such as `.` or `[^a]`, is a
  compile error.
- **Java-only `Pattern` flags**: `UnixLines` (262144), `Literal` (524288), `UnicodeCase` (1048576)
  and `CanonicalEquivalence` (2097152) exist in the registry solely because
  `java.util.regex.Pattern` offers them and no other engine of the five does. `UnicodeCase` overlaps
  `Unicode`, since Java's `UNICODE_CHARACTER_CLASS` implies `UNICODE_CASE`; the separate bit exists
  only to request Unicode case folding without Unicode-aware `\w`, `\d`, `\s` and `\b`.
- **Rust-only `RegexBuilder` flags**: `SwapGreed` (4194304), `Crlf` (8388608) and `Octal`
  (16777216) exist solely because Rust's `regex` crate offers them. Elsewhere they are ignored —
  either because the engine has no equivalent, or because it already behaves that way (Java already
  treats `\r\n` as a line terminator; .NET, Node.js and Python already accept `\141`).
- **Look-around and backreferences**: unsupported on api-rust only. The `regex` crate is a
  finite-automata engine that guarantees linear-time search, so `(?=…)`, `(?<=…)` and `\1` are
  compile errors there, returned as a normal `error` string with HTTP 200.
- **Offsets**: `index`/`length` are UTF-16 code units on every engine except api-python, which
  reports Unicode code points (an emoji counts as 1 there and as 2 elsewhere). api-rust converts the
  crate's UTF-8 byte offsets to UTF-16 so the browser highlights correctly.
- **Replace templates**: each engine keeps its native substitution syntax for anything beyond
  `$1`/`$$`. Notably api-rust reads `$1a` as a group named `1a` (write `${1}a`) and expands a missing
  group to the empty string, where api-python and api-java return an `error`. The full matrix is in
  [docs/design/api-contract.md](docs/design/api-contract.md#7-known-engine-divergences).
- **Deliberately unallocated**: Python's `re.LOCALE` and `re.DEBUG`, and Rust's numeric
  `size_limit`/`dfa_size_limit`/`nest_limit` and byte-valued `line_terminator`, are the only native
  options of the five engines with no bit in the registry — `re.LOCALE` cannot be used with `str`
  patterns, `re.DEBUG` writes only to the server's stdout, and the Rust ones are not boolean
  switches. Every other native option has one.
- **Named group syntax**: api-python rewrites `(?<name>...)` to Python's `(?P<name>...)` before
  compiling. api-rust accepts both spellings natively. api-java needs no rewriting but restricts
  group names to `[a-zA-Z][a-zA-Z0-9]*`, so a pattern like `(?<my_group>x)` is valid on four engines
  and a syntax error on Java — reported as a normal `error` string, per contract.
- Several contract option bits are no-ops on some engines (e.g. `ExplicitCapture`, `Compiled`,
  `RightToLeft`, `ECMAScript`, `CultureInvariant`, `NonBacktracking` have no
  Node.js/Python/Java/Rust equivalent). Unsupported bits are always ignored silently, never
  rejected, so one bitmask stays portable across all five engines. The full flag table is in
  [docs/design/api-contract.md](docs/design/api-contract.md#3-option-flag-registry).

## Projects

| Project | Architecture doc | Design doc |
|---|---|---|
| `api-dotnet` | [api-dotnet/ARCHITECTURE.md](api-dotnet/ARCHITECTURE.md) | [docs/design/api-dotnet.md](docs/design/api-dotnet.md) |
| `api-nodejs` | [api-nodejs/ARCHITECTURE.md](api-nodejs/ARCHITECTURE.md) | [docs/design/api-nodejs.md](docs/design/api-nodejs.md) |
| `api-python` | [api-python/ARCHITECTURE.md](api-python/ARCHITECTURE.md) | [docs/design/api-python.md](docs/design/api-python.md) |
| `api-java` | [api-java/ARCHITECTURE.md](api-java/ARCHITECTURE.md) | [docs/design/api-java.md](docs/design/api-java.md) |
| `api-rust` | [api-rust/ARCHITECTURE.md](api-rust/ARCHITECTURE.md) | [docs/design/api-rust.md](docs/design/api-rust.md) |
| `ui-vuejs` | *(this document)* | [docs/design/ui-vuejs.md](docs/design/ui-vuejs.md) |

## See also

- [README.md](README.md) — quick start and project overview
- [DEPLOYMENT.md](DEPLOYMENT.md) — Azure provisioning and CI/CD runbook
- [CLAUDE.md](CLAUDE.md) — contributor/agent guide
