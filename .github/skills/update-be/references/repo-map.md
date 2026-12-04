# Repo map — projects, ports, commands

## Projects

| Project | Stack | Directory | Dev port | Engine key |
|---|---|---|---|---|
| api-dotnet | .NET 10.0 Web API | `api-dotnet/` | 5000 (5001 https) | `DOTNET` |
| api-nodejs | Node.js 22 / Express 5 | `api-nodejs/` | 5100 | `NODEJS` |
| api-python | Python 3.13 / FastAPI | `api-python/` | 5200 | `PYTHON` |
| api-java | Java 21 / Javalin 6.7 | `api-java/` | 5300 | `JAVA` |
| api-rust | Rust (edition 2024) / axum 0.8 / `regex` 1.13 | `api-rust/` | 5400 | `RUST` |
| ui-vuejs | Vue 3 / Vite 6 SPA | `ui-vuejs/` | **4000** | — |

Next free backend port for a new engine: **5500**.

## Endpoints (identical on every backend)

- `GET /` → 302 to `https://regextester.github.io/`
- `GET /api/capabilities` — engine identity, `runtime` `{ os, framework }`, limits, features, option registry (cached 24 h)
- `POST /api/regex` — the actual work
- `GET /openapi/v1.json` and UI at `/scalar/v1`

`GET /api/version` was removed and now 404s. Never reintroduce it.

## Per-backend key files

**api-dotnet**
- `Controllers/RegexController.cs`, `Controllers/CapabilitiesController.cs`, `Controllers/HomeController.cs`
- `Services/RegExProcessor.cs` — regex engine, 15 s timeout
- `Services/TelemetryService.cs` — Cosmos, fire-and-forget
- `Models/RegExTesterOptions.cs` — flags enum + option registry + `RegExTesterOptionsRegistry.EngineKey`
- `Startup.cs` — CORS, DI, 5 s request timeout, 413 handling, OpenAPI/Scalar
- `Program.cs` — Kestrel `MaxRequestBodySize`

**api-nodejs**
- `src/index.js` — app, CORS, body limit, routes, Swagger UI
- `src/controllers/regexController.js`, `src/services/regexProcessor.js`
- `src/services/capabilities.js` — option registry, limits, `ENGINE_KEY`
- `src/services/telemetryService.js`, `src/middleware/requestTimeout.js`, `src/middleware/errorHandler.js`
- `src/openapi.js` + `src/schemas.js` — OpenAPI from `@openapi` JSDoc

**api-python**
- `src/main.py` — app, CORS, middleware order, exception handlers
- `src/routers/regex.py`, `src/routers/home.py`
- `src/services/regex_processor.py`, `src/services/capabilities.py` (`ENGINE_KEY`), `src/services/telemetry_service.py`
- `src/options.py` — bitmask → `re` flags + option registry
- `src/middleware/request_timeout.py`, `src/middleware/max_body_size.py`

**api-java** (package root `src/main/java/io/github/regextester/api/`)
- `App.java` — **all** HTTP concerns: routes, CORS, validation, 5 s `Future.get` timeout, 413 mapping, OpenAPI. No DI container
- `service/RegexProcessor.java` — `java.util.regex`, 15 s deadline
- `service/TimeLimitedCharSequence.java` — deadline-checking `CharSequence`, preempts mid-match
- `service/CapabilitiesService.java` (`ENGINE_KEY`), `service/TelemetryService.java`
- `options/RegexOptions.java` — bitmask → `Pattern` flags + option registry
- `src/main/resources/simplelogger.properties`, `pom.xml` (`<finalName>app</finalName>`)
- Gotcha: rethrow `HttpResponseException` from the `bodyAsClass` catch, or the 413 becomes a 400

**api-rust** (no DI container)
- `src/main.rs` — tracing to stdout, `ring` TLS provider, bounded telemetry init, CORS layer, listener; contract limit constants
- `src/routes/mod.rs` (router + `AppState`), `src/routes/home.rs`, `src/routes/regex.rs` (hand-parsed JSON, UTF-16 length validation, `spawn_blocking`)
- `src/middleware/cors.rs`, `src/middleware/max_body_size.rs` (413 before parsing), `src/middleware/request_timeout.rs` (5 s -> HTTP 200)
- `src/services/regex_processor.rs` — `regex` crate, 15 s deadline between matches, UTF-8 -> UTF-16 offsets
- `src/services/capabilities.rs` (`ENGINE_KEY`), `src/services/telemetry.rs` (Cosmos REST + Entra ID, no SDK)
- `src/options.rs` — bitmask -> `RegexBuilder` settings + option registry; `src/problem.rs` — RFC 9457 bodies
- `build.rs` — embeds the canonical YAML as `/openapi/v1.json`, so editing the contract changes what api-rust serves
- Gotcha: no look-around and no backreferences — they are compile errors (HTTP 200 `error`), by design

**ui-vuejs**
- `src/components/RegexTester.vue` — main component, engine switching, capability-driven options
- `src/config.js` — registers engines; `config.dotnet.js` / `config.nodejs.js` / `config.python.js` / `config.java.js` / `config.rust.js`
- Each `config.<engine>.js` also carries a `DOCS_URL` rendered by the `docsUrl` computed — no template change needed per engine
- `src/utils/encodeUriHelper.js` — Base64Url (RFC 7515)
- `.env` / `.env.production` — `VITE_API_<ENGINE>` base URLs

## Run commands (Windows PowerShell 5.1)

The terminal tool strips a **leading** `Set-Location`. Use absolute paths, `Push-Location`, or put
another statement first.

```powershell
# api-dotnet
Push-Location d:\git\regex-tester\api-dotnet; $env:ASPNETCORE_URLS='http://localhost:5000'; $env:ASPNETCORE_ENVIRONMENT='Development'; dotnet run --no-launch-profile

# api-nodejs
Push-Location d:\git\regex-tester\api-nodejs; node src/index.js

# api-python
Push-Location d:\git\regex-tester\api-python; .\.venv\Scripts\python.exe -m uvicorn src.main:app --port 5200

# api-java (JDK/Maven are user-local, so set them in every new shell)
$env:JAVA_HOME="$env:LOCALAPPDATA\jdk\jdk-21.0.12+8"; $env:PATH="$env:JAVA_HOME\bin;$env:LOCALAPPDATA\maven\apache-maven-3.9.16\bin;$env:PATH"; Push-Location d:\git\regex-tester\api-java; java -jar target\app.jar

# api-rust (cargo on PATH; the first build takes a few minutes)
Push-Location d:\git\regex-tester\api-rust; cargo run --release

# ui-vuejs
Push-Location d:\git\regex-tester\ui-vuejs; npm.cmd start
```

Use `npm.cmd` / `npx.cmd`, not `npm` / `npx`. If `git` is unresolvable use
`& 'C:\Program Files\Git\cmd\git.exe'`, and prefer `git -C <repo>` over relying on the working directory.

A Maven build piped into `Select-Object` produces **no output at all**. Redirect to a file instead:
`cmd /c "mvn -B -ntp package -DskipTests > build.log 2>&1"; Get-Content build.log`.

## Conformance suite

`tests/contract/` — vitest + ajv. Validates every response against the canonical OpenAPI schema plus
the behavioural MUST rules. Run against one backend at a time:

```powershell
Push-Location d:\git\regex-tester\tests\contract; $env:BASE_URL='http://localhost:5200'; node .\node_modules\vitest\vitest.mjs run
```

Do **not** pass `--root` — it breaks module resolution and every suite fails to collect with
"no tests", which looks like a real regression but is not.

`.github/workflows/contract-tests.yml` runs this against all five backends on every push and PR.
It is also a **reusable workflow** (`workflow_call`) that every deploy workflow calls as a gating
`test` job — nothing deploys unless all engines are green for that commit. Preserve that wiring.

## Regenerating the OpenAPI snapshots

With the backend running, from the repo root:

```powershell
node -e "fetch('http://localhost:5000/openapi/v1.json').then(r=>r.json()).then(o=>require('fs').writeFileSync('docs/open-api/api-dotnet.v1.json', JSON.stringify(o,null,2)+'\n'))"
```

Repeat for 5100 → `api-nodejs.v1.json`, 5200 → `api-python.v1.json`, 5300 → `api-java.v1.json`,
and 5400 → `api-rust.v1.json`. api-rust's document *is* the canonical YAML converted to JSON, so
regenerate it (after rebuilding api-rust) whenever the YAML changes.

**Never use PowerShell's `ConvertTo-Json`** — it mangles deeply nested structures.

`api-dotnet.csproj` deliberately has **no** `OpenApiGenerateDocumentsOnBuild` and no
`Microsoft.Extensions.ApiDescription.Server`; re-adding them recreates a deleted output directory.

## Killing orphaned servers

Subagents leave servers running, which locks the .NET build output:

```powershell
Get-NetTCPConnection -State Listen -LocalPort 5000,5100,5200,5300,5400,4000 -ErrorAction SilentlyContinue | Select-Object -ExpandProperty OwningProcess -Unique | ForEach-Object { Stop-Process -Id $_ -Force }
```

## Deployment

Azure App Service: `regex-tester-api-dotnet` / `-nodejs` / `-python` / `-java` / `-rust`, resource group
`regex-tester`, region `westus2`, one `F1` (Free) plan per app: `regex-tester-linux-{python|java|nodejs}`
and `regex-tester-windows-dotnet`. `regex-tester-api-rust` runs a static `x86_64-unknown-linux-musl`
binary on a Linux `NODE|24-lts` app via a startup command. Frontend on GitHub Pages via the external repo
`RegExTester/regextester.github.io` (branch `master`). Remote is `RegExTester/regex-tester`.

The only two CI secrets: `AZURE_CREDENTIALS` (all backend deploys) and `PAGES_DEPLOY_TOKEN`
(frontend only). Deploy workflows must not shell out to `azure/CLI@v2` — doing so needs a resource
group, which is why an `AZURE_RESOURCE_GROUP` secret once existed and broke the api-python deploy
when unset. Use `azure/webapps-deploy@v3` inputs (e.g. `startup-command`) instead.
See [DEPLOYMENT.md](../../../../DEPLOYMENT.md).
