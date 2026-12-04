# TASK-35 — CI/CD: `api-rust` deploy + contract-test matrix

| | |
|---|---|
| **Phase** | 15 |
| **Depends on** | TASK-32 |
| **Blocks** | — |
| **Plan** | [docs/plan/2026-12-04-add-rust-backend.md](../plan/2026-12-04-add-rust-backend.md) |
| **Status** | Done |

## Deliverables

| File | Change |
|---|---|
| `.github/workflows/contract-tests.yml` | `rust` / 5400 matrix entry, cargo cache, build + start. |
| `.github/workflows/deploy-api-rust.yml` | Gated on `contract-tests.yml`; static musl build; `azure/webapps-deploy@v3` with a startup command (plan D7). |

## Acceptance criteria

- No new secret: only `AZURE_CREDENTIALS`.
- The deploy job `needs: test`; the test job receives no secrets.
- The musl build is reproducible in a plain Debian Rust container, and the binary is static.
