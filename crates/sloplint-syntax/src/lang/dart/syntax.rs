use tree_sitter::Node;

use crate::hooks::{
    Cx, child_by_field, first_named_child, first_named_child_matching, text, trimmed,
};

pub(crate) const COMMENTS: &[&str] = &[
    "comment",
    "block_comment",
    "documentation_block_comment",
    "documentation_comment",
];

pub(crate) fn has_anon(n: Node<'_>, kind: &str) -> bool {
    (0..n.child_count())
        .filter_map(|i| n.child(i))
        .any(|c| !c.is_named() && c.kind() == kind)
}

/// Cut a trailing generic argument list: the first `<` that is code, not
/// inside a comment or a string. A `<` inside `/* … */`, `// …` or quotes
/// belongs to the comment or string, so `log /* size < limit */ .flush`
/// keeps its member suffix and only a bare `<` opens type arguments.
/// Dart nests block comments, so an opener inside one deepens it.
pub(crate) fn cut_generics(t: &str) -> &str {
    let bytes = t.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' | b'`' => {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                    } else {
                        i += 1;
                        if bytes[i - 1] == quote {
                            break;
                        }
                    }
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                let mut depth = 1;
                i += 2;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'<' => return &t[..i],
            _ => i += 1,
        }
    }
    t
}

pub(crate) fn last_ident(t: &str) -> &str {
    // The trailing identifier of a type name: `cut_generics` skips a
    // comment's `<` without removing its text, so a backward scan through
    // `Interface /* < note */ ` would land on the comment's `note` and
    // record the implementation against the wrong type. Trailing comments
    // are removed first, and the scan then runs exactly as before.
    let base = cut_generics(t);
    let bytes = base.as_bytes();
    let mut end = uncommented_end(bytes);
    while end > 0 && !(bytes[end - 1].is_ascii_alphanumeric() || bytes[end - 1] == b'_') {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    &base[start..end]
}

// The end of the longest comment-free prefix of `bytes`: trailing `//`
// line comments and nestable `/* … */` block comments are removed (with
// any whitespace before them) so a backward scan lands on code. Type
// texts hold no string literals, so no string check is needed. An
// unterminated `/*` is left alone, matching the old scan.
fn uncommented_end(bytes: &[u8]) -> usize {
    let mut end = bytes.len();
    loop {
        while end > 0 && bytes[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        if end >= 2 && bytes[end - 2] == b'*' && bytes[end - 1] == b'/' {
            match block_comment_start(bytes, end - 2) {
                Some(start) => end = start,
                None => break,
            }
        } else if let Some(start) = line_comment_start(bytes, end) {
            end = start;
        } else {
            break;
        }
    }
    end
}

// The offset of the `/*` opening the block comment whose `*/` ends at
// `close` (the offset of its `/`), nesting included. `None` when no
// opener precedes it.
fn block_comment_start(bytes: &[u8], close: usize) -> Option<usize> {
    let mut i = close as i64 - 1;
    let mut depth = 1i64;
    while i >= 1 {
        let ui = i as usize;
        if bytes[ui] == b'/' && bytes[ui - 1] == b'*' {
            depth += 1;
            i -= 2;
        } else if bytes[ui] == b'*' && bytes[ui - 1] == b'/' {
            depth -= 1;
            if depth == 0 {
                return Some(ui - 1);
            }
            i -= 2;
        } else {
            i -= 1;
        }
    }
    None
}

// The offset of a `//` opening a line comment that ends at or after
// `end`, or `None` when the last line holds none.
fn line_comment_start(bytes: &[u8], end: usize) -> Option<usize> {
    let line_start = bytes[..end]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |p| p + 1);
    let mut i = line_start;
    while i + 1 < end {
        if bytes[i] == b'/' && bytes[i + 1] == b'/' {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub(crate) fn annotation_name<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> &'s str {
    let t = trimmed(cx, n);
    let t = match t.strip_prefix('@') {
        Some(s) => s,
        None => t,
    };
    match t.find('(') {
        Some(i) => &t[..i],
        None => t,
    }
}

pub(crate) fn signature_of(n: Node<'_>) -> Option<Node<'_>> {
    if n.kind() == "function_declaration" {
        let s = child_by_field(n, "signature")?;
        return (s.kind() == "function_signature").then_some(s);
    }
    if n.kind() == "method_declaration" {
        let ms = child_by_field(n, "signature")?;
        if ms.kind() != "method_signature" {
            return None;
        }
        return first_named_child_matching(ms, &["function_signature"]);
    }
    first_named_child_matching(n, &["function_signature"])
}

pub(crate) fn label_text<'s>(cx: &Cx<'_, 's>, lab: Node<'_>) -> &'s str {
    first_named_child(lab)
        .map(|id| text(cx, id))
        .unwrap_or_else(|| text(cx, lab))
}
