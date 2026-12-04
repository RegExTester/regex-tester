# TASK-37 — Fix the `api-dotnet` `Microsoft.OpenApi` pin

| | |
|---|---|
| **Phase** | 15 |
| **Depends on** | — |
| **Blocks** | TASK-33 (verification) |
| **Plan** | [docs/plan/2026-12-04-add-rust-backend.md](../plan/2026-12-04-add-rust-backend.md) |
| **Status** | Done |

## Context

`Microsoft.AspNetCore.OpenApi` is referenced as `10.*`. It now resolves to 10.0.15, which
requires `Microsoft.OpenApi >= 2.13.0`, while the project pinned 2.7.5 for a CVE. NuGet reports
that as an NU1605 downgrade, which is an error, so `dotnet build` failed on `main` and the
`dotnet` leg of the contract-test gate would fail for every commit.

## Deliverable

`api-dotnet/RegExTester.Api.DotNet.csproj`: raise the pin to 2.13.0, which still satisfies the CVE
floor (2.7.5).

## Acceptance criteria

- `dotnet run` starts; the suite passes against 5000.
