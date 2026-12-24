use crate::facts::{FileFacts, Function};

const MAX_LINES: usize = 3;

/// The only statement of a body with at most three code lines, read without a grammar.
/// Own-line comments, a leading docstring and the body's own braces are not code.
pub(super) fn sole(facts: &FileFacts<'_>, function: &Function<'_>) -> Option<String> {
    // The adapter points a bodiless declaration's body at its name.
    if function.body_start_byte == function.pos.byte {
        return None;
    }
    let start = function.body_start_byte as usize;
    let body = facts.source.get(start..function.end_byte as usize)?;
    let first = facts
        .body_comments
        .partition_point(|comment| (comment.pos.byte as usize) < start);
    let mut comments = facts.body_comments[first..].iter().peekable();
    let mut offset = start;
    code(body.split_inclusive('\n').filter(|line| {
        let from = offset;
        offset += line.len();
        while comments
            .next_if(|comment| comment.pos.byte as usize + comment.text.len() <= from)
            .is_some()
        {}
        comments
            .peek()
            .is_none_or(|comment| (comment.pos.byte as usize) >= offset)
    }))
}

fn code<'a>(lines: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut code = String::new();
    let mut kept = 0;
    let mut docstring = None;
    for line in lines {
        let mut text = line.trim();
        if let Some(quote) = docstring {
            let Some((_, after)) = text.split_once(quote) else {
                continue;
            };
            docstring = None;
            text = after.trim_start();
        } else if kept == 0
            && let Some(quote) = ["\"\"\"", "'''"]
                .into_iter()
                .find(|quote| text.starts_with(quote))
        {
            match text[quote.len()..].split_once(quote) {
                Some((_, after)) => text = after.trim_start(),
                None => {
                    docstring = Some(quote);
                    continue;
                }
            }
        }
        if text.is_empty() {
            continue;
        }
        kept += 1;
        if kept > MAX_LINES + 2 {
            return None;
        }
        code.push_str(text);
        code.push('\n');
    }
    let code = unwrap(code.trim())?;
    (code.lines().count() <= MAX_LINES)
        .then(|| split(code))
        .flatten()
}

fn unwrap(body: &str) -> Option<&str> {
    let body = body
        .strip_prefix("=>")
        .or_else(|| body.strip_prefix('='))
        .unwrap_or(body)
        .trim();
    match body.strip_prefix('{') {
        Some(inner) => inner.strip_suffix('}').map(str::trim),
        None => Some(body),
    }
}

fn split(body: &str) -> Option<String> {
    let mut found = None;
    let mut current = String::new();
    let mut depth = 0u32;
    let mut rest = body;
    while let Some(c) = rest.chars().next() {
        if comment_starts(rest, &current) {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
            continue;
        }
        if let Some(length) = string_len(rest, c) {
            current.push_str(&rest[..length]);
            rest = &rest[length..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ';' | '\n' if depth == 0 => {
                if !close(&mut current, &mut found) {
                    return None;
                }
                continue;
            }
            _ => {}
        }
        current.push(if c == '\n' { ' ' } else { c });
    }
    (close(&mut current, &mut found) && depth == 0)
        .then_some(found)
        .flatten()
}

/// False when the body turns out to hold a second statement.
fn close(current: &mut String, found: &mut Option<String>) -> bool {
    let statement = std::mem::take(current);
    let statement = statement.trim();
    let literal = statement
        .chars()
        .next()
        .and_then(|quote| string_len(statement, quote))
        == Some(statement.len());
    if statement.is_empty() || statement == "end" || literal {
        return true;
    }
    found.replace(statement.to_owned()).is_none()
}

fn comment_starts(text: &str, before: &str) -> bool {
    let marker = text.starts_with("//")
        || text
            .strip_prefix('#')
            .is_some_and(|rest| !rest.starts_with(['[', '!']));
    marker && before.chars().next_back().is_none_or(char::is_whitespace)
}

/// Byte length of the literal that opens `text`, quotes included.
fn string_len(text: &str, quote: char) -> Option<usize> {
    if !matches!(quote, '"' | '\'' | '`') {
        return None;
    }
    let mut chars = text.char_indices().skip(1);
    while let Some((index, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '\n' if quote != '`' => return None,
            _ if c == quote => return Some(index + c.len_utf8()),
            _ => {}
        }
    }
    None
}

/// Chars at bracket depth zero outside literals, with their byte offsets.
/// An opener counts before it opens and a closer after it closes.
fn top_level(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut offset = 0;
    let mut depth = 0u32;
    std::iter::from_fn(move || {
        loop {
            let rest = &text[offset..];
            let c = rest.chars().next()?;
            let at = offset;
            if let Some(length) = string_len(rest, c) {
                offset += length;
                continue;
            }
            offset += c.len_utf8();
            let before = depth;
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if before.min(depth) == 0 {
                return Some((at, c));
            }
        }
    })
}

/// The last of the comma-separated values.
pub(super) fn last_value(values: &str) -> &str {
    let cut = top_level(values)
        .filter(|&(_, c)| c == ',')
        .last()
        .map_or(0, |(at, _)| at + 1);
    values[cut..].trim()
}

#[derive(Default)]
pub(super) struct Parts<'a> {
    /// Literal contents without the quotes.
    pub strings: Vec<&'a str>,
    /// Identifiers outside literals.
    pub names: Vec<&'a str>,
    /// Paths written directly before `(`. A macro path keeps its `!`.
    pub callees: Vec<&'a str>,
    /// The statement is one call and nothing else.
    pub call: bool,
}

fn path_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | ':')
}

pub(super) fn parts(statement: &str) -> Parts<'_> {
    let mut parts = Parts {
        call: whole_call(statement),
        ..Parts::default()
    };
    let mut rest = statement;
    while let Some(c) = rest.chars().next() {
        if let Some(length) = string_len(rest, c) {
            parts
                .strings
                .push(&rest[c.len_utf8()..length - c.len_utf8()]);
            rest = &rest[length..];
        } else if c.is_alphabetic() || c == '_' {
            let length = rest.find(|c| !path_char(c)).unwrap_or(rest.len());
            let (path, after) = rest.split_at(length);
            parts
                .names
                .extend(path.split(['.', ':']).filter(|name| !name.is_empty()));
            let bang = usize::from(after.starts_with('!'));
            if after[bang..].starts_with('(') && !path.ends_with(['.', ':']) {
                parts.callees.push(&rest[..length + bang]);
            }
            rest = after;
        } else {
            rest = &rest[c.len_utf8()..];
        }
    }
    parts
}

fn whole_call(statement: &str) -> bool {
    let arguments = statement.trim_start_matches(path_char);
    let named = arguments.len() < statement.len();
    let arguments = arguments.strip_prefix('!').unwrap_or(arguments);
    named
        && arguments.starts_with('(')
        && top_level(arguments)
            .find(|&(_, c)| c == ')')
            .is_some_and(|(at, _)| at + 1 == arguments.len())
}

#[cfg(test)]
mod tests {
    use super::{code, last_value, parts};

    fn sole(body: &str) -> Option<String> {
        code(body.lines())
    }

    #[test]
    fn one_statement_survives_wrappers_and_comments() {
        for (body, statement) in [
            ("{ todo!() }", "todo!()"),
            ("= TODO(\"later\")", "TODO(\"later\")"),
            ("=> throw new E();", "throw new E()"),
            (
                "{\n  throw new E(\n    \"a; b\"\n  );\n}",
                "throw new E( \"a; b\" )",
            ),
            (
                "\"\"\"Doc.\n\nMore.\nAnd more.\nStill more.\n\"\"\"\nraise E",
                "raise E",
            ),
            ("'''Doc.'''\nraise E", "raise E"),
            ("'use strict';\nthrow e", "throw e"),
            ("raise E  # isn't done; later\nend", "raise E"),
            ("{ panic(\"x\") // a; b\n}", "panic(\"x\")"),
            ("{ let c = '\"'; }", "let c = '\"'"),
        ] {
            assert_eq!(sole(body).as_deref(), Some(statement), "{body}");
        }
    }

    #[test]
    fn two_statements_or_none_are_not_sole() {
        for body in [
            "{ log(\"x\"); todo!() }",
            "log('x')\nraise E",
            "{\n  a()\n  b()\n  c()\n  d()\n}",
            "{\n  open(\n    a,\n    b,\n    c\n  )\n}",
            "{}",
            "{ open(",
            "\"\"\"Only a docstring.\"\"\"",
            "\"\"\"Never closed.\nraise E",
        ] {
            assert_eq!(sole(body), None, "{body}");
        }
    }

    #[test]
    fn parts_separate_literals_names_and_callees() {
        let found = parts("throw log.notYet(\"a (b\", Kind::Todo)");
        assert_eq!(found.strings, ["a (b"]);
        assert_eq!(found.names, ["throw", "log", "notYet", "Kind", "Todo"]);
        assert_eq!(found.callees, ["log.notYet"]);
        assert!(!found.call);
    }

    #[test]
    fn whole_call_needs_the_last_paren_to_close_the_first() {
        for (statement, call) in [
            ("todo!()", true),
            ("Err(Status::unimplemented(\"soon)\"))", true),
            ("a.b(c).d()", false),
            ("lazy { TODO() }", false),
            ("new E(\"x\")", false),
            ("x == y", false),
            ("(a)(b)", false),
        ] {
            assert_eq!(parts(statement).call, call, "{statement}");
        }
    }

    #[test]
    fn a_macro_callee_keeps_its_bang() {
        assert_eq!(parts("Box::pin(todo!())").callees, ["Box::pin", "todo!"]);
        assert!(parts("a != (b)").callees.is_empty());
    }

    #[test]
    fn last_value_splits_only_at_top_level_commas() {
        for (values, last) in [
            ("nil, errors.New(\"a, b\")", "errors.New(\"a, b\")"),
            ("wrap(a, b)", "wrap(a, b)"),
            ("a, [b, c]", "[b, c]"),
        ] {
            assert_eq!(last_value(values), last, "{values}");
        }
    }
}
