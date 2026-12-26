pub(in crate::rules) fn is_eslint_block_opener(raw: &str) -> bool {
    raw.trim_start()
        .strip_prefix("/*")
        .is_some_and(|rest| !rest.starts_with('*'))
}

pub(in crate::rules) fn starts_with_eslint(text: &str) -> bool {
    let text = text.trim_start();
    let text = text.strip_prefix('#').unwrap_or(text).trim_start();
    let end = text.find([':', '=', '(', ' ', '\t']).unwrap_or(text.len());
    &text[..end] == "eslint"
}

fn split_comment(config: &str) -> (&str, Option<&str>) {
    for (index, ch) in config.char_indices() {
        if !ch.is_whitespace() {
            continue;
        }
        let mut end = index + ch.len_utf8();
        let mut hyphens = 0;
        while config[end..].starts_with('-') {
            end += 1;
            hyphens += 1;
        }
        if hyphens >= 2 && config[end..].chars().next().is_none_or(char::is_whitespace) {
            return (config[..index].trim_end(), Some(config[end..].trim()));
        }
    }
    (config, None)
}

fn rule_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'/' | b'@' | b'.' | b'$' | b'+')
}

fn entry_key(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let end = match *bytes.first()? {
        quote @ (b'\'' | b'"') => {
            let end = quoted_end(bytes, quote)?;
            (end > 2).then_some(end)?
        }
        _ => {
            let stop = |ch: char| ch.is_whitespace() || ch == ':';
            let end = text.find(stop)?;
            let rule = &text[..end];
            if rule.is_empty() || !rule.bytes().all(rule_byte) {
                return None;
            }
            end
        }
    };
    text[end..].trim_start().strip_prefix(':')
}

fn numeric_severity(token: &str) -> bool {
    let radix = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
        .map(|digits| (16, digits))
        .or_else(|| {
            token
                .strip_prefix("0b")
                .or_else(|| token.strip_prefix("0B"))
                .map(|digits| (2, digits))
        })
        .or_else(|| {
            token
                .strip_prefix("0o")
                .or_else(|| token.strip_prefix("0O"))
                .map(|digits| (8, digits))
        });
    if let Some((base, digits)) = radix {
        return !digits.starts_with(['+', '-'])
            && u8::from_str_radix(digits, base).is_ok_and(|value| value <= 2);
    }
    token.bytes().any(|byte| byte.is_ascii_digit())
        && token
            .parse::<f64>()
            .is_ok_and(|value| [0.0, 1.0, 2.0].contains(&value))
}

fn word_severity(token: &str) -> bool {
    token.eq_ignore_ascii_case("off")
        || token.eq_ignore_ascii_case("warn")
        || token.eq_ignore_ascii_case("error")
}

fn entry_boundary(rest: &str) -> bool {
    if rest.is_empty() || rest.starts_with(',') {
        return true;
    }
    rest.starts_with(char::is_whitespace)
}

fn quoted_end(bytes: &[u8], quote: u8) -> Option<usize> {
    let mut index = 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 1,
            byte if byte == quote => return Some(index + 1),
            _ => {}
        }
        index += 1;
    }
    None
}

fn balanced_end(bytes: &[u8]) -> Option<usize> {
    let mut stack = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            quote @ (b'\'' | b'"') => {
                index += quoted_end(&bytes[index..], quote)?;
                continue;
            }
            b'[' => stack.push(b']'),
            b'{' => stack.push(b'}'),
            byte @ (b']' | b'}') => {
                if stack.pop() != Some(byte) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn scalar_value(value: &str) -> Option<(usize, bool)> {
    let bytes = value.as_bytes();
    match *bytes.first()? {
        quote @ (b'\'' | b'"') => {
            let end = quoted_end(bytes, quote)?;
            word_severity(&value[1..end - 1]).then_some((end, false))
        }
        _ => {
            let stop = |ch: char| ch.is_whitespace() || ch == ',';
            let end = value.find(stop).unwrap_or(value.len());
            let token = &value[..end];
            let numeric = numeric_severity(token);
            (numeric || word_severity(token)).then_some((end, numeric && !token.ends_with('.')))
        }
    }
}

fn array_end(value: &str) -> Option<usize> {
    let end = balanced_end(value.as_bytes())?;
    let inner = value[1..end - 1].trim_start();
    let (sev_end, _) = scalar_value(inner)?;
    entry_boundary(&inner[sev_end..]).then_some(end)
}

fn entry_value(value: &str) -> Option<(usize, bool)> {
    if value.starts_with('[') {
        return array_end(value).map(|end| (end, true));
    }
    scalar_value(value)
}

fn next_entry(text: &str) -> Option<(&str, bool)> {
    let value = entry_key(text)?.trim_start();
    let (end, comma_optional) = entry_value(value)?;
    let rest = &value[end..];
    entry_boundary(rest).then_some((rest.trim_start(), comma_optional))
}

fn unwrap_object(config: &str) -> Option<&str> {
    if !config.starts_with('{') {
        return Some(config);
    }
    let end = balanced_end(config.as_bytes())?;
    (end == config.len()).then(|| config[1..end - 1].trim())
}

pub(super) fn config(rest: &str) -> bool {
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let (head, _) = split_comment(rest);
    let Some(inner) = unwrap_object(head.trim()) else {
        return false;
    };
    if inner.is_empty() {
        return true;
    }
    let mut remaining = inner;
    while !remaining.is_empty() {
        let Some((tail, comma_optional)) = next_entry(remaining) else {
            return false;
        };
        if let Some(after_comma) = tail.strip_prefix(',') {
            remaining = after_comma.trim_start();
            if remaining.starts_with(',') {
                return false;
            }
        } else if comma_optional {
            remaining = tail;
        } else {
            return tail.is_empty();
        }
    }
    true
}

pub(super) fn reason_is_directive(mut rest: &str) -> bool {
    loop {
        if rest.trim().is_empty() {
            return true;
        }
        let (head, tail) = split_comment(rest);
        if !config(head) {
            return false;
        }
        let Some(prose) = tail else {
            return true;
        };
        if !super::reason_prose(prose) || super::region(prose) {
            return true;
        }
        let stripped = prose.strip_prefix('#').unwrap_or(prose).trim_start();
        let (name, next_rest) = stripped.split_at(
            stripped
                .find([':', '=', '(', ' ', '\t'])
                .unwrap_or(stripped.len()),
        );
        if name == "eslint" {
            rest = next_rest;
            continue;
        }
        return super::named_directive(name, next_rest);
    }
}

pub(in crate::rules) fn eslint_comment(raw: &str) -> bool {
    if !is_eslint_block_opener(raw) {
        return false;
    }
    let joined: Vec<&str> = super::lines(raw).collect();
    let Some(&first) = joined.first() else {
        return false;
    };
    if !starts_with_eslint(first) {
        return false;
    }
    let combined = joined.join(" ");
    let body = combined.strip_prefix('#').unwrap_or(&combined).trim_start();
    config(&body["eslint".len()..])
}
