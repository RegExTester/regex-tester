# OpenAPI documents

| File | Status | Description |
|---|---|---|
| [regex-tester-api.v1.yaml](regex-tester-api.v1.yaml) | **Canonical, hand-maintained** | Engine-agnostic OpenAPI 3.1.1 contract. This is the source of truth for the v1 API — the conformance suite in [tests/contract](../../tests/contract) validates every response against it. |
| [api-dotnet.v1.json](api-dotnet.v1.json) | Generated | Live document exported from api-dotnet's `GET /openapi/v1.json`. |
| [api-nodejs.v1.json](api-nodejs.v1.json) | Generated | Live document exported from api-nodejs's `GET /openapi/v1.json`. |
| [api-python.v1.json](api-python.v1.json) | Generated | Live document exported from api-python's `GET /openapi/v1.json`. |
| [api-java.v1.json](api-java.v1.json) | Generated | Live document exported from api-java's `GET /openapi/v1.json`. |
| [api-rust.v1.json](api-rust.v1.json) | Generated | Live document exported from api-rust's `GET /openapi/v1.json` — which is the canonical document itself, converted to JSON at build time and served verbatim. |

## Regenerating the per-backend documents

The five `*.v1.json` files are **not** hand-edited. Each is a snapshot of the document a running
backend serves at `GET /openapi/v1.json`, exported and pretty-printed. Regenerate them whenever a
backend's controllers/routes/schemas change.

Start each backend (from the repository root, PowerShell):

```powershell
# .NET — http://localhost:5000
Set-Location api-dotnet; $env:ASPNETCORE_URLS='http://localhost:5000'; $env:ASPNETCORE_ENVIRONMENT='Development'; dotnet run --no-launch-profile

# Node.js — http://localhost:5100
Set-Location api-nodejs; node src/index.js

# Python — http://localhost:5200
Set-Location api-python; .\.venv\Scripts\python.exe -m uvicorn src.main:app --port 5200

# Java — http://localhost:5300
Set-Location api-java; mvn package -DskipTests; java -jar target/app.jar

# Rust — http://localhost:5400
Set-Location api-rust; cargo run --release
```

Then, with the backend running, export its document (run from the repository root):

```powershell
node -e "fetch('http://localhost:5000/openapi/v1.json').then(r=>r.json()).then(o=>require('fs').writeFileSync('docs/open-api/api-dotnet.v1.json', JSON.stringify(o,null,2)+'\n'))"
node -e "fetch('http://localhost:5100/openapi/v1.json').then(r=>r.json()).then(o=>require('fs').writeFileSync('docs/open-api/api-nodejs.v1.json', JSON.stringify(o,null,2)+'\n'))"
node -e "fetch('http://localhost:5200/openapi/v1.json').then(r=>r.json()).then(o=>require('fs').writeFileSync('docs/open-api/api-python.v1.json', JSON.stringify(o,null,2)+'\n'))"
node -e "fetch('http://localhost:5300/openapi/v1.json').then(r=>r.json()).then(o=>require('fs').writeFileSync('docs/open-api/api-java.v1.json', JSON.stringify(o,null,2)+'\n'))"
node -e "fetch('http://localhost:5400/openapi/v1.json').then(r=>r.json()).then(o=>require('fs').writeFileSync('docs/open-api/api-rust.v1.json', JSON.stringify(o,null,2)+'\n'))"
```

`ConvertTo-Json` is deliberately avoided here — it mangles deeply nested OpenAPI documents (arrays
of objects get truncated by its default `-Depth`). Node's `JSON.stringify` has no such limit.

Each generated document must declare exactly the paths `/`, `/api/capabilities` and `/api/regex`.
Verify with:

```powershell
node -e "console.log(Object.keys(JSON.parse(require('fs').readFileSync('docs/open-api/api-dotnet.v1.json','utf8')).paths))"
```

Remember to stop each backend afterwards so its port is free for the next one.

## Known generator quirk: api-java `maxLength`

In `api-java.v1.json` the `Input` field limits are emitted as JSON **strings** (`"512"`, `"1024"`)
rather than numbers, because javalin-openapi's `@OpenApiStringValidation` annotation takes a
`String` and the annotation processor passes it through verbatim. The other four documents emit
numbers.

This is cosmetic and deliberate: stating the limit imprecisely beats omitting it, and
`GET /api/capabilities` reports `limits` with correct numeric types on every engine. Do not
hand-edit the file to "fix" it — these documents are regenerated, not maintained.

## api-rust serves the canonical document

api-rust does not generate a document from its code. Its `build.rs` reads
[regex-tester-api.v1.yaml](regex-tester-api.v1.yaml), converts it to JSON (key order preserved) and
embeds it in the binary, which serves it byte-for-byte at `GET /openapi/v1.json` — the contract's
"this document (or an identical copy)". So `api-rust.v1.json` is simply the canonical contract as
JSON: it can never drift from it, and it changes whenever the YAML does. **After editing the YAML,
rebuild api-rust and regenerate `api-rust.v1.json`** — and expect `deploy-api-rust.yml` to run,
since the YAML is in its path filter.
