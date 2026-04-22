//! Fuzz-safety tests for `xtask check-layers`.
//!
//! RESEARCH §10.3 requires the layer linter to be fuzz-safe: malformed
//! Cargo.toml inputs MUST yield an `Err` (which the main loop demotes to a
//! soft violation), never a panic or an infinite hang. These tests exercise
//! the parser boundary (`cargo_toml::Manifest::from_str`) directly so a
//! regression in the crate is caught before it reaches `check_layers`.

use cargo_toml::Manifest;

#[test]
fn empty_string_does_not_panic() {
    // `Manifest::from_str("")` returns Ok or Err depending on the version;
    // the only property this test asserts is "does not panic".
    let _ = Manifest::from_str("");
}

#[test]
fn random_bytes_are_err_not_panic() {
    let result = Manifest::from_str("this is not TOML; random ~~~ garbage 0x00 0xFF ");
    assert!(result.is_err(), "random garbage must produce Err");
}

#[test]
fn truncated_toml_is_err_not_panic() {
    // Missing closing bracket on a table header.
    let result = Manifest::from_str("[package");
    assert!(result.is_err(), "truncated TOML must produce Err");
}

#[test]
fn missing_package_section_is_tolerated() {
    // A manifest with `[workspace]` but no `[package]` is valid — that's
    // the shape every cargo virtual workspace root uses.
    let result = Manifest::from_str("[workspace]\nmembers = []\n");
    assert!(
        result.is_ok(),
        "virtual workspace manifest must parse: {:?}",
        result.err()
    );
    let manifest = result.expect("parsed");
    assert!(
        manifest.package.is_none(),
        "virtual manifest has no package"
    );
    assert!(
        manifest.workspace.is_some(),
        "virtual manifest must have workspace"
    );
}

#[test]
fn deeply_nested_array_does_not_hang() {
    // Parser stack-safety smoke: 256 nested arrays completes quickly.
    let mut nested = String::from("v = ");
    nested.push_str(&"[".repeat(256));
    nested.push_str(&"]".repeat(256));
    nested.push('\n');
    // Whether this parses or errors is not the property under test — the
    // property is "the call returns within test-runner wall-clock".
    let _ = Manifest::from_str(&nested);
}

#[test]
fn binary_payload_is_err_not_panic() {
    // Feed raw non-UTF8-adjacent bytes via `from_slice` to exercise the
    // byte-level entry point. `from_slice` exists alongside `from_str`.
    let bytes: [u8; 16] = [
        0x00, 0x01, 0x02, 0x03, 0xFF, 0xFE, 0xFD, 0xFC, 0xDE, 0xAD, 0xBE, 0xEF, 0xCA, 0xFE, 0xBA,
        0xBE,
    ];
    let result = Manifest::from_slice(&bytes);
    assert!(result.is_err(), "binary garbage must produce Err");
}
