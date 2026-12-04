# TASK-34 — Frontend: register the Rust engine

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
| `ui-vuejs/src/config.rust.js` | Bundled fallback config, `DOCS_URL` to the crate's syntax reference. |
| `ui-vuejs/src/config.js` | `RUST: { Name: 'Rust', Key: 'RUST', Index: 4 }`. |
| `ui-vuejs/.env`, `.env.production` | `VITE_API_RUST`. |

No component change: options render from `GET /api/capabilities`.

## Acceptance criteria

- `npm run build-prod` succeeds.
- Rust appears in the engine dropdown and renders its supported options.
- Carried bits survive a round trip: a bit set on another engine that Rust lacks stays in the URL
  after switching to Rust and back.
- `VITE_API_RUST` in `.env.production` is updated to the real host once the app is provisioned
  (DEPLOYMENT.md).
