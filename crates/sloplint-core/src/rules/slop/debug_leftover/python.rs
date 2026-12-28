use crate::facts::{Call, FileFacts};

pub(super) fn shadows_breakpoint(facts: &FileFacts<'_>, call: &Call<'_>) -> bool {
    if call.callee != "breakpoint" {
        return false;
    }
    facts
        .functions
        .iter()
        .filter(|helper| helper.name == "breakpoint")
        .any(|helper| {
            let parent_end = facts
                .functions
                .iter()
                .filter(|outer| {
                    outer.pos.byte < helper.pos.byte && helper.end_byte <= outer.end_byte
                })
                .map(|outer| outer.end_byte)
                .min();
            match parent_end {
                None => helper.pos.byte < call.pos.byte,
                Some(end) => call.pos.byte < end,
            }
        })
}

pub(super) fn writes_to_file(facts: &FileFacts<'_>, call: &Call<'_>) -> bool {
    if call.callee != "print" {
        return false;
    }
    let Some(rest) = facts
        .source
        .get(call.pos.byte as usize..)
        .and_then(|rest| rest.strip_prefix("print"))
    else {
        return false;
    };
    let Some(open) = rest.find('(') else {
        return false;
    };
    keyword_file(&rest[open + 1..])
}

fn keyword_file(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    let mut depth = 1usize;
    let mut quote = None::<(u8, bool)>;
    let mut escaped = false;
    while at < bytes.len() && depth > 0 {
        let byte = bytes[at];
        if let Some((mark, triple)) = quote {
            if escaped {
                escaped = false;
                at += 1;
                continue;
            }
            if byte == b'\\' {
                escaped = true;
                at += 1;
                continue;
            }
            if triple {
                if bytes.get(at..at + 3) == Some(&[mark, mark, mark]) {
                    quote = None;
                    at += 3;
                } else {
                    at += 1;
                }
                continue;
            }
            if byte == mark {
                quote = None;
            }
            at += 1;
            continue;
        }
        match byte {
            b'#' => {
                at += bytes[at..]
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .unwrap_or(bytes.len() - at);
            }
            b'\'' | b'"' => {
                let triple = bytes.get(at..at + 3) == Some(&[byte, byte, byte]);
                quote = Some((byte, triple));
                at += if triple { 3 } else { 1 };
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                at += 1;
            }
            b')' | b']' | b'}' => {
                depth -= 1;
                at += 1;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = at;
                at += 1;
                while at < bytes.len() && bytes[at].is_ascii_alphanumeric()
                    || at < bytes.len() && bytes[at] == b'_'
                {
                    at += 1;
                }
                if depth == 1 && &bytes[start..at] == b"file" && keyword_assigns(bytes, at) {
                    return true;
                }
            }
            _ => at += 1,
        }
    }
    false
}

fn keyword_assigns(bytes: &[u8], mut at: usize) -> bool {
    while at < bytes.len() && bytes[at].is_ascii_whitespace() {
        at += 1;
    }
    bytes.get(at) == Some(&b'=') && bytes.get(at + 1) != Some(&b'=')
}
