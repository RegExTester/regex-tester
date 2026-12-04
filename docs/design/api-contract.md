# API Contract v1

Narrative companion to the canonical machine-readable spec:
[docs/open-api/regex-tester-api.v1.yaml](../open-api/regex-tester-api.v1.yaml).

Every backend (`api-dotnet`, `api-nodejs`, `api-python`, `api-java`, `api-rust`, and any future
engine) MUST implement the paths and schemas in that document exactly, and MUST serve it (or an identical
copy) at `GET /openapi/v1.json` with an interactive explorer at `GET /scalar/v1`.

## 1. Purpose and versioning

This contract exists so that adding a new regex engine backend — or a new frontend — is a drop-in
exercise: any client that speaks this contract works against any engine that implements it,
without engine-specific branching.

- `contractVersion` is reported as `"1.0"` by `GET /api/capabilities`.
- The contract follows semantic-ish versioning at the major.minor level: a **breaking change**
  (removing/renaming a field, changing a type, changing behaviour a client could reasonably depend
  on) bumps the major version (`"2.0"`); additive, backward-compatible changes (a new optional
  field, a new option flag) bump the minor version (`"1.1"`).
- Versioned URL paths (e.g. `/v2/api/regex`) are **deferred** — not needed until a breaking change
  actually ships. Until then, `contractVersion` in the response body is the only version signal.

## 2. Endpoints

### `GET /`

Redirects to the hosted frontend. No response body.

```http
GET / HTTP/1.1
```

```http
HTTP/1.1 302 Found
Location: https://regextester.github.io/
```

### `GET /api/capabilities`

Reports engine identity, runtime, the limits, features, and option flags this engine supports, so
the frontend can render option checkboxes dynamically instead of hard-coding a list per engine.
Cacheable for 24 hours.

```http
GET /api/capabilities HTTP/1.1
```

```json
{
  "engineKey": "PYTHON",
  "engineName": "Python",
  "contractVersion": "1.0",
  "runtime": {
    "os": "Linux 6.5.0 x86_64",
    "framework": "Python 3.13.0"
  },
  "defaultOptions": 3,
  "limits": {
    "patternMaxLength": 512,
    "textMaxLength": 1024,
    "replaceMaxLength": 1024,
    "maxRequestBodyBytes": 8192,
    "regexTimeoutMs": 15000,
    "requestTimeoutMs": 5000
  },
  "features": { "replace": true, "namedGroups": true, "captures": "single" },
  "options": [
    { "value": 1, "name": "IgnoreCase", "flag": "IGNORECASE", "supported": true, "description": "Case-insensitive matching." },
    { "value": 4, "name": "ExplicitCapture", "flag": null, "supported": false, "description": "Only explicitly named or numbered groups are captured. Not supported by this engine; the bit is ignored." }
  ]
}
```

`options` MUST list **every** flag in the registry (§3), not just the ones this engine supports, so
the frontend can render unsupported flags as disabled rather than omit them.

`runtime` (`os`, `framework`) is diagnostic/support information only. It MUST NOT be used by any
client to drive frontend behaviour or feature detection — use `features`/`options` for that.

### `POST /api/regex`

Runs `pattern` against `text` and returns every match with its groups (and captures, if
`ShowCaptures` is set). If `replace` is supplied, also performs a find-and-replace.

```http
POST /api/regex HTTP/1.1
Content-Type: application/json

{ "pattern": "(?<word>\\w+)", "text": "hello world", "replace": null, "options": 0 }
```

```json
{
  "error": null,
  "replace": null,
  "matches": [
    {
      "name": "0", "index": 0, "length": 5, "value": "hello",
      "groups": [
        { "name": "0", "index": 0, "length": 5, "value": "hello", "captures": null },
        { "name": "word", "index": 0, "length": 5, "value": "hello", "captures": null }
      ],
      "captures": null
    }
  ]
}
```

An invalid pattern still returns HTTP 200:

```json
{ "error": "quantifier missing operand", "replace": null, "matches": [] }
```

A request with an over-length field returns HTTP 400:

```json
{
  "type": "https://tools.ietf.org/html/rfc9110#section-15.5.1",
  "title": "One or more validation errors occurred.",
  "status": 400,
  "errors": { "pattern": ["The field pattern must be a string with a maximum length of 512."] }
}
```

A request body larger than `maxRequestBodyBytes` (8192) returns HTTP 413, checked *before* the
body is parsed or any field-level `maxLength` is validated:

```json
{
  "type": "https://tools.ietf.org/html/rfc9110#section-15.5.11",
  "title": "Request body too large.",
  "status": 413
}
```

### `GET /openapi/v1.json` and `GET /scalar/v1`

Not part of the OpenAPI document itself (a spec cannot describe where to find itself). Every
backend MUST serve the canonical spec as JSON at `/openapi/v1.json` and an interactive explorer
(Scalar) at `/scalar/v1`.

## 3. Option flag registry

`options` is an `int32` bitmask. Flags are additive powers of two; unsupported bits MUST be ignored
silently by every engine (§4). **128 is permanently reserved** (historically the internal Debug bit
of .NET's `RegexOptions`) and MUST NOT be allocated to any future flag. New flags take the next free
power of two after the highest allocated value.

| Value | Name | .NET | Node.js | Python (`re`) | Java (`Pattern`) | Rust (`RegexBuilder`) |
|---|---|---|---|---|---|---|
| 1 | IgnoreCase | `IgnoreCase` | `i` | `IGNORECASE` | `CASE_INSENSITIVE` | `case_insensitive` (`i`) |
| 2 | Multiline | `Multiline` | `m` | `MULTILINE` | `MULTILINE` | `multi_line` (`m`) |
| 4 | ExplicitCapture | `ExplicitCapture` | — | — | — | — |
| 8 | Compiled | `Compiled` | — | — | — | — |
| 16 | Singleline | `Singleline` | `s` | `DOTALL` | `DOTALL` | `dot_matches_new_line` (`s`) |
| 32 | IgnorePatternWhitespace | `IgnorePatternWhitespace` | strip comments | `VERBOSE` | `COMMENTS` | `ignore_whitespace` (`x`) |
| 64 | RightToLeft | `RightToLeft` | — | — | — | — |
| 128 | *reserved* | .NET internal Debug | — | — | — | — |
| 256 | ECMAScript | `ECMAScript` | — | — | — | — |
| 512 | CultureInvariant | `CultureInvariant` | — | — | — | — |
| 1024 | NonBacktracking | `NonBacktracking` | — | — | — | — |
| 2048 | HasIndices | — | `d` | — | — | — |
| 4096 | Global | — | `g` | — | — | — |
| 8192 | Unicode | — | `u` | — | `UNICODE_CHARACTER_CLASS` | — |
| 16384 | UnicodeSets | — | `v` | — | — | — |
| 32768 | ShowCaptures | custom, stripped | custom, stripped | custom, stripped | custom, stripped | custom, stripped |
| 65536 | Sticky | — | `y` | — | — | — |
| 131072 | Ascii | — | — | `ASCII` | — | `unicode(false)` (`-u`) |
| 262144 | UnixLines | — | — | — | `UNIX_LINES` | — |
| 524288 | Literal | — | — | — | `LITERAL` | — |
| 1048576 | UnicodeCase | — | — | — | `UNICODE_CASE` | — |
| 2097152 | CanonicalEquivalence | — | — | — | `CANON_EQ` | — |
| 4194304 | SwapGreed | — | — | — | — | `swap_greed` (`U`) |
| 8388608 | Crlf | — | — | — | — | `crlf` (`R`) |
| 16777216 | Octal | — | — | — | — | `octal` |

A `—` means the engine has no native equivalent for that flag; it is still listed in
`/api/capabilities` with `supported: false` and a `null` `flag`, and setting the bit is a no-op
rather than an error. On Rust the reported `flag` is the name of the `RegexBuilder` method the bit
drives; the inline-flag letter is shown in parentheses for reference.

The three highest bits (`SwapGreed`, `Crlf`, `Octal`) were added with `api-rust`, following the
precedent of the four Java-only bits: they took the next free powers of two (`1 << 22` … `1 << 24`),
no existing bit moved, and the change was additive, so `contractVersion` stayed `"1.0"`. Every
allocated bit still fits in an `int32`. Why each is ignored on the other four engines is in §7.

## 4. Behavioural rules

These MUST rules are the normalization contract every backend has to follow, regardless of
implementation language:

- All response fields MUST always be emitted; backends MUST NOT omit `null` properties from JSON
  output.
- `matches` MUST be `[]` and never `null` — including on error, timeout, and no-match.
- `captures` (on `MatchResult` and `GroupResult`) MUST be `null` unless `ShowCaptures` (32768) is
  set in the request `options`.
- Regex compile errors and the 15-second regex evaluation timeout MUST return **HTTP 200** with
  `error` populated (and `matches: []`) — never an HTTP error status.
- Request validation failures (e.g. a field over its `maxLength`) MUST return **HTTP 400** as an
  RFC 9457 `ProblemDetails` body, with `errors` mapping each invalid field to an array of message
  strings (`errors: { field: string[] }`), even on engines whose native validation framework
  produces a single string per field.
- The 5-second HTTP request timeout MUST return **HTTP 200** with
  `{ "error": "...timed out...", "replace": null, "matches": [] }` — **not** HTTP 408. (This is the
  Node.js behaviour; api-dotnet's previous 408 response is non-conformant and must be normalized.)
- Unsupported option bits MUST be ignored silently and MUST NOT produce an error, so a single
  bitmask stays portable across engines and a shared URL keeps working when the user switches
  engine.
- `ShowCaptures` (32768) MUST be stripped from the bitmask before any remaining bits reach the
  underlying regex engine/library call.
- CORS MUST allow `https://regextester.github.io`, plus any additional origin(s) listed in the
  backend's `ALLOW_CORS` configuration, plus localhost origins in development.
- A raw request body larger than `maxRequestBodyBytes` MUST return **HTTP 413** with an RFC 9457
  `ProblemDetails` JSON body (`type`, `title`, `status: 413`) — never HTML, never an empty body.
  This check MUST happen before the body is parsed or any field's `maxLength` is validated, so a
  body that is too large is always reported as 413, never 400, even if one of its fields would
  also have failed field-level validation.

### Further clarifications

These numbered rules were added after a conformance-suite run surfaced ambiguity or bugs in the
backends. They are contractual MUST rules, equal in force to the bullets above:

1. **All matches, regardless of options.** `POST /api/regex` MUST return every non-overlapping
   match found in `text`, regardless of which option bits are set. Engine-specific "global" flags
   (e.g. JavaScript's `g`, bit 4096) only affect how a *native* client of that engine would iterate
   matches — they are presentation-level and MUST NOT change how many matches this API returns.
   A backend that returns only the first match unless a "global" bit is set is non-conformant.
2. **Empty pattern.** When `pattern` is `null` or the empty string `""`, the response MUST be
   `{ "error": null, "replace": null, "matches": [] }`. Backends MUST NOT treat an empty pattern
   as matching a zero-length string at every character position (which would otherwise produce one
   zero-length match per index in `text`).
3. **No wildcard CORS for disallowed origins.** A backend MUST NOT respond with
   `Access-Control-Allow-Origin: *` for an `Origin` that is not in its allow-list, in **any**
   environment, including Development. A development build MAY additionally permit localhost
   origins, but only by reflecting the specific requesting origin back in
   `Access-Control-Allow-Origin` — never by emitting a blanket `*`.
4. **Telemetry initializes synchronously at startup.** A backend that implements the optional
   usage-telemetry sink MUST establish its client **during startup, on the startup path, before it
   accepts requests**. Initializing lazily on first use, or on a background thread that startup does
   not wait for, silently loses the telemetry of every request that arrives before the client is
   ready — which, on a platform that restarts instances routinely, is a continuous low-grade
   data loss rather than a one-off.

   That initialization MUST be bounded at **10 000 ms** and MUST NOT prevent the engine from
   starting. On timeout or failure the backend logs a warning, leaves telemetry disabled for the
   lifetime of the process, and starts normally. Telemetry is non-essential; an engine whose sink is
   unreachable MUST serve every endpoint exactly as it would with telemetry switched off. Turning a
   telemetry outage into a failed start would be strictly worse than the data loss it prevents.

   Writes are the opposite of initialization: they MUST remain fire-and-forget, never awaited on the
   request path, with every error swallowed, so a sink outage can never delay, alter or fail a
   response.

## 5. Limits

| Limit | Value |
|---|---|
| `pattern` max length | 512 characters |
| `text` max length | 1024 characters |
| `replace` max length | 1024 characters |
| `maxRequestBodyBytes` | 8192 bytes |
| Regex evaluation timeout | 15000 ms |
| HTTP request timeout | 5000 ms |

These are the *default* limits reported by every backend's `/api/capabilities`. An engine MUST NOT
report looser limits than these without also updating this document and the OpenAPI spec, since the
frontend and conformance suite validate against these exact numbers.

`maxRequestBodyBytes` bounds the size of the raw HTTP request body and is checked before the body
is parsed or any field is validated (§4). It exists as a defense against oversized requests
independent of, and enforced *before*, the per-field `maxLength` checks above. It MUST be
comfortably larger than `patternMaxLength + textMaxLength + replaceMaxLength` (512 + 1024 + 1024 =
2560) to leave headroom for JSON structural overhead (field names, quotes, braces, the `options`
number) and for multi-byte UTF-8 expansion (a single character can be up to 4 bytes). If the body
limit were at or below that sum, the maximum *valid* payload would itself be rejected with 413
before ever reaching field validation — which is exactly the bug this limit fixes, not reintroduces.
8192 was chosen as a round number with generous headroom over the 2560-character worst case.

## 6. Adding a new backend — checklist

`api-java`, and after it `api-rust`, were added by following exactly this list; it is kept generic
so the next engine can be too.

1. Implement all three endpoints: `GET /`, `GET /api/capabilities`, `POST /api/regex`, matching
   the schemas in [regex-tester-api.v1.yaml](../open-api/regex-tester-api.v1.yaml) exactly.
2. Choose and report a new, stable, uppercase `engineKey` (e.g. `RUST`) and a human-readable
   `engineName` (e.g. `Rust`) from `/api/capabilities`.
3. Serve the canonical spec at `GET /openapi/v1.json` and an interactive explorer at
   `GET /scalar/v1`.
4. Map every flag in the registry (§3) that the chosen regex library supports, and declare the full
   registry (including unsupported flags) via `/api/capabilities.options`.
5. Follow every behavioural MUST rule in §4 — in particular, no null-omission, `matches: []` never
   `null`, HTTP 200 for regex errors/timeouts, HTTP 400 ProblemDetails for validation, HTTP 413
   ProblemDetails (before body parsing/field validation) when the body exceeds
   `maxRequestBodyBytes`, and the 5s timeout returning HTTP 200.
6. Initialize telemetry synchronously at startup, bounded at 10 000 ms, never failing startup (see
   §4, further clarification 4). Writes stay fire-and-forget.
7. Pass the language-agnostic conformance suite (`tests/contract/`, see TASK-06) run against the new
   backend's `BASE_URL`.
8. Add a `ui-vuejs` engine entry (`src/config.<engine>.js`, registered in `src/config.js`) and a
   `VITE_API_<ENGINE>` environment variable in `.env` / `.env.production`.
9. Add a deploy workflow under `.github/workflows/` modelled on an existing backend's workflow, and
   add the engine to the `contract-tests.yml` matrix so CI covers it.
10. Add a design doc under `docs/design/` (e.g. `api-rust.md`) and an `ARCHITECTURE.md` in the
    backend's own directory, mirroring the structure of [api-nodejs.md](api-nodejs.md) and
    [api-nodejs/ARCHITECTURE.md](../../api-nodejs/ARCHITECTURE.md).
11. Add the engine's column to the flag registry (§3) and the divergence table (§7).

## 7. Known engine divergences

Legitimate, permanent behavioural differences between engines — not drift to be fixed, but
documented so clients don't assume identical output everywhere:

| Behaviour | api-dotnet | api-nodejs | api-python | api-java | api-rust |
|---|---|---|---|---|---|
| `features.captures` | `multi` — `System.Text.RegularExpressions` retains every capture of a repeated group via `Group.Captures` | `single` — the JS `RegExp`/`String.matchAll` API only exposes the last capture per group | `single` — Python's `re` module only exposes the last capture per group via `Match.groups()` | `single` — Java's `Matcher` only exposes the last capture per group | `single` — `regex::Captures` only keeps the last capture per group |
| `ExplicitCapture`, `Compiled`, `RightToLeft`, `ECMAScript`, `CultureInvariant`, `NonBacktracking` | native support | no native equivalent; bits are accepted and ignored | no native equivalent; bits are accepted and ignored | no native equivalent; bits are accepted and ignored | no native equivalent; bits are accepted and ignored. `Compiled` and `NonBacktracking` describe what the crate always does anyway: it compiles every pattern to finite automata and never backtracks |
| `HasIndices`, `Global`, `UnicodeSets`, `Sticky` | no native equivalent; bits are accepted and ignored | native JS `RegExp` flags | no native equivalent; bits are accepted and ignored | no native equivalent; bits are accepted and ignored | no native equivalent; bits are accepted and ignored |
| `Unicode` | no native equivalent; bit is accepted and ignored | native `u` flag | no-op — `str` patterns are already Unicode-aware | native `UNICODE_CHARACTER_CLASS` | no-op — Unicode mode is already the crate's default, so `Ascii` is the meaningful bit instead |
| `Ascii` | no native equivalent; bit is accepted and ignored | no native equivalent; bit is accepted and ignored | native `re.ASCII` | no-op — Java is already ASCII-by-default, so `Unicode` is the meaningful bit instead | native `unicode(false)`, i.e. `(?-u)`: `\w`, `\d`, `\s`, `\b` and case folding become ASCII-only. A pattern that could then match invalid UTF-8 (`.`, `[^a]`, `\xFF`) is rejected with `pattern can match invalid UTF-8`, exactly as `regex::Regex` rejects it; write `(?-u:\w)` or keep Unicode on instead |
| `UnixLines` | no-op — `\n` is already the only line terminator for `^`/`$` | **not** equivalent — JS also treats `\r`, `\u2028` and `\u2029` as line terminators, but offers no flag to restrict that, so the bit is ignored and this engine stays divergent | no-op — `\n` is already the only line terminator | native `UNIX_LINES`; Java recognises `\r\n`, `\r`, `\u0085`, `\u2028` and `\u2029` by default and this bit turns them off | no-op — `\n` is already the only line terminator unless `Crlf` is set |
| `Literal` | no native equivalent; escape at the call site with `Regex.Escape` instead | no native equivalent; no JS flag disables metacharacters | no native equivalent; escape at the call site with `re.escape` instead | native `LITERAL` | no native equivalent; escape at the call site with `regex::escape` instead |
| `UnicodeCase` | no-op — .NET already case-folds with Unicode semantics | no-op — `u`/`v` already imply Unicode case folding | no-op — `str` patterns already case-fold with Unicode semantics | native `UNICODE_CASE`. **Overlaps `Unicode`**: `UNICODE_CHARACTER_CLASS` implies `UNICODE_CASE`, so bit 8192 turns this on as a side effect. Bit 1048576 exists to request Unicode case folding *without* making `\w`, `\d`, `\s` and `\b` Unicode-aware | no-op — the default Unicode mode already case-folds with Unicode rules |
| `CanonicalEquivalence` | no native equivalent; bit is accepted and ignored | no native equivalent; bit is accepted and ignored | no native equivalent; bit is accepted and ignored | native `CANON_EQ` — matches characters whose full canonical decompositions are equal, e.g. pattern `\u00E5` matches text `a\u030A` | no native equivalent; bit is accepted and ignored |
| `SwapGreed` | no native equivalent; bit is accepted and ignored | no native equivalent; bit is accepted and ignored | no native equivalent; bit is accepted and ignored | no native equivalent; bit is accepted and ignored | native `swap_greed` (inline `U`) — greedy and lazy quantifiers swap meaning, so `a+` matches `a` in `aaa` and `a+?` matches `aaa` |
| `Crlf` | no native equivalent — `\n` is the only line terminator; bit is accepted and ignored | **not** equivalent — JS already treats `\r` as a line terminator, but has no flag for this exact behaviour, so the bit is ignored | no native equivalent — `\n` is the only line terminator; bit is accepted and ignored | no-op — Java already recognises `\r\n` as one line terminator unless `UnixLines` is set | native `crlf` (inline `R`) — with `Multiline`, `^` and `$` treat `\r`, `\n` and `\r\n` as line terminators and never match between `\r` and `\n`; `.` matches neither `\r` nor `\n` |
| `Octal` | no-op — .NET always accepts octal escapes such as `\141` | no-op — JS accepts legacy octal escapes outside `u`/`v` mode | no-op — Python always accepts `\141` | no-op — Java always accepts octal, but only in its own `\0nnn` form: `\0141` matches `a`, `\141` does not | native `octal` — allows `\141`. Off by default because it turns `\1` into a character instead of the `backreferences are not supported` error |
| Look-around and backreferences | supported | supported | supported | supported | **not supported** — the crate rejects them at compile time, so `(?=…)`, `(?<=…)` and `\1` come back as a normal `error` (`look-around, including look-ahead and look-behind, is not supported`; `backreferences are not supported`) with HTTP 200 |
| Compile error text | one-line .NET exception message | one-line `SyntaxError` message | one-line `re.error` message | Java's multi-line `PatternSyntaxException` message | the crate's multi-line message, pointing at the offending span, e.g. `regex parse error:\n    ([\n     ^\nerror: unclosed character class`. A pattern whose compiled form exceeds the crate's 10 MiB size limit (e.g. `(\w{100}){50}`) is reported as `Compiled regex exceeds size limit of 10485760 bytes.` |
| `index` / `length` unit | UTF-16 code units | UTF-16 code units | Unicode code points — a character outside the BMP (e.g. an emoji) counts as 1, not 2 | UTF-16 code units | UTF-16 code units, converted from the crate's UTF-8 byte offsets |
| Replace template | native .NET substitutions: `$1a` is group 1 then `a`; a reference to a missing group (`$9`) or an unbraced name (`$name`) is emitted literally | native JS substitutions: `$1` and `$$` work, but `${name}` and `$name` are emitted literally (JS spells a named reference `$<name>`), as is a missing group | converted to `re.sub` syntax: `$1`, `${name}` and `$$` work, `$name` is literal, and a missing group (`$9`) is an `error` | converted to Java syntax: `$1`, `${name}` and `$$` work; a missing group (`$9`) or an unbraced name (`$name`) is an `error` | native crate syntax: `$1`, `${1}`, `$name`, `${name}` and `$$`. `$1a` names a group called `1a`, so write `${1}a`; a reference to a missing group expands to the empty string, never an error |
| Named group syntax | `(?<name>...)` native | `(?<name>...)` native | rewritten to `(?P<name>...)` before compiling | `(?<name>...)` native, but names are restricted to `[a-zA-Z][a-zA-Z0-9]*`, so e.g. `(?<my_group>x)` is a compile error here and valid elsewhere | `(?<name>...)` and `(?P<name>...)` both native, no rewriting. Names may contain letters, digits, `_`, `.`, `[` and `]`, so `(?<my_group>x)` is valid |
| 15 s regex timeout enforcement | native `Regex` timeout | deadline checked between matches — cannot preempt one runaway match | deadline checked between matches — cannot preempt one runaway match | deadline checked inside a wrapping `CharSequence` — preempts mid-match | deadline checked between matches. Nothing needs preempting: the crate guarantees linear-time search, so a single match cannot run away, and work abandoned by the 5 s request timeout always finishes on its own |

Engines MUST still accept and silently ignore any bit they don't implement (§4) — this table only
explains *why* the same bitmask can produce different (but each individually correct) results per
engine.

### Deliberately unallocated native options

The registry is not an exhaustive union of every constant in five standard libraries; it describes
what a client can meaningfully *ask for*. Two Python `re` flags and four Rust `RegexBuilder`
options are therefore left without a bit, and must not be allocated one later without revisiting
this:

| Native flag | Why it has no bit |
|---|---|
| `re.LOCALE` | Raises `ValueError: cannot use LOCALE flag with a str pattern`. This API only ever compiles `str` patterns, so no engine could ever report it `supported: true`. |
| `re.DEBUG` | Writes the pattern's parse tree to the **server's** stdout. It cannot change the response, so a client could never observe it — and the reserved bit `128` already belongs to this concept. |
| `RegexBuilder::size_limit`, `dfa_size_limit`, `nest_limit` | Numeric resource limits, not boolean behaviour switches, so a single bit cannot express them. api-rust uses the crate's defaults; a pattern that exceeds the compiled-size limit returns a normal `error`. |
| `RegexBuilder::line_terminator(u8)` | Takes a byte value rather than a boolean. `Crlf` already covers the practical case of `\r\n` text. |

Every other native option of .NET's `RegexOptions`, JavaScript's `RegExp` flags, Python's `re`,
Java's `Pattern` and Rust's `RegexBuilder` has an allocated bit.
