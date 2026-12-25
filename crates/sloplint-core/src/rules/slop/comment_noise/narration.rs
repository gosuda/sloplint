use crate::facts::{BodyComment, CommentTarget, FileFacts};
use crate::lang::Lang;
use crate::text::identifier_words;

pub(super) fn restates(facts: &FileFacts<'_>, comment: &BodyComment<'_>, text: &str) -> bool {
    let Some(&start) = facts.line_starts.get(comment.end_line as usize) else {
        return false;
    };
    let end = comment.pos.byte as usize + comment.text.len();
    if !facts.source[end..start as usize].trim().is_empty()
        || text.starts_with(['\'', '"', '`', '“', '‘'])
    {
        return false;
    }
    let start = start as usize;
    let (code, end) = match comment.target {
        Some(CommentTarget::Predicate(end) | CommentTarget::Argument(end)) => {
            let end = end as usize;
            (facts.source[start..end].trim_start(), end)
        }
        Some(CommentTarget::Return(end)) => {
            let end = end as usize;
            let slice = &facts.source[start..end];
            let lead_trimmed = slice.trim_start();
            let trimmed = lead_trimmed.trim_end();
            let code_end = start + (slice.len() - lead_trimmed.len()) + trimmed.len();
            (trimmed, code_end)
        }
        None => {
            let line = facts.source[start..].lines().next().unwrap_or_default();
            let trimmed = line.trim_start();
            let code = line_statement(facts.lang, trimmed);
            (code, start + (line.len() - trimmed.len()) + code.len())
        }
    };
    if code.is_empty() {
        return false;
    }
    let tokens: Vec<_> = identifier_words(text).collect();
    let mut words = tokens.as_slice();
    while let [lead, rest @ ..] = words
        && matches!(
            lead.as_str(),
            "now" | "here" | "we" | "then" | "next" | "finally" | "just"
        )
    {
        words = rest;
    }
    statement(facts, (code, end), comment.target, (text, words))
}

fn line_statement(lang: Lang, line: &str) -> &str {
    let mut code = line.trim_end();
    let mandatory = requires_terminator(lang);
    if (mandatory || lang.namespace() == Lang::JavaScript)
        && let Some(i) = code.find(['/', '\'', '"', '`'])
        && (code[i..].starts_with("//")
            || code[i..].strip_prefix("/*").is_some_and(|block| {
                mandatory
                    || block
                        .split_once("*/")
                        .is_none_or(|(_, tail)| tail.trim().is_empty())
            }))
        && (mandatory || code[..i].trim_end().trim_end_matches(';').ends_with(')'))
    {
        code = code[..i].trim_end();
    }
    code.trim_end_matches(';').trim_end()
}

fn statement(
    facts: &FileFacts<'_>,
    operation: (&str, usize),
    target: Option<CommentTarget>,
    narration: (&str, &[String]),
) -> bool {
    let (code, end) = operation;
    let (text, words) = narration;
    let [verb, object @ ..] = words else {
        return false;
    };
    let (head, tail) = code.split_at(
        code.find([' ', '\t', '\n', '\r', '('])
            .unwrap_or(code.len()),
    );
    let tail = tail.trim_start();
    if target.is_none() && !complete_line(facts.lang, head, tail, &facts.source[end..]) {
        return false;
    }
    let object = article(object);
    if text.trim_end_matches(';') == code
        && (matches!(
            head,
            "return" | "yield" | "throw" | "raise" | "if" | "while" | "for" | "foreach"
        ) || assignment(facts.lang, code).is_some()
            || direct_call(facts, end, code).is_some())
    {
        return true;
    }
    if !text.chars().all(|c| {
        c.is_alphanumeric()
            || c.is_whitespace()
            || matches!(c, '_' | '$' | '.' | ',' | ':' | '(' | ')')
    }) {
        return false;
    }
    match head {
        "if" | "while" | "unless" | "elif" => {
            let predicate = if matches!(target, Some(CommentTarget::Predicate(_))) {
                tail.strip_prefix('(')
                    .and_then(|inner| inner.strip_suffix(')'))
                    .map_or(tail, str::trim)
            } else {
                header(facts.lang, head, tail)
            };
            condition(verb, object, head, predicate)
        }
        "for" | "foreach" => iteration(verb, object, header(facts.lang, head, tail)),
        "return" | "yield" | "throw" | "raise" if inflected(verb, head) => {
            let value = tail.strip_prefix("new ").unwrap_or(tail);
            same(object, value) || single_call(value).is_some_and(|(name, _)| same(object, name))
        }
        "return" => call(facts, end, tail, words),
        _ => {
            if let Some((name, value)) = assignment(facts.lang, code) {
                describes_binding(verb, object, name, value) || call(facts, end, value, words)
            } else {
                call(facts, end, code, words)
            }
        }
    }
}

fn complete_line(lang: Lang, head: &str, tail: &str, rest: &str) -> bool {
    match head {
        "if" | "while" if lang == Lang::Rust => false,
        "if" | "while" | "elif" | "for" if lang == Lang::Python => tail.contains(':'),
        "if" | "while" | "for" | "foreach" | "unless" | "elif" => true,
        _ => !continues_expression(lang, rest),
    }
}

fn after_comments(rest: &str) -> &str {
    let mut next = rest.trim_start();
    loop {
        if let Some(line) = next.strip_prefix("//") {
            let Some((_, tail)) = line.split_once(['\n', '\r', '\u{2028}', '\u{2029}']) else {
                return "";
            };
            next = tail.trim_start();
        } else if let Some(block) = next.strip_prefix("/*") {
            let Some((_, tail)) = block.split_once("*/") else {
                return next;
            };
            next = tail.trim_start();
        } else {
            return next;
        }
    }
}

fn requires_terminator(lang: Lang) -> bool {
    matches!(
        lang,
        Lang::Rust | Lang::Java | Lang::C | Lang::Cpp | Lang::ObjC | Lang::CSharp | Lang::Dart
    )
}

fn continues_expression(lang: Lang, rest: &str) -> bool {
    if lang == Lang::Ruby {
        let next = rest.trim_start();
        return next.starts_with('.') || next.starts_with("&.");
    }
    if requires_terminator(lang) {
        let next = after_comments(rest);
        return !(next.starts_with(';') || lang == Lang::Rust && next.starts_with('}'));
    }
    if matches!(lang, Lang::Kotlin | Lang::Scala | Lang::Swift) {
        let next = after_comments(rest);
        return next.starts_with('.')
            || next.starts_with("?.")
            || (lang != Lang::Kotlin
                && next
                    .strip_prefix(['+', '-', '*', '/', '%'])
                    .is_some_and(|tail| tail.starts_with(char::is_whitespace)));
    }
    if lang.namespace() != Lang::JavaScript {
        return false;
    }
    let next = after_comments(rest);
    if next.starts_with("++") || next.starts_with("--") {
        return false;
    }
    next.starts_with([
        '.', '[', '(', '`', '?', '+', '-', '*', '/', '%', '&', '|', '^', '<', '>', '=', ',',
    ]) || next.starts_with("!=")
        || matches!(
            next.split(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '$'))
                .next(),
            Some("in" | "instanceof")
        )
}

fn clause_separator(lang: Lang, head: &str, rest: &str) -> bool {
    let keyword = match (lang, head) {
        (
            Lang::Ruby
            | Lang::Ocaml
            | Lang::OcamlInterface
            | Lang::Scala
            | Lang::Lean
            | Lang::Dafny,
            "if",
        )
        | (Lang::Ruby, "unless") => "then",
        (Lang::Ruby | Lang::Ocaml | Lang::OcamlInterface | Lang::Scala, "while") => "do",
        _ => return false,
    };
    rest.strip_prefix(keyword).is_some_and(|body| {
        body.is_empty()
            || body.starts_with(char::is_whitespace)
            || body.starts_with(['(', '[', '{', ';', '"'])
    })
}

fn ends_header(lang: Lang, head: &str, rest: &str) -> bool {
    if lang == Lang::Python {
        return rest.starts_with(':');
    }
    if rest.is_empty() || rest.starts_with(['{', ':', ';']) {
        return true;
    }
    if clause_separator(lang, head, rest) {
        return true;
    }
    matches!(
        lang.namespace(),
        Lang::JavaScript
            | Lang::Java
            | Lang::C
            | Lang::CSharp
            | Lang::Php
            | Lang::Dart
            | Lang::Zig
            | Lang::R
    ) && rest.starts_with(|c: char| c.is_alphabetic() || matches!(c, '_' | '$'))
}

fn header<'a>(lang: Lang, head: &str, code: &'a str) -> &'a str {
    let Some(inner) = code.strip_prefix('(') else {
        if let Some((predicate, rest)) = code.split_once(char::is_whitespace)
            && clause_separator(lang, head, rest.trim_start())
        {
            return predicate;
        }
        return code
            .split(['{', ';'])
            .next()
            .unwrap_or_default()
            .trim_end_matches(':')
            .trim();
    };
    let mut depth = 0;
    for (i, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => {
                let rest = inner[i + 1..].trim_start();
                return if ends_header(lang, head, rest) {
                    inner[..i].trim()
                } else {
                    ""
                };
            }
            ')' => depth -= 1,
            '\'' | '"' | '`' | '/' | '#' => return "",
            _ => {}
        }
    }
    ""
}

fn condition(verb: &str, object: &[String], head: &str, code: &str) -> bool {
    let subject = if inflected(verb, "check") || inflected(verb, "test") {
        skip(object, &["if", "whether"])
    } else if verb == head {
        object
    } else {
        return false;
    };
    same(article(subject), code.strip_suffix("()").unwrap_or(code))
}

fn iteration(verb: &str, object: &[String], code: &str) -> bool {
    let Some((_, collection)) = [" of ", " in ", " : "]
        .into_iter()
        .find_map(|separator| code.split_once(separator))
    else {
        return false;
    };
    (inflected(verb, "loop") || inflected(verb, "iterate") || verb == "for")
        && same(
            article(skip(object, &["over", "through", "each"])),
            collection,
        )
}

fn assignment(lang: Lang, code: &str) -> Option<(&str, &str)> {
    let (target, value) = code.split_once('=')?;
    if value.starts_with(['=', '>'])
        || value.contains("=>")
        || value.trim_start().starts_with("function")
    {
        return None;
    }
    if matches!(lang, Lang::Go | Lang::Logos)
        && let Some(("var" | "const", binding)) = target.split_once(char::is_whitespace)
    {
        let binding = binding.trim_start();
        let end = binding
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(binding.len());
        let (name, ty) = binding.split_at(end);
        return (!name.is_empty() && !ty.trim_start().starts_with([',', '/']))
            .then_some((name, value.trim_start()));
    }
    if target.contains(['(', '!', '<', '>']) {
        return None;
    }
    let target = target.strip_suffix(':').unwrap_or(target);
    let binding = if let Some((i, _)) = target
        .match_indices(':')
        .find(|&(i, _)| !target[..i].ends_with(':') && !target[i + 1..].starts_with(':'))
    {
        let ty = target[i + 1..].trim();
        if !path(ty) {
            return None;
        }
        &target[..i]
    } else {
        target
    };
    let mut parts = binding.split_whitespace();
    let name = parts.next_back()?;
    (path(name) && parts.all(path)).then_some((name, value.trim_start()))
}

fn describes_binding(verb: &str, object: &[String], name: &str, value: &str) -> bool {
    if !["set", "assign", "initialize", "declare", "create"]
        .iter()
        .any(|action| inflected(verb, action))
    {
        return false;
    }
    same(object, name)
        || object
            .iter()
            .position(|word| word == "to")
            .is_some_and(|i| same(&object[..i], name) && same(&object[i + 1..], value))
}

fn single_call(expression: &str) -> Option<(&str, &str)> {
    let (name, args) = expression.split_once('(')?;
    let args = args.strip_suffix(')')?;
    let mut depth = 0usize;
    let mut quote = None;
    let mut chars = args.chars();
    while let Some(c) = chars.next() {
        if let Some(delimiter) = quote {
            match c {
                '(' | ')' => return None,
                '\\' => {
                    chars.next()?;
                }
                _ if c == delimiter => quote = None,
                _ => {}
            }
        } else {
            match c {
                '\'' | '"' | '`' => quote = Some(c),
                '(' => depth += 1,
                ')' => depth = depth.checked_sub(1)?,
                _ => {}
            }
        }
    }
    (depth == 0 && quote.is_none()).then_some((name, args))
}

fn direct_call<'s, 'a>(
    facts: &FileFacts<'s>,
    end: usize,
    expression: &'a str,
) -> Option<(&'s str, &'a str)> {
    let offset = end - expression.len();
    let index = facts
        .calls
        .partition_point(|call| (call.pos.byte as usize) < offset);
    let call = facts
        .calls
        .get(index)
        .filter(|call| call.pos.byte as usize == offset)?;
    let args = if expression.contains('(') {
        single_call(expression)?.1
    } else {
        ""
    };
    Some((call.callee, args))
}

fn call(facts: &FileFacts<'_>, end: usize, expression: &str, words: &[String]) -> bool {
    let expression = expression.strip_prefix("await ").unwrap_or(expression);
    let Some((callee, args)) = direct_call(facts, end, expression) else {
        return false;
    };
    let name = callee.rsplit(['.', ':', '>']).next().unwrap_or_default();
    let explicit = inflected(&words[0], "call") || inflected(&words[0], "invoke");
    let phrase = if explicit {
        article(&words[1..])
    } else {
        words
    };
    let [action, rest @ ..] = phrase else {
        return false;
    };
    let mut tokens = identifier_words(name);
    if !tokens.next().is_some_and(|first| inflected(action, &first)) {
        return false;
    }
    let mut rest = article(rest);
    for token in tokens {
        let [word, more @ ..] = rest else {
            return false;
        };
        if word != &token {
            return false;
        }
        rest = more;
    }
    if rest.is_empty() {
        return explicit || phrase.len() > 1;
    }
    same(article(rest), args)
}

fn article(words: &[String]) -> &[String] {
    if words.len() > 1 {
        skip(words, &["a", "an", "the"])
    } else {
        words
    }
}

fn skip<'a>(words: &'a [String], glue: &[&str]) -> &'a [String] {
    match words {
        [word, rest @ ..] if glue.contains(&word.as_str()) => rest,
        _ => words,
    }
}

fn path(code: &str) -> bool {
    code.split("::").all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.'))
    })
}

fn same(words: &[String], code: &str) -> bool {
    !words.is_empty() && path(code) && identifier_words(code).eq(words.iter().map(String::as_str))
}

fn inflected(word: &str, base: &str) -> bool {
    word == base
        || word
            .strip_prefix(base)
            .is_some_and(|s| matches!(s, "s" | "es" | "ed" | "ing"))
        || base
            .strip_suffix('e')
            .is_some_and(|stem| word.strip_suffix("ing") == Some(stem))
        || matches!((word, base), ("setting", "set") | ("running", "run"))
}
