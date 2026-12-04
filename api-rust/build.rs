//! Build-time inputs that the binary embeds.
//!
//! 1. The canonical OpenAPI document, converted from YAML to JSON, served unchanged at
//!    `GET /openapi/v1.json`. The contract allows "this document (or an identical copy)", and
//!    embedding the canonical file means the served spec can never drift from it.
//! 2. The `rustc` and `regex` crate versions, reported in `GET /api/capabilities` `runtime.framework`.

use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    let spec_path = manifest_dir.join("../docs/open-api/regex-tester-api.v1.yaml");
    println!("cargo:rerun-if-changed={}", spec_path.display());
    let yaml = fs::read_to_string(&spec_path).unwrap_or_else(|e| {
        panic!(
            "cannot read the canonical spec at {}: {e}",
            spec_path.display()
        )
    });
    let spec: serde_json::Value =
        serde_norway::from_str(&yaml).expect("canonical spec is not valid YAML");
    fs::write(
        out_dir.join("openapi.json"),
        serde_json::to_string_pretty(&spec).unwrap(),
    )
    .unwrap();

    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let rustc_version = Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.split_whitespace().nth(1).map(str::to_owned))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=RUSTC_VERSION={rustc_version}");

    let lock_path = manifest_dir.join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock_path.display());
    let regex_version = fs::read_to_string(&lock_path)
        .ok()
        .and_then(|lock| locked_version(&lock, "regex"))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=REGEX_CRATE_VERSION={regex_version}");
}

/// Finds `version = "..."` in the `[[package]]` entry whose name is exactly `name`.
fn locked_version(lock: &str, name: &str) -> Option<String> {
    let needle = format!("name = \"{name}\"");
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line.trim() == needle {
            let version = lines
                .next()?
                .trim()
                .strip_prefix("version = \"")?
                .strip_suffix('"')?;
            return Some(version.to_owned());
        }
    }
    None
}
