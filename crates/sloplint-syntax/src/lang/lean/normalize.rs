use std::ops::Range;

use tree_sitter::Node;

use crate::hooks::Cx;

pub(crate) fn rewrite(source: &str) -> Option<(String, Vec<Range<usize>>)> {
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut synthetic = Vec::new();
    let mut changed = false;
    let mut index = 0;
    while index < bytes.len() {
        if let Some(next) = skip_non_code(bytes, index) {
            index = next;
            continue;
        }
        if !is_ident_start(bytes[index]) {
            index += 1;
            continue;
        }
        let end = scan_identifier(bytes, index);
        let word = &bytes[index..end];
        if matches!(word, b"let" | b"letI" | b"obtain") {
            let (next, edited) = rewrite_header(bytes, &mut out, &mut synthetic, end, word);
            changed |= edited;
            index = next.max(end);
        } else {
            index = end;
        }
    }
    if changed {
        String::from_utf8(out).ok().map(|text| (text, synthetic))
    } else {
        None
    }
}

fn rewrite_header(
    bytes: &[u8],
    out: &mut [u8],
    synthetic: &mut Vec<Range<usize>>,
    keyword_end: usize,
    word: &[u8],
) -> (usize, bool) {
    let mut cursor = skip_hspace(bytes, keyword_end);
    if word == b"let"
        && word_at(bytes, cursor, b"mut")
        && !is_ident_byte(bytes.get(cursor + 3).copied())
    {
        cursor = skip_hspace(bytes, cursor + 3);
    }
    if bytes.get(cursor) == Some(&b':') {
        return rewrite_colon(bytes, out, synthetic, cursor);
    }
    if word == b"obtain" {
        return rewrite_pipes(bytes, out, cursor);
    }
    (cursor, false)
}

fn rewrite_colon(
    bytes: &[u8],
    out: &mut [u8],
    synthetic: &mut Vec<Range<usize>>,
    colon: usize,
) -> (usize, bool) {
    if bytes.get(colon + 1) == Some(&b'=') {
        if is_hspace(bytes.get(colon + 2).copied()) {
            out[colon] = b'x';
            out[colon + 1] = b':';
            out[colon + 2] = b'=';
            synthetic.push(colon..colon + 1);
            return (colon + 3, true);
        }
        return (colon + 2, false);
    }
    if is_hspace(bytes.get(colon + 1).copied()) && type_has_assign(bytes, colon + 2) {
        out[colon] = b'x';
        out[colon + 1] = b':';
        synthetic.push(colon..colon + 1);
        return (colon + 2, true);
    }
    (colon + 1, false)
}

fn type_has_assign(bytes: &[u8], mut index: usize) -> bool {
    let mut depth = 0usize;
    while index < bytes.len() {
        if let Some(next) = skip_non_code(bytes, index) {
            index = next;
            continue;
        }
        let rest = &bytes[index..];
        if depth == 0 && rest.starts_with(b":=") {
            return true;
        }
        if depth == 0
            && (rest.starts_with(b"<-")
                || rest.starts_with(b"\xE2\x86\x90".as_slice())
                || rest[0] == b';'
                || rest[0] == b'\n')
        {
            return false;
        }
        if rest.starts_with(b"\xE2\x9F\xA8".as_slice())
            || matches!(bytes[index], b'(' | b'[' | b'{')
        {
            depth += 1;
            index += if bytes[index] >= 0x80 { 3 } else { 1 };
            continue;
        }
        if rest.starts_with(b"\xE2\x9F\xA9".as_slice())
            || matches!(bytes[index], b')' | b']' | b'}')
        {
            if depth == 0 {
                return false;
            }
            depth -= 1;
            index += if bytes[index] >= 0x80 { 3 } else { 1 };
            continue;
        }
        index += 1;
    }
    false
}

enum Bracket {
    Open(usize),
    Close(usize),
}

struct PipeState {
    stack: Vec<bool>,
    changed: bool,
}

impl PipeState {
    fn new() -> Self {
        Self {
            stack: vec![false],
            changed: false,
        }
    }

    fn depth(&self) -> usize {
        self.stack.len() - 1
    }

    fn has_pattern(&self) -> bool {
        self.stack.last().copied().unwrap_or(false)
    }

    fn mark(&mut self) {
        if let Some(top) = self.stack.last_mut() {
            *top = true;
        }
    }

    fn reset_top(&mut self) {
        if let Some(top) = self.stack.last_mut() {
            *top = false;
        }
    }

    fn open_bracket(&mut self) {
        self.mark();
        self.stack.push(false);
    }

    fn close_bracket(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
        }
    }
}

fn rewrite_pipes(bytes: &[u8], out: &mut [u8], start: usize) -> (usize, bool) {
    let mut state = PipeState::new();
    let mut index = start;
    while index < bytes.len() && rewrite_pipe_at(bytes, out, &mut index, &mut state) {}
    (index, state.changed)
}

fn rewrite_pipe_at(bytes: &[u8], out: &mut [u8], index: &mut usize, state: &mut PipeState) -> bool {
    let at = *index;
    if let Some(next) = skip_non_code(bytes, at) {
        *index = next;
        return true;
    }
    let rest = &bytes[at..];
    if state.depth() == 0 && rest.starts_with(b":=") {
        return false;
    }
    if state.depth() == 0 && rest[0] == b':' {
        *index = at + 1;
        return false;
    }
    if state.depth() == 0 && matches!(rest[0], b';' | b'\n') {
        return false;
    }
    if let Some(bracket) = bracket_step(bytes, at) {
        match bracket {
            Bracket::Open(width) => {
                state.open_bracket();
                *index = at + width;
            }
            Bracket::Close(width) => {
                state.close_bracket();
                *index = at + width;
            }
        }
        return true;
    }
    if bytes[at] == b'|' {
        rewrite_one_pipe(bytes, out, at, state);
        *index = at + 1;
        return true;
    }
    if !is_space_byte(bytes[at]) && bytes[at] != b':' {
        state.mark();
    }
    *index = at + 1;
    true
}

fn rewrite_one_pipe(bytes: &[u8], out: &mut [u8], pipe: usize, state: &mut PipeState) {
    let next = skip_trivia(bytes, pipe + 1);
    if !state.has_pattern() || !starts_pattern(bytes, next) {
        return;
    }
    out[pipe] = if state.depth() == 0 { b' ' } else { b',' };
    state.changed = true;
    state.reset_top();
}

fn starts_pattern(bytes: &[u8], index: usize) -> bool {
    bytes.get(index).is_some_and(|&byte| {
        is_ident_start(byte)
            || matches!(byte, b'(' | b'[' | b'{' | b'_' | b'-')
            || bytes[index..].starts_with(b"\xE2\x9F\xA8".as_slice())
    })
}

fn bracket_step(bytes: &[u8], index: usize) -> Option<Bracket> {
    if bytes[index..].starts_with(b"\xE2\x9F\xA8".as_slice()) {
        return Some(Bracket::Open(3));
    }
    if bytes[index..].starts_with(b"\xE2\x9F\xA9".as_slice()) {
        return Some(Bracket::Close(3));
    }
    match bytes[index] {
        b'(' | b'[' | b'{' => Some(Bracket::Open(1)),
        b')' | b']' | b'}' => Some(Bracket::Close(1)),
        _ => None,
    }
}

fn skip_trivia(bytes: &[u8], mut index: usize) -> usize {
    loop {
        index = skip_hspace(bytes, index);
        if index >= bytes.len() {
            return index;
        }
        let Some(next) = skip_non_code(bytes, index) else {
            return index;
        };
        if next == index {
            return index;
        }
        index = next;
    }
}

fn skip_non_code(bytes: &[u8], index: usize) -> Option<usize> {
    let byte = bytes[index];
    if byte == b'-' && bytes.get(index + 1) == Some(&b'-') {
        return Some(
            bytes[index + 2..]
                .iter()
                .position(|&c| c == b'\n')
                .map_or(bytes.len(), |offset| index + 3 + offset),
        );
    }
    if byte == b'/' && bytes.get(index + 1) == Some(&b'-') {
        return Some(skip_block_comment(bytes, index + 2));
    }
    if byte == b'"' {
        return Some(skip_string(bytes, index + 1));
    }
    if byte == b'\'' {
        return skip_char(bytes, index + 1).or(Some(index + 1));
    }
    if byte == b'r'
        && let Some(end) = raw_string_start(bytes, index)
    {
        return Some(skip_raw_string(bytes, end.0, end.1));
    }
    None
}

fn skip_block_comment(bytes: &[u8], mut index: usize) -> usize {
    let mut depth = 1usize;
    while index < bytes.len() {
        if bytes[index..].starts_with(b"/-") {
            depth += 1;
            index += 2;
        } else if bytes[index..].starts_with(b"-/") {
            depth -= 1;
            index += 2;
            if depth == 0 {
                return index;
            }
        } else {
            index += 1;
        }
    }
    bytes.len()
}

fn skip_string(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index = (index + 2).min(bytes.len()),
            b'"' => return index + 1,
            _ => index += 1,
        }
    }
    bytes.len()
}

fn skip_char(bytes: &[u8], mut index: usize) -> Option<usize> {
    while index < bytes.len() && bytes[index] != b'\n' {
        if bytes[index] == b'\\' {
            index = (index + 2).min(bytes.len());
            continue;
        }
        if bytes[index] == b'\'' {
            return Some(index + 1);
        }
        index += 1;
    }
    None
}

fn raw_string_start(bytes: &[u8], index: usize) -> Option<(usize, usize)> {
    let mut cursor = index + 1;
    let mut hashes = 0usize;
    while bytes.get(cursor) == Some(&b'#') {
        hashes += 1;
        cursor += 1;
    }
    (bytes.get(cursor) == Some(&b'"')).then_some((cursor + 1, hashes))
}

fn skip_raw_string(bytes: &[u8], mut index: usize, hashes: usize) -> usize {
    while index < bytes.len() {
        if bytes[index] == b'"'
            && bytes.get(index + 1..).is_some_and(|tail| {
                tail.len() >= hashes && tail[..hashes].iter().all(|&byte| byte == b'#')
            })
        {
            return index + 1 + hashes;
        }
        index += 1;
    }
    bytes.len()
}

fn scan_identifier(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while bytes
        .get(index)
        .is_some_and(|&byte| is_ident_byte(Some(byte)))
    {
        index += 1;
    }
    index
}

fn skip_hspace(bytes: &[u8], mut index: usize) -> usize {
    while is_hspace(bytes.get(index).copied()) {
        index += 1;
    }
    index
}

fn word_at(bytes: &[u8], index: usize, word: &[u8]) -> bool {
    bytes
        .get(index..)
        .is_some_and(|rest| rest.starts_with(word))
}

fn is_hspace(byte: Option<u8>) -> bool {
    matches!(byte, Some(b' ' | b'\t'))
}

fn is_space_byte(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80
}

fn is_ident_byte(byte: Option<u8>) -> bool {
    byte.is_some_and(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'\'' | b'!' | b'?') || byte >= 0x80
    })
}

pub(crate) fn synthetic_name(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    node.kind() == "identifier" && cx.src.as_bytes().get(node.start_byte()) == Some(&b':')
}

pub(crate) fn anonymous_binding(cx: &Cx<'_, '_>, node: Node<'_>) -> Option<&'static str> {
    if node.kind() != "let" {
        return None;
    }
    node.child_by_field_name("name")
        .filter(|name| synthetic_name(cx, *name))?;
    let head = cx.src.as_bytes().get(node.start_byte()..)?;
    head.starts_with(b"let").then_some("this")
}

pub(crate) fn is_obtain(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    cx.src
        .as_bytes()
        .get(node.start_byte()..)
        .is_some_and(|head| head.starts_with(b"obtain"))
}

pub(crate) fn invalid_anonymous_term_let(root: Node<'_>, source: &str) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if is_rewritten_name(source, node) && orphaned_let(source, node) {
            return true;
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    false
}

fn is_rewritten_name(source: &str, node: Node<'_>) -> bool {
    node.kind() == "identifier"
        && source.as_bytes().get(node.start_byte()) == Some(&b':')
        && node.parent().is_some_and(|parent| {
            parent.kind() == "let"
                && parent
                    .child_by_field_name("name")
                    .is_some_and(|name| name.id() == node.id())
        })
}

fn orphaned_let(source: &str, name: Node<'_>) -> bool {
    let Some(declaration) = name.parent() else {
        return false;
    };
    if declaration.child_by_field_name("body").is_some() {
        return false;
    }
    if declaration
        .parent()
        .is_some_and(|parent| matches!(parent.kind(), "by" | "do_block" | "do_try" | "for_loop"))
    {
        return false;
    }
    !has_body_line(source, declaration)
}

fn has_body_line(source: &str, declaration: Node<'_>) -> bool {
    let start = declaration.start_position();
    let end_row = declaration.end_position().row;
    for (row, line) in source.lines().enumerate() {
        if row <= start.row {
            continue;
        }
        if row > end_row {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        let indentation = line
            .bytes()
            .take_while(|byte| *byte == b' ' || *byte == b'\t')
            .count();
        if indentation <= start.column {
            return true;
        }
    }
    false
}
