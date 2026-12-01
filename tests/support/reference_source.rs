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
    let code = strip_comments(source);
    // Whitespace is removed from the whole text, not from one line at a time,
    // because Rust lets a macro name and its `!` sit on different lines:
    // `include\n!` is the same call as `include!`.
    let compact: String = code
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let mut found = Vec::new();
    for token in FORBIDDEN_TOKENS {
        let needle: String = token.chars().filter(|c| !c.is_whitespace()).collect();
        if let Some(offset) = compact.find(&needle) {
            found.push(format!(
                "{token} at line {}",
                line_of(&code, compact_source_offset(&code, offset))
            ));
        }
    }
    found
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

/// Removes comments, leaving string and character literals untouched.
///
/// A `//` inside a string literal is part of the string, not the start of a
/// comment. Treating it as one would blank the rest of the line and could hide
/// an inclusion written after it, which is exactly what `"https://…"` followed
/// by an `include!` would do.
fn strip_comments(source: &str) -> String {
    let characters: Vec<char> = source.chars().collect();
    let mut code = String::with_capacity(source.len());
    let mut index = 0;
    while index < characters.len() {
        let Some(&character) = characters.get(index) else {
            break;
        };
        if let Some(end) = raw_string_end(&characters, index) {
            let literal: String = characters
                .get(index..end)
                .unwrap_or_default()
                .iter()
                .collect();
            code.push_str(&literal);
            index = end;
            continue;
        }
        match character {
            '"' => index = copy_quoted(&characters, index, &mut code, '"'),
            '\'' => {
                // A lifetime such as `'static` is not a literal, so the
                // apostrophe is ordinary punctuation.
                index = char_literal_end(&characters, index).unwrap_or_else(|| {
                    code.push(character);
                    index + 1
                });
            }
            '/' if characters.get(index + 1) == Some(&'/') => {
                index = consume_line_comment(&characters, index, &mut code);
            }
            '/' if characters.get(index + 1) == Some(&'*') => {
                index = consume_block_comment(&characters, index + 2, &mut code);
            }
            other => {
                code.push(other);
                index += 1;
            }
        }
    }
    code
}

/// The index just past a raw string starting at `index`, if one does.
///
/// A raw string has no escapes, so an inner `"` is ordinary text until the
/// closing `"` followed by the same number of `#` characters. Treating its first
/// inner quote as the end would leave the rest of the literal to be read as
/// syntax — and a `//` in it would then hide an inclusion after it.
fn raw_string_end(characters: &[char], index: usize) -> Option<usize> {
    let mut cursor = index;
    if characters.get(cursor) == Some(&'b') {
        cursor += 1;
    }
    if characters.get(cursor) != Some(&'r') {
        return None;
    }
    cursor += 1;
    let mut hashes = 0;
    while characters.get(cursor) == Some(&'#') {
        hashes += 1;
        cursor += 1;
    }
    if characters.get(cursor) != Some(&'"') {
        return None;
    }
    cursor += 1;
    while cursor < characters.len() {
        if characters.get(cursor) == Some(&'"') {
            let mut closing = 0;
            while characters.get(cursor + 1 + closing) == Some(&'#') {
                closing += 1;
            }
            if closing >= hashes {
                return Some(cursor + 1 + hashes);
            }
        }
        cursor += 1;
    }
    Some(characters.len())
}

/// Copies a quoted literal verbatim, returning the index after its close.
fn copy_quoted(characters: &[char], index: usize, code: &mut String, delimiter: char) -> usize {
    let mut cursor = index;
    code.push(characters.get(cursor).copied().unwrap_or(delimiter));
    cursor += 1;
    let mut escaped = false;
    while cursor < characters.len() {
        let Some(&character) = characters.get(cursor) else {
            break;
        };
        code.push(character);
        cursor += 1;
        if escaped {
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == delimiter {
            return cursor;
        }
    }
    cursor
}

/// Skips a line comment, returning the index after it and keeping its newline.
fn consume_line_comment(characters: &[char], index: usize, code: &mut String) -> usize {
    let mut cursor = index + 2;
    while cursor < characters.len() {
        if characters.get(cursor) == Some(&'\n') {
            code.push('\n');
            return cursor + 1;
        }
        cursor += 1;
    }
    cursor
}

/// Skips a block comment, returning the index after it and keeping newlines.
///
/// Rust block comments nest, so the scanner tracks a depth rather than stopping
/// at the first `*/`. An inner `//` inside a block comment is ordinary text and
/// must not hide an inclusion after the comment closes.
fn consume_block_comment(characters: &[char], index: usize, code: &mut String) -> usize {
    let mut cursor = index;
    let mut depth = 1_usize;
    let mut previous = '\0';
    while cursor < characters.len() {
        let Some(&character) = characters.get(cursor) else {
            break;
        };
        cursor += 1;
        if previous == '/' && character == '*' {
            depth += 1;
            previous = '\0';
            continue;
        }
        if previous == '*' && character == '/' {
            depth -= 1;
            if depth == 0 {
                return cursor;
            }
            previous = '\0';
            continue;
        }
        if character == '\n' {
            code.push('\n');
        }
        previous = character;
    }
    cursor
}

/// The index after a character literal starting at `index`, if one starts there.
///
/// A `'` introduces a character literal only when a closing `'` follows within
/// the literal's own length; otherwise it is a lifetime apostrophe such as
/// `'static`. Treating a lifetime as a literal would consume text up to the next
/// apostrophe anywhere later in the file.
fn char_literal_end(characters: &[char], index: usize) -> Option<usize> {
    let after = characters.get(index + 1).copied();
    match after {
        Some('\\') => {
            // An escape: `'\n'`, `'\''`, `'\u{1F600}'`.
            let mut cursor = index + 2;
            while cursor < characters.len() {
                if characters.get(cursor) == Some(&'\'') {
                    return Some(cursor + 1);
                }
                if characters.get(cursor) == Some(&'\n') {
                    return None;
                }
                cursor += 1;
            }
            None
        }
        Some(_) if characters.get(index + 2) == Some(&'\'') => Some(index + 3),
        _ => None,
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
