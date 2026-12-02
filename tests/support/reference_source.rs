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

/// The scan's own controls, kept beside the scanner so the boundary binary
/// stays within the file limit.
#[cfg(test)]
#[path = "reference_source/tests.rs"]
mod tests;

use std::error::Error;

use camino::Utf8Path;

/// The macro names OIB-3 forbids the reference's sources to mention.
///
/// The match is on the identifier alone, so it catches `include!("x.rs")`, the
/// same call spaced as `include ! ("x.rs")`, and a renamed import such as
/// `use std::include as copy_source;`, which puts the built-in in scope without
/// ever spelling a call to it. `env!` is included because a value read from the
/// build environment is a compile-time input the dependency graph does not
/// record, and `option_env!` reads the same environment with the same effect.
pub(super) const FORBIDDEN_NAMES: [&str; 5] = [
    "include",
    "include_str",
    "include_bytes",
    "env",
    "option_env",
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

/// Reports every forbidden name one source string uses, with its line.
///
/// Comments are removed before matching, because the crate's own documentation
/// has to *name* these tokens to state the boundary it obeys. A comment cannot
/// include a file, so counting one would make the rule stateable only by
/// breaking it. Line numbers are preserved by the removal, so a finding still
/// points at the line a reader will find it on.
///
/// Macro names are matched as identifier runs rather than as `name!`, because
/// Rust lets a macro be renamed by `use`: `use std::include as copy_source;`
/// followed by `copy_source!("x.rs")` includes a file while spelling none of the
/// call forms. The identifier run is the only place such an import has to name
/// the built-in. String and character literal contents are blanked rather than
/// copied, because a literal cannot include a file and a token spelled inside
/// one is text, not code.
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
/// scan("use std::include as copy;")
/// // ["include! at line 1"]
/// scan("//! forbids include!(\"x.rs\")\n")
/// // []
/// ```
pub(super) fn scan(source: &str) -> Vec<String> {
    let code = lexer::strip_comments(source);
    let mut found = named_macros(&code);
    // The attribute search needs the whitespace-free text, because the key and
    // its `=` may be separated by any amount of it: `#[ path = "x.rs" ]`.
    let compact: String = code
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    if let Some(offset) = path_attribute_offset(&compact) {
        found.push(format!(
            "#[path at line {}",
            line_of(&code, compact_source_offset(&code, offset))
        ));
    }
    found
}

/// Reports every forbidden macro name one code string mentions, with its line.
fn named_macros(code: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut start = None;
    for (offset, character) in code.char_indices() {
        if is_identifier_character(character) {
            start.get_or_insert(offset);
        } else if let Some(begin) = start.take() {
            record_name(code, begin, offset, &mut found);
        }
    }
    if let Some(begin) = start {
        record_name(code, begin, code.len(), &mut found);
    }
    found
}

/// Whether `character` continues a Rust identifier.
///
/// A Unicode letter or digit cannot occur in a forbidden name, but treating one
/// as part of the run keeps `éinclude` from being read as `include`.
fn is_identifier_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Appends a finding when the run `code[begin..end]` names a forbidden macro.
fn record_name(code: &str, begin: usize, end: usize, found: &mut Vec<String>) {
    let Some(run) = code.get(begin..end) else {
        return;
    };
    if FORBIDDEN_NAMES.contains(&run) {
        found.push(format!("{run}! at line {}", line_of(code, begin)));
    }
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

/// The byte offset in `code` of the compacted byte at `position`.
///
/// `position` comes from `str::find` on the compacted text, so it counts bytes,
/// not characters. Accumulating each kept character's UTF-8 length keeps the
/// two units aligned; counting characters would move a finding past every
/// multibyte character before it.
fn compact_source_offset(code: &str, position: usize) -> usize {
    let mut compact_bytes = 0;
    for (offset, character) in code.char_indices() {
        if character.is_whitespace() {
            continue;
        }
        if compact_bytes == position {
            return offset;
        }
        compact_bytes += character.len_utf8();
    }
    code.len()
}

/// The one-based line number `offset` falls on.
///
/// The count is of newline characters before the offset, not of `lines()`: a
/// prefix that ends with a newline has no further line in that iterator, so a
/// token at the start of a line would be reported one line too early.
fn line_of(code: &str, offset: usize) -> usize {
    code.get(..offset).map_or(1, |prefix| {
        prefix.bytes().filter(|byte| *byte == b'\n').count() + 1
    })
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
