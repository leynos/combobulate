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
//! controls below are what rule that out.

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
/// and a contiguous-text matcher would let it through. Matching is otherwise
/// textual rather than syntactic, because an inclusion inside a macro body or a
/// nested module is still an inclusion.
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
    let mut found = Vec::new();
    for (index, line) in strip_comments(source).lines().enumerate() {
        let compact: String = line
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        for token in FORBIDDEN_TOKENS {
            let needle: String = token.chars().filter(|c| !c.is_whitespace()).collect();
            if compact.contains(&needle) {
                found.push(format!("{token} at line {}", index + 1));
            }
        }
    }
    found
}

/// Removes line comments and block comments, preserving the line structure.
///
/// Block comments are blanked rather than deleted so that a token after one on
/// the same line is still scanned, and so every remaining token keeps its
/// original line number.
fn strip_comments(source: &str) -> String {
    let mut code = String::with_capacity(source.len());
    let mut characters = source.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '/' if characters.peek() == Some(&'/') => {
                consume_line_comment(&mut characters, &mut code);
            }
            '/' if characters.peek() == Some(&'*') => {
                characters.next();
                consume_block_comment(&mut characters, &mut code);
            }
            other => code.push(other),
        }
    }
    code
}

/// Consumes a line comment, keeping the newline that ends it.
///
/// The newline is what keeps every following token on its original line.
fn consume_line_comment(
    characters: &mut std::iter::Peekable<std::str::Chars<'_>>,
    code: &mut String,
) {
    for skipped in characters.by_ref() {
        if skipped == '\n' {
            code.push('\n');
            return;
        }
    }
}

/// Consumes a block comment, keeping each newline inside it.
fn consume_block_comment(
    characters: &mut std::iter::Peekable<std::str::Chars<'_>>,
    code: &mut String,
) {
    let mut previous = '\0';
    for skipped in characters.by_ref() {
        if previous == '*' && skipped == '/' {
            return;
        }
        if skipped == '\n' {
            code.push('\n');
        }
        previous = skipped;
    }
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
