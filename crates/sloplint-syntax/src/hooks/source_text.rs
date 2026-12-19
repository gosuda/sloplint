//! Borrowed `&str` views of source text, sliced only at char boundaries.

use tree_sitter::Node;

use crate::cx::Cx;

pub(crate) fn text<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> &'s str {
    slice(cx.src, n.start_byte(), n.end_byte())
}

pub(crate) fn trimmed<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> &'s str {
    text(cx, n).trim()
}

pub(crate) fn last_segment<'a>(text: &'a str, seps: &[&str]) -> &'a str {
    let mut best: Option<(usize, usize)> = None;
    for sep in seps {
        if let Some(at) = text.rfind(sep)
            && best.is_none_or(|(pos, _)| at > pos)
        {
            best = Some((at, sep.len()));
        }
    }
    match best {
        Some((at, len)) => &text[at + len..],
        None => text,
    }
}

pub(crate) fn strip_quotes(text: &str) -> &str {
    let bytes = text.as_bytes();
    let Some(&first) = bytes.first() else {
        return text;
    };
    let Some(&last) = bytes.last() else {
        return text;
    };
    if bytes.len() < 2 || !matches!(first, b'"' | b'\'' | b'`') || last != first {
        return text;
    }
    &text[1..text.len() - 1]
}

pub(crate) fn slice(src: &str, start: usize, end: usize) -> &str {
    let end = end.min(src.len());
    let start = start.min(end);
    if src.is_char_boundary(start) && src.is_char_boundary(end) {
        &src[start..end]
    } else {
        ""
    }
}
