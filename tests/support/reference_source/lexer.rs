//! The lexical pass behind OIB-3's source scan.
//!
//! The scan must not read a token that is not code as a use of it: a comment
//! states the boundary, and a string literal is data. This pass removes comments
//! and blanks literal contents while preserving every line break, so the caller
//! can report the line of a finding and compact the code without confusing
//! prose or data for syntax.
//!
//! Rust's quoting forms each have their own close. Line comments, nested block
//! comments, normal strings with backslash escapes, raw strings with any number
//! of `#` delimiters, and character literals whose escapes may be single
//! characters, `\x` bytes or `\u{…}` scalars all begin with punctuation that
//! also appears in ordinary code, so each is recognised explicitly. A `'` is a
//! lifetime more often than a character literal, so a literal is accepted only
//! when it closes at a position the literal's grammar allows.

/// Removes comments and blanks literal contents, leaving code behind.
///
/// A `//` inside a string literal is part of the string, not the start of a
/// comment. Treating it as one would blank the rest of the line and could hide
/// an inclusion written after it, which is exactly what `"https://…"` followed
/// by an `include!` would do. Literal contents are replaced with spaces so that
/// a token spelled inside a string is not read as code.
pub(super) fn strip_comments(source: &str) -> String {
    let characters: Vec<char> = source.chars().collect();
    let mut code = String::with_capacity(source.len());
    let mut index = 0;
    while index < characters.len() {
        let Some(&character) = characters.get(index) else {
            break;
        };
        if let Some(end) = raw_string_end(&characters, index) {
            push_placeholder(&characters, index, end, &mut code);
            index = end;
            continue;
        }
        match character {
            '"' => index = blank_quoted(&characters, index, &mut code, '"'),
            '\'' => {
                // A lifetime such as `'static` is not a literal, so the
                // apostrophe is ordinary punctuation. A literal is blanked
                // rather than dropped, because removing it could join the
                // tokens on either side.
                if let Some(end) = char_literal_end(&characters, index) {
                    push_placeholder(&characters, index, end, &mut code);
                    index = end;
                } else {
                    code.push(character);
                    index += 1;
                }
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

/// Appends one placeholder character per source character, keeping newlines.
///
/// The placeholder keeps the source length and every line break, so the
/// compacted offset map and the reported line numbers stay exact.
fn push_placeholder(characters: &[char], start: usize, end: usize, code: &mut String) {
    for character in characters.get(start..end).unwrap_or_default() {
        code.push(if *character == '\n' { '\n' } else { ' ' });
    }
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

/// Blanks a quoted literal, returning the index after its close.
fn blank_quoted(characters: &[char], index: usize, code: &mut String, delimiter: char) -> usize {
    let end = quoted_end(characters, index, delimiter);
    push_placeholder(characters, index, end, code);
    end
}

/// The index just past a quoted literal, honouring backslash escapes.
///
/// A byte string or a C string shares this scanner: its `b` or `c` prefix is
/// ordinary punctuation and the quote that follows opens the same literal.
fn quoted_end(characters: &[char], index: usize, delimiter: char) -> usize {
    let mut cursor = index + 1;
    let mut escaped = false;
    while cursor < characters.len() {
        let Some(&character) = characters.get(cursor) else {
            break;
        };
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

/// Skips a block comment, returning the index after it.
///
/// Rust block comments nest, so the scanner tracks a depth rather than stopping
/// at the first `*/`. An inner `//` inside a block comment is ordinary text and
/// must not hide an inclusion after the comment closes.
///
/// A comment is whitespace to Rust, so every character becomes a placeholder
/// instead of disappearing: `return/* c */include_str!` must not compact into
/// `returninclude_str`, which would hide the macro name from the identifier
/// scan. Newlines are kept so line numbers stay exact.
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
        code.push(if character == '\n' { '\n' } else { ' ' });
        previous = character;
    }
    cursor
}

/// The index after a character literal starting at `index`, if one starts there.
///
/// A `'` introduces a character literal only when it closes at a position the
/// literal's own grammar allows; otherwise it is a lifetime apostrophe such as
/// `'static`. Treating a lifetime as a literal would consume text up to the next
/// apostrophe anywhere later in the file.
fn char_literal_end(characters: &[char], index: usize) -> Option<usize> {
    match characters.get(index + 1).copied()? {
        '\\' => escaped_char_literal_end(characters, index),
        '\n' => None,
        _ => (characters.get(index + 2) == Some(&'\'')).then_some(index + 3),
    }
}

/// The index after an escaped character literal, or `None` when none starts.
///
/// Rust's escapes are a single character (`'\n'`, `'\''`, `'\\'`), a two-digit
/// hexadecimal byte (`'\x7f'`) or a braced Unicode scalar (`'\u{1F600}'`). A
/// rule that stopped at the first following apostrophe would end `'\''` at the
/// escaped quote and leave the closing quote to open a new literal, which is how
/// a `"` later in the file came to be read as an opening string.
fn escaped_char_literal_end(characters: &[char], index: usize) -> Option<usize> {
    match characters.get(index + 2).copied()? {
        'x' => {
            let is_hex =
                |offset: usize| characters.get(offset).is_some_and(char::is_ascii_hexdigit);
            (is_hex(index + 3) && is_hex(index + 4) && characters.get(index + 5) == Some(&'\''))
                .then_some(index + 6)
        }
        'u' => unicode_escape_end(characters, index),
        _ => (characters.get(index + 3) == Some(&'\'')).then_some(index + 4),
    }
}

/// The index after a `'\u{…}'` escape, or `None` when one does not close.
fn unicode_escape_end(characters: &[char], index: usize) -> Option<usize> {
    if characters.get(index + 3) != Some(&'{') {
        return None;
    }
    let mut cursor = index + 4;
    while let Some(&character) = characters.get(cursor) {
        if character == '}' {
            return (characters.get(cursor + 1) == Some(&'\'')).then_some(cursor + 2);
        }
        if character == '\n' {
            return None;
        }
        cursor += 1;
    }
    None
}
