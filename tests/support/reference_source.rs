//! OIB-3: the reference crate reaches no file outside itself at compile time.
//!
//! The independence boundary is a claim about what the crate can *see*. Its
//! dependency tables are one half, checked from Cargo's metadata; this module is
//! the other half, checked from the crate's own source text. `include!`,
//! `include_str!`, `include_bytes!`, `#[path]` and `env!` each let a compiler
//! read something the dependency graph does not describe, so any of them could
//! pull production code or a specification file into the oracle without leaving
//! an edge for metadata to show.
//!
//! The scan is a pure function over source text, so it is exercised against
//! strings that *do* use each token as well as against the live crate. A scanner
//! that silently matched nothing would pass the live check vacuously; the
//! controls below are what rule that out. [`lexer`] removes comments and blanks
//! literal contents, so prose and data cannot be mistaken for a use.

#[path = "reference_source/lexer.rs"]
mod lexer;

use std::error::Error;

use camino::Utf8Path;

/// The macro and attribute names OIB-3 forbids in the reference's sources.
///
/// Each is the name alone, without a trailing `!` or bracket, so the matcher
/// catches `include!`, `include_str!`, `include_bytes!` and a
/// `#[path = "..."]` attribute alike. `env!` is included because a value read
/// from the build environment is a compile-time input the dependency graph does
/// not record.
pub(super) const FORBIDDEN_TOKENS: [&str; 5] = [
    "include!",
    "include_str!",
    "include_bytes!",
    "#[path",
    "env!",
];

/// One reference source file, read from the crate's tree.
#[derive(Clone, Debug)]
pub(super) struct ReferenceFile {
    /// The file's path, relative to the crate's `src` directory.
    pub(super) path: camino::Utf8PathBuf,
    /// The file's own text.
    pub(super) source: String,
}

/// Reads every Rust source file beneath a repository-relative directory.
///
/// The walk is recursive, for the same reason the kernel boundary's is: a rule
/// that reached only one directory would be defeated by adding a subdirectory.
///
/// # Errors
///
/// Returns an error when the directory or a file cannot be read, so an
/// unreadable crate fails the check rather than passing it with no files.
pub(super) fn files_under(directory: &Utf8Path) -> Result<Vec<ReferenceFile>, Box<dyn Error>> {
    let root = cap_std::fs_utf8::Dir::open_ambient_dir(
        env!("CARGO_MANIFEST_DIR"),
        cap_std::ambient_authority(),
    )?;
    let mut files = Vec::new();
    collect(&root.open_dir(directory)?, Utf8Path::new(""), &mut files)?;
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

/// Reads every Rust source file beneath one open directory.
fn collect(
    directory: &cap_std::fs_utf8::Dir,
    prefix: &Utf8Path,
    files: &mut Vec<ReferenceFile>,
) -> std::io::Result<()> {
    for listing in directory.read_dir(".")? {
        let entry = listing?;
        let name = entry.file_name()?;
        let path = prefix.join(&name);
        if entry.file_type()?.is_dir() {
            collect(&directory.open_dir(&name)?, &path, files)?;
        } else if has_rust_extension(&name) {
            files.push(ReferenceFile {
                source: directory.read_to_string(&name)?,
                path,
            });
        }
    }
    Ok(())
}

/// Reports whether `name` carries the extension Rust compiles.
fn has_rust_extension(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("rs"))
}

/// Reports every forbidden token one source string uses, with its line.
///
/// Comments are removed before matching, because the crate's own documentation
/// has to *name* these tokens to state the boundary it obeys. A comment cannot
/// include a file, so counting one would make the rule stateable only by
/// breaking it. Line numbers are preserved by the removal, so a finding still
/// points at the line a reader will find it on.
///
/// Matching ignores whitespace between a name and its `!` or bracket, because
/// Rust does: `include ! ("x.rs")` is the same macro call as `include!("x.rs")`,
/// and a contiguous-text matcher would let it through. String and character
/// literal contents are blanked rather than copied, because a literal cannot
/// include a file and a token spelled inside one is text, not code. Line
/// numbers survive both the comment removal and the blanking.
///
/// A `path` attribute is matched inside attribute brackets, not by position in
/// a list, so `#[path = "…"]` and the `path = "…"` key a `cfg_attr` carries are
/// both found and an ordinary `let path = …` binding is not.
///
/// ```text
/// scan("fn f() { include!(\"x.rs\"); }")
/// // ["include! at line 1"]
/// scan("fn f() { include ! (\"x.rs\"); }")
/// // ["include! at line 1"]
/// scan("//! forbids include!(\"x.rs\")\n")
/// // []
/// ```
pub(super) fn scan(source: &str) -> Vec<String> {
    let code = lexer::strip_comments(source);
    // Whitespace is removed from the whole text, not from one line at a time,
    // because Rust lets a macro name and its `!` sit on different lines:
    // `include\n!` is the same call as `include!`.
    let compact: String = code
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let mut found = Vec::new();
    for token in FORBIDDEN_TOKENS {
        let offset = if token == "#[path" {
            path_attribute_offset(&compact)
        } else {
            let needle: String = token.chars().filter(|c| !c.is_whitespace()).collect();
            compact.find(&needle)
        };
        if let Some(found_offset) = offset {
            found.push(format!(
                "{token} at line {}",
                line_of(&code, compact_source_offset(&code, found_offset))
            ));
        }
    }
    found
}

/// The offset of a `path = "…"` key inside an attribute, if any.
///
/// Both the outer form `#[path = "…"]` and the wrapper form
/// `#[cfg_attr(pred, path = "…")]` carry the key inside attribute brackets, so
/// the search follows `#`, an optional `!`, and a bracketed group rather than
/// looking for one spelling. Searching only inside an attribute is what keeps
/// an ordinary `let path = …` binding out of the findings.
fn path_attribute_offset(compact: &str) -> Option<usize> {
    let mut cursor = 0;
    while cursor < compact.len() {
        let rest = compact.get(cursor..)?;
        let hash = rest.find('#')?;
        let mut after = cursor + hash + 1;
        if compact.get(after..)?.starts_with('!') {
            after += 1;
        }
        if compact.get(after..)?.starts_with('[') {
            let end = attribute_end(compact, after)?;
            if let Some(found) = compact.get(after..end)?.find("path=") {
                return Some(after + found);
            }
            cursor = end;
        } else {
            cursor = after;
        }
    }
    None
}

/// The offset just past the `]` that closes the `[` at `open`.
fn attribute_end(compact: &str, open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (offset, character) in compact.get(open..)?.char_indices() {
        if character == '[' {
            depth += 1;
        } else if character == ']' {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(open + offset + 1);
            }
        }
    }
    None
}

/// The byte offset in `code` that the `position`-th compacted character came from.
fn compact_source_offset(code: &str, position: usize) -> usize {
    let mut seen = 0;
    for (offset, character) in code.char_indices() {
        if character.is_whitespace() {
            continue;
        }
        if seen == position {
            return offset;
        }
        seen += 1;
    }
    code.len()
}

/// The one-based line number `offset` falls on.
fn line_of(code: &str, offset: usize) -> usize {
    code.get(..offset)
        .map_or(1, |prefix| prefix.lines().count().max(1))
}

/// Returns every file whose source uses a forbidden token.
pub(super) fn violations(files: &[ReferenceFile]) -> Vec<String> {
    files
        .iter()
        .flat_map(|file| {
            scan(&file.source)
                .into_iter()
                .map(move |finding| format!("{}: {finding}", file.path))
        })
        .collect()
}
