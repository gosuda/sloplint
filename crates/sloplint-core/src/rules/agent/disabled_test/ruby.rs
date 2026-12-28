use crate::facts::{Call, FileFacts};

pub(super) fn placeholder(facts: &FileFacts<'_>, call: &Call<'_>) -> bool {
    let Some(rest) = facts.source.get(call.pos.byte as usize..) else {
        return false;
    };
    let Some((body, braces)) = block_body(rest) else {
        return false;
    };
    empty_block_body(body, braces)
}

pub(super) fn block_body(rest: &str) -> Option<(&str, bool)> {
    let bytes = rest.as_bytes();
    let mut quote = None;
    let mut escaped = false;
    let mut comment = false;
    let mut parens = 0_u32;
    let mut brackets = 0_u32;
    let mut at = 0_usize;
    while at < bytes.len() {
        let ch = bytes[at];
        if comment {
            comment = ch != b'\n';
            at += 1;
            continue;
        }
        if let Some(mark) = quote {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == mark {
                quote = None;
            }
            at += 1;
            continue;
        }
        match ch {
            b'#' => {
                comment = true;
                at += 1;
                continue;
            }
            b'\'' | b'"' | b'`' => {
                quote = Some(ch);
                at += 1;
                continue;
            }
            b'%' => {
                let len = percent_literal_len(&rest[at..])?;
                at += len;
                continue;
            }
            b'<' if bytes.get(at + 1) == Some(&b'<') => return None,
            b'(' => parens += 1,
            b')' => parens = parens.saturating_sub(1),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'{' if parens == 0 && brackets == 0 => return Some((&rest[at + 1..], true)),
            b'd' if parens == 0 && brackets == 0 && keyword_at(rest, at, "do") => {
                return Some((&rest[at + 2..], false));
            }
            _ => {}
        }
        at += 1;
    }
    None
}

fn percent_literal_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = 1_usize;
    if bytes.get(at).is_some_and(|ch| ch.is_ascii_alphabetic()) {
        at += 1;
    }
    let open = *bytes.get(at)?;
    let (close, paired) = match open {
        b'{' => (b'}', true),
        b'(' => (b')', true),
        b'[' => (b']', true),
        b'<' => (b'>', true),
        b'!' | b'/' | b'|' | b':' | b';' | b',' | b'.' | b'?' | b'~' | b'-' | b'_' | b'+' => {
            (open, false)
        }
        _ => return None,
    };
    at += 1;
    let mut depth = usize::from(paired);
    let mut escaped = false;
    while at < bytes.len() {
        let ch = bytes[at];
        if escaped {
            escaped = false;
        } else if ch == b'\\' {
            escaped = true;
        } else if paired && ch == open {
            depth += 1;
        } else if ch == close {
            if !paired {
                return Some(at + 1);
            }
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(at + 1);
            }
        }
        at += 1;
    }
    None
}

fn keyword_at(text: &str, at: usize, keyword: &str) -> bool {
    let bytes = text.as_bytes();
    let end = at + keyword.len();
    bytes.get(at..end) == Some(keyword.as_bytes())
        && !bytes
            .get(at.wrapping_sub(1))
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == b'_')
        && !bytes
            .get(end)
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == b'_')
}

pub(super) fn empty_block_body(body: &str, braces: bool) -> bool {
    let mut at = body_padding(body, 0);
    let bytes = body.as_bytes();
    if bytes.get(at) == Some(&b'|') {
        let Some(end) = body[at + 1..].find('|') else {
            return false;
        };
        at = body_padding(body, at + end + 2);
    }
    if braces {
        return bytes.get(at) == Some(&b'}');
    }
    keyword_at(body, at, "end")
}

fn body_padding(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    loop {
        while bytes
            .get(at)
            .is_some_and(|ch| ch.is_ascii_whitespace() || *ch == b';')
        {
            at += 1;
        }
        if bytes.get(at) != Some(&b'#') {
            return at;
        }
        at += 1;
        while bytes.get(at).is_some_and(|ch| *ch != b'\n') {
            at += 1;
        }
    }
}
