//! Controls for the OIB-3 source scan.
//!
//! Each control gives the scan a source that uses, disguises or merely names a
//! forbidden token, so a scanner that stopped noticing one of them fails here
//! rather than passing the live tree check vacuously. The live walk of the
//! reference crate stays in `workspace_reference_boundary.rs`; these are the
//! in-memory cases it relies on, kept beside the scanner they exercise.

use googletest::prelude::*;
use rstest::rstest;

use super::{ReferenceFile, scan, violations};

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
#[case::option_env_macro("const V: Option<&str> = option_env!(\"HOME\");", "option_env!")]
#[case::spaced_include("fn f() { include ! (\"../x.rs\"); }", "include!")]
#[case::spaced_path("#[ path = \"../../src/lib.rs\"] mod plan;", "#[path")]
#[case::split_across_lines("const T: &str = include\n!(\"x\");", "include!")]
fn forbidden_inclusions_are_reported(#[case] source: &str, #[case] token: &str) {
    let finding = scan(source).join("; ");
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
    let finding = scan(source).join("; ");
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
    let finding = scan(source).join("; ");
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
    let finding = scan(source).join("; ");
    assert!(
        finding.contains("include_str!"),
        "Rust block comments nest, so the inner `*/` must not close the outer one: {finding:?}"
    );
}

/// OIB-3 control: a block comment separates the tokens on either side.
///
/// A comment is whitespace in Rust, so `return/* c */include_str!` is two
/// tokens. Removing the comment without a placeholder would compact them into
/// `returninclude_str` and hide the macro name from the identifier scan.
#[test]
fn a_block_comment_separates_adjacent_tokens() {
    let source = concat!(
        "fn data() -> &'static str { ",
        "return/* token separator */include_str!(\"external.txt\"); }\n",
    );
    let finding = scan(source).join("; ");
    assert!(
        finding.contains("include_str!"),
        "a block comment must separate the tokens around it: {finding:?}"
    );
}

/// OIB-3 control: a lifetime apostrophe is not a character literal.
#[test]
fn a_lifetime_does_not_swallow_the_rest_of_the_file() {
    let source = concat!(
        "type T = &'static str; const S: &str = \"x' //\"; ",
        "const U: &str = include_str!(\"x\");\n",
    );
    let finding = scan(source).join("; ");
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
    let finding = scan(source).join("; ");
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
    let finding = scan(source).join("; ");
    assert!(
        finding.contains("#[path"),
        "a module path attribute nested in cfg_attr must be rejected: {finding:?}"
    );
}

/// OIB-3 control: multibyte characters before an attribute do not move it.
///
/// The compacted text's offsets are byte offsets, so a prefix of multibyte
/// characters would push a character-counted finding onto a later line.
#[test]
fn a_multibyte_prefix_does_not_move_a_path_finding() {
    let source = concat!(
        "const αααααααααα: () = ();\n",
        "#[path = \"x\"]\n",
        "mod imported;\n",
    );
    let finding = scan(source).join("; ");
    assert!(
        finding.contains("#[path at line 2"),
        "a multibyte prefix must not move the reported line: {finding:?}"
    );
}

/// OIB-3 control: an ordinary `path` binding is not an attribute.
///
/// The attribute search is confined to bracketed attribute groups, so a local
/// variable called `path` must not be reported as one.
#[test]
fn a_path_binding_is_not_an_attribute() {
    let source = "fn f() { let path = 1; let _ = path; }\n";
    assert_that!(scan(source), is_empty());
}

/// OIB-3 control: a renamed import of a forbidden macro is reported.
///
/// Rust imports a macro and a module of the same name through one `use`, so
/// `use std::include as copy_source;` puts the built-in in scope as
/// `copy_source!`. The call site names only the alias, so the finding has to
/// come from the import.
#[test]
fn an_aliased_inclusion_macro_is_reported() {
    let source = concat!(
        "use std::include as copy_source;\n",
        "fn f() { copy_source!(\"external.rs\"); }\n",
    );
    let finding = scan(source).join("; ");
    assert!(
        finding.contains("include!"),
        "a renamed import of `include!` must be rejected: {finding:?}"
    );
}

/// OIB-3 control: an aliased `include_str!` inside a brace import is reported.
#[test]
fn an_aliased_string_macro_is_reported() {
    let source = concat!(
        "use std::{include_str as read};\n",
        "const T: &str = read!(\"x\");\n",
    );
    let finding = scan(source).join("; ");
    assert!(
        finding.contains("include_str!"),
        "a renamed import of `include_str!` must be rejected: {finding:?}"
    );
}

/// OIB-3 control: a macro argument naming a forbidden macro is reported.
///
/// A macro can pass a macro path through an argument, so the built-in need not
/// be followed by `!` at the point it is named.
#[test]
fn a_macro_path_argument_is_reported() {
    let source = "fn f() { invoke!(std::include_bytes); }\n";
    let finding = scan(source).join("; ");
    assert!(
        finding.contains("include_bytes!"),
        "a macro path argument naming a built-in must be rejected: {finding:?}"
    );
}

/// OIB-3 control: a token spelled inside a string literal is not code.
///
/// The scan blanks literal contents, so a diagnostic string that *names* a
/// forbidden macro is not mistaken for a use of it.
#[test]
fn a_token_in_a_string_is_accepted() {
    let source = "const S: &str = \"include_str!(\\\"x\\\")\";\n";
    assert_that!(scan(source), is_empty());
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
    assert_that!(scan(source), is_empty());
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
    assert_that!(scan(source), is_empty());
}

/// OIB-3 control: a token at column one is reported on its own line.
///
/// Counting `lines()` before the offset drops the empty tail of a prefix that
/// ends with a newline, so this token would be reported one line too early.
#[test]
fn a_token_at_the_start_of_a_line_reports_that_line() {
    let source = "const T: &str =\ninclude_str!(\"x\");\n";
    let finding = scan(source).join("; ");
    assert!(
        finding.contains("include_str! at line 2"),
        "a token at column one of line 2 must be reported on line 2: {finding:?}"
    );
}

/// OIB-3 control: a forbidden token in code after a comment is still caught.
#[test]
fn a_token_after_a_comment_is_still_reported() {
    let source = "// an innocent comment\nconst T: &str = include_str!(\"x\");\n";
    let finding = scan(source).join("; ");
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
    let violations = violations(&files);
    assert!(
        violations
            .iter()
            .any(|violation| violation.starts_with("nested/mod.rs: include_str!")),
        "the violation must name the file and the token: {violations:?}"
    );
}
