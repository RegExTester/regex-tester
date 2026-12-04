//! The shared option bitmask, and its mapping onto `regex::RegexBuilder` settings.
//!
//! The bitmask is identical across every backend (docs/design/api-contract.md §3). Only a subset
//! of bits have a native equivalent in Rust's `regex` crate; every other bit MUST be accepted and
//! silently ignored rather than rejected, so one bitmask stays portable across engines and a shared
//! URL keeps working when the user switches engine.

use regex::{Regex, RegexBuilder};
use serde::Serialize;

pub const IGNORE_CASE: u32 = 1;
pub const MULTILINE: u32 = 2;
pub const EXPLICIT_CAPTURE: u32 = 4;
pub const COMPILED: u32 = 8;
pub const SINGLELINE: u32 = 16;
pub const IGNORE_PATTERN_WHITESPACE: u32 = 32;
pub const RIGHT_TO_LEFT: u32 = 64;
// 128 is permanently reserved (historically .NET's internal Debug bit) and must never be used.
pub const ECMASCRIPT: u32 = 256;
pub const CULTURE_INVARIANT: u32 = 512;
pub const NON_BACKTRACKING: u32 = 1024;
pub const HAS_INDICES: u32 = 2048;
pub const GLOBAL: u32 = 4096;
pub const UNICODE: u32 = 8192;
pub const UNICODE_SETS: u32 = 16384;
pub const SHOW_CAPTURES: u32 = 32768;
pub const STICKY: u32 = 65536;
pub const ASCII: u32 = 131072;
pub const UNIX_LINES: u32 = 262144;
pub const LITERAL: u32 = 524288;
pub const UNICODE_CASE: u32 = 1048576;
pub const CANONICAL_EQUIVALENCE: u32 = 2097152;
pub const SWAP_GREED: u32 = 4194304;
pub const CRLF: u32 = 8388608;
pub const OCTAL: u32 = 16777216;

/// Pre-selected bitmask the frontend defaults to for this engine (IgnoreCase | Multiline).
pub const DEFAULT_OPTIONS: u32 = IGNORE_CASE | MULTILINE;

/// True when the caller asked for capture arrays on the match and each group.
pub fn show_captures(options: u32) -> bool {
    options & SHOW_CAPTURES != 0
}

/// Compiles `pattern` with every supported bit of `options` applied and every other bit —
/// including ShowCaptures, which is presentation-only — ignored.
pub fn build_regex(pattern: &str, options: u32) -> Result<Regex, regex::Error> {
    let has = |bit: u32| options & bit != 0;
    RegexBuilder::new(pattern)
        .case_insensitive(has(IGNORE_CASE))
        .multi_line(has(MULTILINE))
        .dot_matches_new_line(has(SINGLELINE))
        .ignore_whitespace(has(IGNORE_PATTERN_WHITESPACE))
        // Unicode mode is the crate's default, so the meaningful bit is the opt-out — the same
        // shape as Python's `re.ASCII`.
        .unicode(!has(ASCII))
        .swap_greed(has(SWAP_GREED))
        .crlf(has(CRLF))
        .octal(has(OCTAL))
        .build()
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct CapabilityOption {
    pub value: u32,
    pub name: &'static str,
    pub flag: Option<&'static str>,
    pub supported: bool,
    pub description: &'static str,
}

const fn option(
    value: u32,
    name: &'static str,
    flag: Option<&'static str>,
    supported: bool,
    description: &'static str,
) -> CapabilityOption {
    CapabilityOption {
        value,
        name,
        flag,
        supported,
        description,
    }
}

/// Every flag known to the contract, for `GET /api/capabilities`. Unsupported flags are still
/// listed (with `supported: false` and `flag: null`) so the frontend can render them as disabled
/// rather than omit them. `flag` names the `RegexBuilder` method each bit drives.
pub const REGISTRY: &[CapabilityOption] = &[
    option(
        IGNORE_CASE,
        "IgnoreCase",
        Some("case_insensitive"),
        true,
        "Case-insensitive matching (inline flag i). Folds with Unicode rules unless Ascii is set.",
    ),
    option(
        MULTILINE,
        "Multiline",
        Some("multi_line"),
        true,
        "^ and $ match at the start/end of each line (inline flag m).",
    ),
    option(
        EXPLICIT_CAPTURE,
        "ExplicitCapture",
        None,
        false,
        "Only explicitly named or numbered groups are captured. Not supported by this engine; the bit is ignored. Use (?:...) for a non-capturing group.",
    ),
    option(
        COMPILED,
        "Compiled",
        None,
        false,
        "Compiles the regex to improve performance on repeated use. Rust always compiles a Regex to finite automata, so there is nothing to opt into; the bit is ignored.",
    ),
    option(
        SINGLELINE,
        "Singleline",
        Some("dot_matches_new_line"),
        true,
        "The . metacharacter also matches \\n (inline flag s).",
    ),
    option(
        IGNORE_PATTERN_WHITESPACE,
        "IgnorePatternWhitespace",
        Some("ignore_whitespace"),
        true,
        "Unescaped whitespace in the pattern is ignored and # starts a comment (inline flag x).",
    ),
    option(
        RIGHT_TO_LEFT,
        "RightToLeft",
        None,
        false,
        "Matching proceeds from right to left. Not supported by this engine; the bit is ignored.",
    ),
    option(
        ECMASCRIPT,
        "ECMAScript",
        None,
        false,
        "Enables ECMAScript-compliant matching behaviour. Not supported by this engine; the bit is ignored.",
    ),
    option(
        CULTURE_INVARIANT,
        "CultureInvariant",
        None,
        false,
        "Ignores culture-specific casing rules. Rust case folding is never culture-specific, so there is nothing to opt into; the bit is ignored.",
    ),
    option(
        NON_BACKTRACKING,
        "NonBacktracking",
        None,
        false,
        "Uses a non-backtracking matching engine. Rust's regex crate never backtracks and guarantees linear-time matching, so there is nothing to opt into; the bit is ignored.",
    ),
    option(
        HAS_INDICES,
        "HasIndices",
        None,
        false,
        "Reports the start/end indices of each capture group. This engine always reports them, so there is nothing to opt into; the bit is ignored.",
    ),
    option(
        GLOBAL,
        "Global",
        None,
        false,
        "Finds all matches rather than stopping after the first. This API always returns every match, so the bit is ignored.",
    ),
    option(
        UNICODE,
        "Unicode",
        None,
        false,
        "Enables Unicode-aware matching. Unicode mode (inline flag u) is already the regex crate's default, so there is nothing to opt into; the bit is ignored. Use Ascii (131072) to turn it off.",
    ),
    option(
        UNICODE_SETS,
        "UnicodeSets",
        None,
        false,
        "Enables the extended Unicode set notation. Not supported by this engine; the bit is ignored. Rust already supports nested classes and the &&, -- and ~~ set operators.",
    ),
    option(
        SHOW_CAPTURES,
        "ShowCaptures",
        None,
        true,
        "Include individual capture arrays on the match and each group. Stripped before the pattern is compiled.",
    ),
    option(
        STICKY,
        "Sticky",
        None,
        false,
        "Matching only succeeds at the current position. Not supported by this engine; the bit is ignored.",
    ),
    option(
        ASCII,
        "Ascii",
        Some("unicode(false)"),
        true,
        "Disables Unicode mode (equivalent to (?-u)): \\w, \\d, \\s, \\b and case folding become ASCII-only. Patterns that could then match invalid UTF-8, such as . or [^a], are rejected with a compile error, exactly as regex::Regex rejects them.",
    ),
    option(
        UNIX_LINES,
        "UnixLines",
        None,
        false,
        "Treats only \\n as a line terminator (Java UNIX_LINES). Rust already behaves this way unless Crlf is set, so there is nothing to opt into; the bit is ignored.",
    ),
    option(
        LITERAL,
        "Literal",
        None,
        false,
        "Matches the pattern as a literal string (Java LITERAL). Not supported by this engine; escape the pattern with regex::escape at the call site instead. The bit is ignored.",
    ),
    option(
        UNICODE_CASE,
        "UnicodeCase",
        None,
        false,
        "Case-folds using Unicode rather than US-ASCII rules (Java UNICODE_CASE). Rust already folds with Unicode rules in its default Unicode mode, so there is nothing to opt into; the bit is ignored.",
    ),
    option(
        CANONICAL_EQUIVALENCE,
        "CanonicalEquivalence",
        None,
        false,
        "Matches characters with equal canonical decompositions (Java CANON_EQ). Not supported by this engine; the bit is ignored.",
    ),
    option(
        SWAP_GREED,
        "SwapGreed",
        Some("swap_greed"),
        true,
        "Swaps the meaning of greedy and lazy quantifiers, so a* is lazy and a*? is greedy (inline flag U).",
    ),
    option(
        CRLF,
        "Crlf",
        Some("crlf"),
        true,
        "CRLF mode (inline flag R): with Multiline, ^ and $ treat \\r, \\n and \\r\\n as line terminators and never match between \\r and \\n, and . never matches \\r or \\n.",
    ),
    option(
        OCTAL,
        "Octal",
        Some("octal"),
        true,
        "Allows octal escapes such as \\141 for 'a'. Off by default because it makes backreference-like syntax such as \\1 silently mean a character instead of an error.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_unique_power_of_two_and_skips_reserved_bit() {
        let mut seen = 0u32;
        for option in REGISTRY {
            assert!(option.value.is_power_of_two(), "{}", option.name);
            assert_ne!(option.value, 128);
            assert_eq!(seen & option.value, 0, "duplicate {}", option.name);
            assert_eq!(
                option.supported,
                option.flag.is_some() || option.value == SHOW_CAPTURES
            );
            seen |= option.value;
        }
    }

    #[test]
    fn unknown_and_unsupported_bits_are_ignored() {
        let re = build_regex(
            "ABC",
            IGNORE_CASE | EXPLICIT_CAPTURE | SHOW_CAPTURES | (1 << 30),
        )
        .unwrap();
        assert!(re.is_match("xx abc xx"));
    }

    #[test]
    fn rust_only_bits_change_matching() {
        assert_eq!(
            build_regex("a+", SWAP_GREED)
                .unwrap()
                .find("aaa")
                .unwrap()
                .as_str(),
            "a"
        );
        assert!(build_regex(r"\141", 0).is_err());
        assert!(build_regex(r"\141", OCTAL).unwrap().is_match("a"));
        assert!(!build_regex("a$", MULTILINE).unwrap().is_match("a\r\n"));
        assert!(
            build_regex("a$", MULTILINE | CRLF)
                .unwrap()
                .is_match("a\r\n")
        );
        assert!(build_regex(r"^\w$", 0).unwrap().is_match("é"));
        assert!(!build_regex(r"^\w$", ASCII).unwrap().is_match("é"));
    }
}
