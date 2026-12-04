# TASK-33 — Contract and existing backends: three new option bits for Rust's `RegexBuilder`

| | |
|---|---|
| **Phase** | 15 |
| **Depends on** | TASK-32 |
| **Blocks** | TASK-36 |
| **Plan** | [docs/plan/2026-12-04-add-rust-backend.md](../plan/2026-12-04-add-rust-backend.md) |
| **Status** | Done |

## Context

`swap_greed`, `crlf` and `octal` have no bit in the shared registry. Plan D4 allocates
`SwapGreed` (4194304), `Crlf` (8388608) and `Octal` (16777216). Contract §3 requires every
engine to list every bit, so the four existing registries change too.

## Deliverables

| File | Change |
|---|---|
| `api-dotnet/Models/RegExTesterOptions.cs` | Three entries, `supported: false`. |
| `api-nodejs/src/services/capabilities.js` | Three entries, `supported: false`. |
| `api-python/src/options.py` | Three constants and entries, `supported: false`. |
| `api-java/.../options/RegexOptions.java` | Three constants and entries, `supported: false`. |
| `tests/contract/src/specs/options.spec.js` | "Rust regex option bits": accepted everywhere; behaviour asserted only where `supported`. |

Each "already the default" description was checked against the running engine: `\141` matches
`a` on .NET, Node.js and Python; Java needs `\0141`; `a$` matches before `\r\n` on Java and
Node.js but not on .NET or Python.

## Acceptance criteria

- All five engines pass the suite (46 tests), including the four new ones.
- `defaultOptions` is unchanged on every engine.
