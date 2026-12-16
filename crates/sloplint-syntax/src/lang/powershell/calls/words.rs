//! Literal spans and variable boundaries in PowerShell command words.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use sloplint_core::facts::ArgShape;

use crate::hooks::narrow;

#[cfg(test)]
use std::cell::Cell;

#[cfg(test)]
thread_local! {
    static WORD_SCAN_STEPS: Cell<u64> = const { Cell::new(0) };
}

/// Test-only work counter for the word scan. Each bump marks one visited
/// byte, one skipped brace closer, or one main-loop iteration, so the step
/// total proves the scan is linear. Compiles away in production builds.
#[inline]
fn note_word_scan_step() {
    #[cfg(test)]
    WORD_SCAN_STEPS.with(|steps| steps.set(steps.get() + 1));
}

#[cfg(test)]
fn reset_word_scan_steps() {
    WORD_SCAN_STEPS.with(|steps| steps.set(0));
}

#[cfg(test)]
fn word_scan_steps() -> u64 {
    WORD_SCAN_STEPS.with(|steps| steps.get())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PsWordQuote {
    Bare,
    Expandable,
    Verbatim,
}

// PowerShell scans variable names as UTF-16 chars in the Letter and
// Decimal_Number categories. Other numeric and alphabetic Unicode properties
// are broader, so Rust's is_alphanumeric is not the same predicate.
fn ps_word_name_char(ch: char) -> bool {
    if ch.is_ascii() {
        return ch.is_ascii_alphanumeric();
    }
    static NAME_CHAR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[\p{L}\p{Nd}]$").expect("constant character class"));
    let mut utf8 = [0; 4];
    ch.len_utf16() == 1 && NAME_CHAR.is_match(ch.encode_utf8(&mut utf8))
}

// Generic-word variables can be hidden in anonymous grammar tokens. Scan the
// name without including its following literal text. `${...}` closers live in
// the word's precomputed table, so only plain and automatic names scan here.
fn ps_word_variable_end(raw: &str) -> Option<usize> {
    let tail = raw.strip_prefix('$')?;
    let first = tail.chars().next()?;
    if matches!(first, '$' | '?' | '^') {
        return Some(1 + first.len_utf8());
    }
    if !matches!(first, '_' | ':') && !ps_word_name_char(first) {
        return None;
    }
    let mut end = 1 + first.len_utf8();
    for (offset, ch) in tail.char_indices().skip(1) {
        note_word_scan_step();
        if ch == ':' && tail[offset..].starts_with("::") {
            break;
        }
        if !ps_word_name_char(ch) && !matches!(ch, '_' | '?' | ':') {
            break;
        }
        end = 1 + offset + ch.len_utf8();
    }
    Some(end)
}

// Unicode escape spelling is one escape, including its braces and hex digits.
// PowerShell accepts UTF-16 surrogate values as well as Unicode scalar values.
fn ps_unicode_escape_len(raw: &str) -> Option<usize> {
    let hex = raw.strip_prefix("u{")?;
    let mut value = 0;
    for (offset, byte) in hex.bytes().take(7).enumerate() {
        if byte == b'}' {
            return (offset != 0 && value <= 0x10ffff).then_some(offset + 3);
        }
        value = value * 16 + char::from(byte).to_digit(16)?;
    }
    None
}

pub(super) fn ps_expandable_run(mut body: &str) -> u32 {
    let mut best = 0;
    while let Some((literal, escaped)) = body.split_once('`') {
        best = best.max(literal.chars().count());
        let width = ps_unicode_escape_len(escaped)
            .unwrap_or_else(|| escaped.chars().next().map_or(0, char::len_utf8));
        body = &escaped[width..];
    }
    narrow(best.max(body.chars().count()))
}

// PowerShell's ScanSubExpression balances raw parentheses before parsing the
// body. The computed expression's source never contributes literal text.
//
// Probing every `$` with a fresh scan to its closer makes lowering quadratic
// on words such as `"` + `$(`.repeat(m) + `"x`: each `$` rescans the whole
// suffix for `)`. The closers below are precomputed with one linear pass per
// word, so each per-`$` probe is a lookup. Matching `$(` with a paren stack
// proves the same match as the per-`$` balance scan: a `)` always pairs with
// the most recent unmatched `(`, and openers before the probe stay buried
// until everything above them is popped. Matching `${` with escape-aware
// brace tracking proves the same match as the per-`$` scan: a backtick run
// cannot cross the `$`, so global and per-`$` escape parity agree past `{`.
// The map holds `$` byte offsets of `$(` and `${` to the balanced form's
// byte length. Paren counting stays escape-blind, exactly like the scan it
// replaces: PowerShell balances raw parentheses.
fn ps_word_close_ends(raw: &str) -> HashMap<usize, usize> {
    let bytes = raw.as_bytes();
    let mut ends = HashMap::new();
    let mut parens: Vec<usize> = Vec::new();
    let mut brace_opens: Vec<usize> = Vec::new();
    let mut brace_closes: Vec<usize> = Vec::new();
    let mut escaped = false;
    let mut i = 0;
    while i < bytes.len() {
        note_word_scan_step();
        let byte = bytes[i];
        if byte == b'(' {
            parens.push(i);
        } else if byte == b')'
            && let Some(open) = parens.pop()
            && open > 0
            && bytes[open - 1] == b'$'
        {
            ends.insert(open - 1, i - open + 2);
        }
        if escaped {
            escaped = false;
        } else if byte == b'`' {
            escaped = true;
        } else if byte == b'}' {
            brace_closes.push(i);
        }
        if byte == b'$' && bytes.get(i + 1) == Some(&b'{') {
            brace_opens.push(i);
        }
        i += 1;
    }
    let mut close = 0;
    for open in brace_opens {
        note_word_scan_step();
        while close < brace_closes.len() && brace_closes[close] <= open + 1 {
            note_word_scan_step();
            close += 1;
        }
        if let Some(&matched) = brace_closes.get(close) {
            ends.insert(open, matched - open + 1);
        }
    }
    ends
}

// Routes a `$` at `offset - 1` to its precomputed closer when it opens `$(`
// or `${`; plain and automatic names still scan forward, over disjoint spans.
fn ps_word_dynamic_end(closes: &HashMap<usize, usize>, raw: &str, offset: usize) -> Option<usize> {
    if matches!(raw[offset..].chars().next(), Some('(' | '{')) {
        closes.get(&(offset - 1)).copied()
    } else {
        ps_word_variable_end(&raw[offset - 1..])
    }
}

// Named AST holes are disjoint and sorted, and their byte offsets are relative
// to this UTF-8 word. Quotes change lexical mode without breaking a literal run.
pub(super) fn ps_word_shape(raw: &str, dynamics: &[(usize, usize)]) -> ArgShape<'static> {
    let closes = ps_word_close_ends(raw);
    let mut quote = PsWordQuote::Bare;
    let mut offset = 0;
    let mut dynamic = 0;
    let mut interpolated = false;
    let mut has_unicode_escape = false;
    let mut run = 0;
    let mut best = 0;
    while offset < raw.len() {
        note_word_scan_step();
        if let Some(&(start, end)) = dynamics.get(dynamic)
            && offset == start
        {
            best = best.max(run);
            run = 0;
            offset = end;
            dynamic += 1;
            interpolated = true;
            continue;
        }
        let ch = raw[offset..]
            .chars()
            .next()
            .expect("offset is before the end");
        offset += ch.len_utf8();
        if quote == PsWordQuote::Verbatim {
            if ch == '\'' {
                if raw[offset..].starts_with('\'') {
                    run += 1;
                    offset += 1;
                } else {
                    quote = PsWordQuote::Bare;
                }
            } else {
                run += 1;
            }
            continue;
        }
        if ch == '`' {
            best = best.max(run);
            run = 0;
            let unicode_escape = ps_unicode_escape_len(&raw[offset..]);
            has_unicode_escape |= unicode_escape.is_some();
            offset += unicode_escape
                .unwrap_or_else(|| raw[offset..].chars().next().map_or(0, char::len_utf8));
        } else if ch == '\'' && quote == PsWordQuote::Bare {
            quote = PsWordQuote::Verbatim;
        } else if ch == '"' {
            if quote == PsWordQuote::Expandable && raw[offset..].starts_with('"') {
                run += 1;
                offset += 1;
            } else {
                quote = if quote == PsWordQuote::Bare {
                    PsWordQuote::Expandable
                } else {
                    PsWordQuote::Bare
                };
            }
        } else if ch == '$'
            && let Some(end) = ps_word_dynamic_end(&closes, raw, offset)
        {
            best = best.max(run);
            run = 0;
            offset += end - 1;
            interpolated = true;
        } else {
            run += 1;
        }
    }
    if interpolated {
        ArgShape::Concat {
            longest_static: narrow(best.max(run)),
        }
    } else {
        ArgShape::Str {
            longest_static: narrow(if has_unicode_escape {
                best.max(run)
            } else {
                raw.chars().count()
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn counted_shape(raw: &str) -> (ArgShape<'static>, u64) {
        reset_word_scan_steps();
        let shape = ps_word_shape(raw, &[]);
        (shape, word_scan_steps())
    }

    fn assert_linear(opener: &str) {
        let mut previous = 0;
        for repeats in [1_000, 2_000] {
            let raw = format!("\"{}\"x", opener.repeat(repeats));
            let (shape, steps) = counted_shape(&raw);
            assert_eq!(
                shape,
                ArgShape::Str {
                    longest_static: narrow(raw.chars().count())
                },
                "unbalanced {opener} stays literal"
            );
            assert!(
                steps >= raw.len() as u64,
                "the counter must observe the scan: {steps} steps for {} bytes",
                raw.len()
            );
            assert!(
                steps <= 8 * raw.len() as u64,
                "scan must stay linear: {steps} steps for {} bytes",
                raw.len()
            );
            assert!(
                previous == 0 || steps <= 3 * previous,
                "doubling the word must not quadruple the work: {previous} -> {steps}"
            );
            previous = steps;
        }
    }

    #[test]
    fn unmatched_openers_scan_linearly() {
        assert_linear("$(");
        assert_linear("${");
    }

    #[test]
    fn balanced_forms_keep_their_shape() {
        for (raw, want) in [
            ("\"a$(b(c))d\"", ArgShape::Concat { longest_static: 1 }),
            ("\"${name}!\"", ArgShape::Concat { longest_static: 1 }),
            ("\"${a`}b}\"", ArgShape::Concat { longest_static: 0 }),
            ("\"$x and $yy\"", ArgShape::Concat { longest_static: 5 }),
            ("\"(a)$()x\"", ArgShape::Concat { longest_static: 3 }),
            ("\"é$(x)\"", ArgShape::Concat { longest_static: 1 }),
            ("\"a$(b\"", ArgShape::Str { longest_static: 6 }),
            ("\"a${b\"", ArgShape::Str { longest_static: 6 }),
        ] {
            assert_eq!(ps_word_shape(raw, &[]), want, "shape of {raw}");
        }
    }

    #[test]
    fn close_table_matches_nested_and_escaped_forms() {
        for (raw, want) in [
            ("\"$(a)\"", HashMap::from([(1, 4)])),
            ("\"${a}\"", HashMap::from([(1, 4)])),
            ("\"$(a(b))\"", HashMap::from([(1, 7)])),
            ("\"$(\"", HashMap::new()),
            ("\"${\"", HashMap::new()),
        ] {
            assert_eq!(ps_word_close_ends(raw), want, "closers of {raw}");
        }
    }
}
