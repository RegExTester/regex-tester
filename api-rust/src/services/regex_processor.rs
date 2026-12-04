//! Core regex matching logic backing `POST /api/regex`.
//!
//! Uses Rust's `regex` crate only. Pattern syntax errors — including the constructs the crate
//! deliberately does not support, look-around and backreferences — and the 15-second evaluation
//! deadline are all reported via the `error` field with HTTP 200, never as an HTTP error status.
//!
//! Offsets: the crate reports UTF-8 byte offsets, but `index` and `length` are reported in UTF-16
//! code units, the unit `String.length` uses in the browser and in .NET, Node.js and Java, so the
//! frontend can highlight non-ASCII text correctly.

use std::time::{Duration, Instant};

use regex::{Captures, Regex};

use crate::models::{CaptureResult, GroupResult, MatchResult, RegexResult};
use crate::options;

pub const REGEX_TIMEOUT: Duration = Duration::from_secs(15);

pub const TIMEOUT_MESSAGE: &str = "The regex match timed out (exceeded 15 seconds).";

/// Run `pattern` against `text` and build the RegexResult response body. `options` is the shared
/// bitmask; unsupported bits are ignored silently.
pub fn process(
    pattern: Option<&str>,
    text: Option<&str>,
    replace: Option<&str>,
    options: u32,
) -> RegexResult {
    process_with_deadline(pattern, text, replace, options, REGEX_TIMEOUT)
}

fn process_with_deadline(
    pattern: Option<&str>,
    text: Option<&str>,
    replace: Option<&str>,
    options: u32,
    timeout: Duration,
) -> RegexResult {
    // Contract §4.2: an empty pattern is NOT a zero-length match at every index.
    let Some(pattern) = pattern.filter(|p| !p.is_empty()) else {
        return RegexResult::empty();
    };
    let text = text.unwrap_or("");
    let show_captures = options::show_captures(options);

    let regex = match options::build_regex(pattern, options) {
        Ok(regex) => regex,
        Err(e) => return RegexResult::error(e.to_string()),
    };

    // One deadline covers matching and the replacement pass. The crate guarantees linear-time
    // search, so a single match cannot run away the way a backtracking engine can; the deadline
    // is checked between matches, like api-nodejs and api-python.
    let deadline = Instant::now() + timeout;
    let offsets = Utf16Offsets::new(text);
    let names = group_names(&regex);

    let mut matches = Vec::new();
    for caps in regex.captures_iter(text) {
        if Instant::now() >= deadline {
            return RegexResult::error(TIMEOUT_MESSAGE);
        }
        matches.push(build_match(&caps, &names, &offsets, show_captures));
    }

    let replaced = match replace {
        None => None,
        Some(template) => {
            if Instant::now() >= deadline {
                return RegexResult::error(TIMEOUT_MESSAGE);
            }
            // The crate's native template syntax: $1, ${1}, $name, ${name} and $$. A reference to
            // a group that does not exist expands to the empty string rather than failing.
            Some(regex.replace_all(text, template).into_owned())
        }
    };

    RegexResult {
        error: None,
        replace: replaced,
        matches,
    }
}

/// Group name by index; unnamed groups are reported by their number, as on every other engine.
fn group_names(regex: &Regex) -> Vec<String> {
    regex
        .capture_names()
        .enumerate()
        .map(|(i, name)| name.map_or_else(|| i.to_string(), str::to_owned))
        .collect()
}

fn build_match(
    caps: &Captures<'_>,
    names: &[String],
    offsets: &Utf16Offsets,
    show_captures: bool,
) -> MatchResult {
    let whole = caps.get(0).expect("group 0 always participates in a match");
    let (index, length) = offsets.span(whole.start(), whole.end());
    let value = whole.as_str().to_owned();

    let groups = (1..caps.len())
        // A group that did not participate in this match is omitted, as on api-python and api-java.
        .filter_map(|i| caps.get(i).map(|m| (i, m)))
        .map(|(i, m)| {
            let (index, length) = offsets.span(m.start(), m.end());
            let value = m.as_str().to_owned();
            GroupResult {
                name: names[i].clone(),
                index,
                length,
                captures: show_captures.then(|| single_capture(index, length, &value)),
                value,
            }
        })
        .collect();

    MatchResult {
        name: "0".into(),
        index,
        length,
        captures: show_captures.then(|| single_capture(index, length, &value)),
        value,
        groups,
    }
}

/// The crate keeps only the last capture of a repeated group, so `features.captures` is
/// `single` and each capture array has exactly one element.
fn single_capture(index: usize, length: usize, value: &str) -> Vec<CaptureResult> {
    vec![CaptureResult {
        index,
        length,
        value: value.to_owned(),
    }]
}

/// Maps UTF-8 byte offsets of `text` to UTF-16 code-unit offsets.
struct Utf16Offsets(Vec<usize>);

impl Utf16Offsets {
    fn new(text: &str) -> Self {
        let mut table = vec![0; text.len() + 1];
        let mut units = 0;
        for (byte, ch) in text.char_indices() {
            table[byte] = units;
            units += ch.len_utf16();
        }
        table[text.len()] = units;
        Self(table)
    }

    /// `(index, length)` in UTF-16 code units. Matches on a `&str` always start and end on a
    /// char boundary, so both lookups hit populated entries.
    fn span(&self, start: usize, end: usize) -> (usize, usize) {
        let (s, e) = (self.0[start], self.0[end]);
        (s, e - s)
    }
}

/// Length of `value` in UTF-16 code units, the unit the contract's `maxLength` limits use on the
/// other engines and in the browser.
pub fn utf16_len(value: &str) -> usize {
    value.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_utf16_offsets_for_non_ascii_text() {
        let result = process(Some(r"\d+"), Some("é😀12"), None, 0);
        assert_eq!(result.matches.len(), 1);
        assert_eq!((result.matches[0].index, result.matches[0].length), (3, 2));
        assert_eq!(utf16_len("é😀12"), 5);
    }

    #[test]
    fn unsupported_syntax_is_an_error_not_a_panic() {
        for pattern in ["([", "(?=a)", r"(a)\1"] {
            let result = process(Some(pattern), Some("aa"), None, 0);
            assert!(result.error.is_some(), "{pattern}");
            assert!(result.matches.is_empty());
        }
    }

    #[test]
    fn names_groups_and_skips_non_participating_ones() {
        let result = process(
            Some(r"(?<y>\d{4})-(?P<m>\d{2})(x)?"),
            Some("2026-07"),
            None,
            0,
        );
        let names: Vec<_> = result.matches[0]
            .groups
            .iter()
            .map(|g| g.name.as_str())
            .collect();
        assert_eq!(names, ["y", "m"]);
    }

    #[test]
    fn replace_uses_native_template_syntax() {
        let result = process(
            Some(r"(\w+) (?<second>\w+)"),
            Some("hello world"),
            Some("${second} $1 $$"),
            0,
        );
        assert_eq!(result.replace.as_deref(), Some("world hello $"));
    }

    #[test]
    fn expired_deadline_is_reported_as_an_error() {
        let result = process_with_deadline(Some("a"), Some("aaa"), None, 0, Duration::ZERO);
        assert_eq!(result.error.as_deref(), Some(TIMEOUT_MESSAGE));
        assert!(result.matches.is_empty());
    }
}
