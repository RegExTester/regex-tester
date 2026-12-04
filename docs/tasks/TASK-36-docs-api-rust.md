# TASK-36 — Documentation and OpenAPI snapshot for `api-rust`

| | |
|---|---|
| **Phase** | 15 |
| **Depends on** | TASK-32, TASK-33 |
| **Blocks** | — |
| **Plan** | [docs/plan/2026-12-04-add-rust-backend.md](../plan/2026-12-04-add-rust-backend.md) |
| **Status** | Done |

## Deliverables

- `api-rust/ARCHITECTURE.md` (same 10 sections as the other backends), `docs/design/api-rust.md`.
- `docs/design/api-contract.md` §3 Rust column and three new rows, §7 divergences and
  deliberately unallocated builder options.
- `docs/open-api/api-rust.v1.json` and the regeneration command in `docs/open-api/README.md`.
- `README.md`, `ARCHITECTURE.md`, `DEPLOYMENT.md`, `CLAUDE.md`, `docs/design/ui-vuejs.md`,
  per-engine docs for the new bits, `tests/contract/README.md` + `test:rust` script, and the
  `.github/skills` references.

## Acceptance criteria

- Every new relative link resolves.
- The two copies of `repo-map.md` and of `conventions.md` stay identical.
