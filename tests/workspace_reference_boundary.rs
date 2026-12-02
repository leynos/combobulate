//! The oracle independence boundary: OIB-1 to OIB-3.
//!
//! `crates/combobulate-reference` is an independent evaluator of the semantic
//! contracts. Its value is entirely in its *not* sharing code with the routes it
//! judges, so the boundary is checked rather than assumed. Each rule is a pure
//! predicate over Cargo's metadata or over the crate's source text, exercised
//! against the live workspace and against canned fixtures that would otherwise
//! let the rule pass vacuously.
//!
//! The checks live in their own binary rather than beside the kernel and
//! workspace boundaries because they answer a different question, and because
//! `tests/workspace_boundaries.rs` would otherwise pass the repository's file
//! length limit. The binary runs Cargo through the same offline, lockfile-pinned
//! routing, so it joins the `nested-cargo` group in `.config/nextest.toml`.
//!
//! OIB-4 — that a `Verdict` can only be produced by `evaluate` — is discharged by
//! Rust's own privacy rule (AXIOM-2) rather than by a test, because a test for it
//! would only be testing the compiler.

use std::error::Error;

use googletest::prelude::*;
use rstest::rstest;

/// Live Cargo reads and the predicates over its declared graph.
///
/// The module is shared with `workspace_boundaries.rs`, which needs the tree and
/// command half this file does not; those items are dead code here and live
/// there. `expect` rather than `allow` so the exception fails loudly once the
/// last unused item is gone and the declaration can be retired.
#[expect(
    dead_code,
    reason = "the shared support module serves two test binaries"
)]
#[path = "support/live_cargo.rs"]
mod cargo;

/// The OIB-3 source scan for the reference crate.
#[path = "support/reference_source.rs"]
mod reference_source;

use cargo::metadata::{FACADE, KERNEL, REFERENCE};
use reference_source::ReferenceFile;

/// OIB-1: the reference crate declares no dependency of any kind.
///
/// The oracle's independence is a compiler fact only if the crate cannot name
/// anything: a normal edge to the kernel would let the shared faulty body into
/// the expected side, and a build edge would run host code while producing it.
#[test]
fn reference_declares_no_dependency() -> Result<(), Box<dyn Error>> {
    let metadata = cargo::live_metadata()?;
    assert_that!(
        cargo::metadata::package_names(&metadata),
        contains(eq(REFERENCE)),
        "the reference crate must be a declared package for this check to mean anything"
    );
    assert_that!(
        cargo::metadata::dependency_names(&metadata, REFERENCE),
        is_empty(),
        "the reference crate must declare no dependency of any kind"
    );
    Ok(())
}

/// OIB-1 non-vacuity: the predicate reports a declared edge.
#[rstest]
#[case::reference_depends_on_kernel(
    include_str!("fixtures/cargo/reference-depends-on-kernel.json"),
    REFERENCE,
    KERNEL
)]
#[case::facade_normal_depends_on_reference(
    include_str!("fixtures/cargo/facade-normal-depends-on-reference.json"),
    FACADE,
    REFERENCE
)]
fn dependency_names_are_reported(
    #[case] fixture: &str,
    #[case] package: &str,
    #[case] expected: &str,
) {
    let metadata =
        cargo::metadata::parse_metadata(fixture).expect("the metadata fixture must parse");
    assert_that!(
        cargo::metadata::dependency_names(&metadata, package),
        contains(eq(expected)),
        "{package} declares a {expected} edge in the fixture, so the lookup must see it"
    );
}

/// OIB-2: every edge naming the reference comes from the root, with kind `dev`.
///
/// A shipped crate reaching the reference would let production code and the
/// oracle share a body, and a normal or build edge from the root would put the
/// oracle inside the shipped closure again. The dev edge is the one the replay
/// itself uses.
#[test]
fn only_the_root_dev_depends_on_reference() -> Result<(), Box<dyn Error>> {
    let metadata = cargo::live_metadata()?;
    assert_that!(
        cargo::metadata::reference_edges(&metadata),
        eq(&[(FACADE.to_owned(), Some("dev".to_owned()))]),
        "the reference crate must be reachable only from the root package's dev-dependencies"
    );
    Ok(())
}

/// OIB-2 non-vacuity: a normal edge to the reference is reported with its kind.
///
/// The live check passes only because the single edge is a dev one. This
/// control shows the projection would have said otherwise if the root manifest
/// declared a normal edge, which is the shape a later contributor could add by
/// mistake.
#[test]
fn reference_edges_are_reported() {
    let metadata = cargo::metadata::parse_metadata(include_str!(
        "fixtures/cargo/facade-normal-depends-on-reference.json"
    ))
    .expect("the metadata fixture must parse");
    assert_eq!(
        cargo::metadata::reference_edges(&metadata),
        [(FACADE.to_owned(), None)],
        "a normal edge from the root to the reference must be reported as such"
    );
}

/// OIB-1: the reference crate has no build script or build dependency.
///
/// A build script runs host code before the crate is compiled, so a crate that
/// could not name production code at run time could still read it while being
/// built. The manifest is parsed rather than searched, because a comment that
/// *names* the forbidden keys is not a declaration of them, and a substring
/// check cannot tell the two apart.
#[test]
fn reference_has_no_build_script() -> Result<(), Box<dyn Error>> {
    let root = cap_std::fs_utf8::Dir::open_ambient_dir(
        camino::Utf8Path::new(env!("CARGO_MANIFEST_DIR")),
        cap_std::ambient_authority(),
    )?;
    let manifest_text = root.read_to_string("crates/combobulate-reference/Cargo.toml")?;
    let manifest: toml::Value = toml::from_str(&manifest_text)?;
    let carries_build_script = root.exists("crates/combobulate-reference/build.rs");
    assert_manifest_declares_no_build(&manifest, &manifest_text, carries_build_script);
    Ok(())
}

/// Asserts the parsed manifest declares no build script and no build dependency.
///
/// The assertion lives here rather than in the test so the test can stay a
/// `Result` function: asserting inside one is denied outright, because a panic
/// in a fallible function hides which failure the `Result` was for.
fn assert_manifest_declares_no_build(
    manifest: &toml::Value,
    manifest_text: &str,
    carries_build_script: bool,
) {
    let has_build_table = manifest.get("build-dependencies").is_some();
    let has_build_key = manifest
        .get("package")
        .and_then(|package| package.get("build"))
        .is_some();
    assert!(
        !has_build_key,
        "the reference manifest must not set a `build` key: {manifest_text}"
    );
    assert!(
        !has_build_table,
        "the reference manifest must not declare build-dependencies: {manifest_text}"
    );
    assert!(
        !carries_build_script,
        "the reference crate must not carry a build.rs"
    );
}

/// OIB-3: the reference reaches no file outside itself at compile time.
#[test]
fn reference_includes_nothing_outside_itself() -> Result<(), Box<dyn Error>> {
    let files =
        reference_source::files_under(camino::Utf8Path::new("crates/combobulate-reference/src"))?;
    assert_scanned_sources_are_clean(&files);
    Ok(())
}

/// Asserts the scan read something and found no forbidden token in it.
fn assert_scanned_sources_are_clean(files: &[ReferenceFile]) {
    assert!(
        !files.is_empty(),
        "the scan must read the crate's sources, or it would pass vacuously"
    );
    assert_that!(reference_source::violations(files), is_empty());
}

/// OIB-3 non-vacuity: each forbidden token is caught in an in-memory source.
#[rstest]
#[case::include("fn f() { include!(\"../x.rs\"); }", "include!")]
#[case::include_str("const T: &str = include_str!(\"/etc/hosts\");", "include_str!")]
#[case::include_bytes(
    "const B: &[u8] = include_bytes!(\"../../src/lib.rs\");",
    "include_bytes!"
)]
#[case::path_attribute("#[path = \"../../src/plan/mod.rs\"] mod plan;", "#[path")]
#[case::env_macro("const V: &str = env!(\"HOME\");", "env!")]
#[case::spaced_include("fn f() { include ! (\"../x.rs\"); }", "include!")]
#[case::spaced_path("#[ path = \"../../src/lib.rs\"] mod plan;", "#[path")]
#[case::split_across_lines("const T: &str = include\n!(\"x\");", "include!")]
fn forbidden_inclusions_are_reported(#[case] source: &str, #[case] token: &str) {
    let finding = reference_source::scan(source).join("; ");
    assert!(
        finding.contains(token),
        "the scan must reject {token}, got {finding:?}"
    );
}

/// OIB-3 control: a `//` inside a string must not hide a later inclusion.
///
/// A comment stripper that scanned for `//` without tracking string literals
/// would blank the rest of this line and lose the `include!` after it.
#[test]
fn a_url_in_a_string_does_not_hide_an_inclusion() {
    let source = concat!(
        "const URL: &str = \"https://example.invalid/a\"; ",
        "const T: &str = include_str!(\"x\");\n",
    );
    let finding = reference_source::scan(source).join("; ");
    assert!(
        finding.contains("include_str!"),
        "a `//` inside a string literal must not be read as a comment: {finding:?}"
    );
}

/// OIB-3 control: a raw string's inner quote must not end the literal.
///
/// A lexer that ends a quoted literal at its first `"` would read the rest of
/// this raw string as syntax, take its `//` as a comment, and lose the
/// `include_str!` after it.
#[test]
fn a_raw_string_does_not_hide_an_inclusion() {
    let source = concat!(
        "const S: &str = r#\"hello \" // still a string\"#; ",
        "const T: &str = include_str!(\"x\");\n",
    );
    let finding = reference_source::scan(source).join("; ");
    assert!(
        finding.contains("include_str!"),
        "a raw string's inner quote must not end the literal: {finding:?}"
    );
}

/// OIB-3 control: a nested block comment must not end at the inner `*/`.
#[test]
fn a_nested_block_comment_does_not_hide_an_inclusion() {
    let source = concat!(
        "/* /* inner */ // */ ",
        "const T: &str = include_str!(\"x\");\n",
    );
    let finding = reference_source::scan(source).join("; ");
    assert!(
        finding.contains("include_str!"),
        "Rust block comments nest, so the inner `*/` must not close the outer one: {finding:?}"
    );
}

/// OIB-3 control: a lifetime apostrophe is not a character literal.
#[test]
fn a_lifetime_does_not_swallow_the_rest_of_the_file() {
    let source = concat!(
        "type T = &'static str; const S: &str = \"x' //\"; ",
        "const U: &str = include_str!(\"x\");\n",
    );
    let finding = reference_source::scan(source).join("; ");
    assert!(
        finding.contains("include_str!"),
        "a lifetime such as `'static` must not open a character literal: {finding:?}"
    );
}

/// OIB-3 control: an escaped apostrophe is part of a character literal.
///
/// A scanner that ended `'\''` at the escaped quote would read the closing
/// quote as the start of a new literal, take a later `"` as an opening string,
/// and then read a `//` inside that supposed string as a comment, losing the
/// inclusion after it.
#[test]
fn an_escaped_apostrophe_does_not_hide_an_inclusion() {
    let source = concat!(
        "fn f() { '\\''; '\"'; let _ = \"x' //\"; ",
        "let _ = include_str!(\"x\"); }\n",
    );
    let finding = reference_source::scan(source).join("; ");
    assert!(
        finding.contains("include_str!"),
        "an escaped apostrophe must close only the literal it belongs to: {finding:?}"
    );
}

/// OIB-3 control: a `cfg_attr` wrapper carries the same `path` attribute.
///
/// The attribute is spelled `path = "…"` inside the wrapper rather than
/// `#[path = "…"]` on its own, so a matcher that knew only the outer spelling
/// would let a module redirect go.
#[test]
fn a_cfg_attr_path_is_reported() {
    let source = concat!(
        "#[cfg_attr(all(), path = \"../../../src/plan/mod.rs\")] ",
        "mod imported;\n",
    );
    let finding = reference_source::scan(source).join("; ");
    assert!(
        finding.contains("#[path"),
        "a module path attribute nested in cfg_attr must be rejected: {finding:?}"
    );
}

/// OIB-3 control: an ordinary `path` binding is not an attribute.
///
/// The attribute search is confined to bracketed attribute groups, so a local
/// variable called `path` must not be reported as one.
#[test]
fn a_path_binding_is_not_an_attribute() {
    let source = "fn f() { let path = 1; let _ = path; }\n";
    assert_that!(reference_source::scan(source), is_empty());
}

/// OIB-3 control: a token spelled inside a string literal is not code.
///
/// The scan blanks literal contents, so a diagnostic string that *names* a
/// forbidden macro is not mistaken for a use of it.
#[test]
fn a_token_in_a_string_is_accepted() {
    let source = "const S: &str = \"include_str!(\\\"x\\\")\";\n";
    assert_that!(reference_source::scan(source), is_empty());
}

/// OIB-3 control: ordinary reference code with none of the tokens is accepted.
///
/// The crate writes names that merely share a prefix — `included`, `inclusive` —
/// and a scan that matched those would make the real check impossible to
/// satisfy.
#[test]
fn ordinary_source_is_accepted() {
    let source = concat!(
        "//! included in the crate root by `mod`; inclusive bounds are ordinary.\n",
        "pub fn inclusive(range_end: usize) -> usize { range_end }\n",
    );
    assert_that!(reference_source::scan(source), is_empty());
}

/// OIB-3 control: a forbidden token inside a comment is documentation, not use.
///
/// The crate states the boundary it obeys, so its own documentation must name
/// every forbidden token. A scanner that counted those would make the rule
/// impossible to document and therefore to maintain.
#[test]
fn documentation_naming_a_token_is_accepted() {
    let source = concat!(
        "//! This crate forbids `include!(\"x.rs\")`, `include_str!`, ",
        "`include_bytes!`, `#[path]` and `env!`.\n",
        "const N: usize = 1;\n",
    );
    assert_that!(reference_source::scan(source), is_empty());
}

/// OIB-3 control: a forbidden token in code after a comment is still caught.
#[test]
fn a_token_after_a_comment_is_still_reported() {
    let source = "// an innocent comment\nconst T: &str = include_str!(\"x\");\n";
    let finding = reference_source::scan(source).join("; ");
    assert!(
        finding.contains("include_str! at line 2"),
        "the scan must keep scanning code on the line after a comment: {finding:?}"
    );
}

/// OIB-3: a file that does use a token is named by the tree-level scan.
#[test]
fn the_tree_scan_names_the_offending_file() {
    let files = [ReferenceFile {
        path: camino::Utf8PathBuf::from("nested/mod.rs"),
        source: "const T: &str = include_str!(\"../../spec/examples.json\");".to_owned(),
    }];
    let violations = reference_source::violations(&files);
    assert!(
        violations
            .iter()
            .any(|violation| violation.starts_with("nested/mod.rs: include_str!")),
        "the violation must name the file and the token: {violations:?}"
    );
}
