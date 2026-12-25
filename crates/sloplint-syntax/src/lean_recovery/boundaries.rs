//! Lexical declaration boundaries for a Lean tree whose root is an ERROR.
//!
//! Only unquoted column-zero declaration heads can split malformed fragments.
//! Delimited terms, nested comments, and every string form stay opaque even
//! when the failed parse has lost their original token boundaries.

use std::ops::Range;

pub(super) struct Boundaries {
    pub(super) declarations: Vec<usize>,
    /// Disjoint ranges in source order, so both of their ends ascend.
    opaque: Vec<Range<usize>>,
    #[cfg(test)]
    comparisons: std::cell::Cell<usize>,
}

impl Boundaries {
    pub(super) fn is_top_level(&self, at: usize) -> bool {
        self.is_top_level_range(at..at + 1)
    }

    /// Whether no opaque literal or quotation text overlaps the range, so
    /// byte-precise blanking cannot expose quoted text as recovered code.
    pub(super) fn is_top_level_range(&self, range: Range<usize>) -> bool {
        // Only the first interval ending after the range starts can reach it:
        // earlier ones end too soon, and later ones start after that one ends.
        let next = self.opaque.partition_point(|opaque| {
            self.count_comparison();
            opaque.end <= range.start
        });
        self.opaque.get(next).is_none_or(|opaque| {
            self.count_comparison();
            range.end <= opaque.start
        })
    }

    /// Test builds count each interval a lookup compares.
    fn count_comparison(&self) {
        #[cfg(test)]
        self.comparisons.set(self.comparisons.get() + 1);
    }
}

#[derive(Clone, Copy)]
enum Context {
    Delimited {
        close: u8,
        open: usize,
    },
    /// A Lean term bracket from the grammar (`⟨…⟩`, `‹…›`, `⟦…⟧`, `⌊…⌋`,
    /// `⌈…⌉`, `⟪…⟫`). Opaque like a delimiter, but never dropped at a
    /// declaration head: text inside these brackets is never a declaration.
    UnicodeTerm(&'static str),
    String,
    RawString(usize),
    InterpolatedString,
    LineComment,
    BlockComment(usize),
    QuotedIdentifier,
}

/// The grammar's Unicode term brackets: anonymous constructor, anonymous
/// subterm, quotient, floor, ceiling, and double-angle literals. The floor and
/// ceiling closers also match their non-negative `₊` variants by prefix.
const UNICODE_DELIMITERS: &[(&str, &str)] = &[
    ("⟨", "⟩"),
    ("‹", "›"),
    ("⟦", "⟧"),
    ("⌊", "⌋"),
    ("⌈", "⌉"),
    ("⟪", "⟫"),
];

/// The term-bracket opener starting at this position, with its closer.
fn unicode_opener(tail: &[u8]) -> Option<(&'static str, &'static str)> {
    UNICODE_DELIMITERS
        .iter()
        .find(|(open, _)| tail.starts_with(open.as_bytes()))
        .copied()
}

/// The byte length of the term-bracket closer ending at this position, if the
/// scanner is inside one.
fn unicode_closer_len(top: Option<&Context>, tail: &[u8]) -> Option<usize> {
    match top {
        Some(Context::UnicodeTerm(close)) if tail.starts_with(close.as_bytes()) => {
            Some(close.len())
        }
        _ => None,
    }
}

pub(super) fn scan(source: &str) -> Boundaries {
    // A first pass collects the ASCII delimiters that never close. Only those
    // are dropped at declaration heads: a balanced pair (notably a term
    // quotation) keeps hiding the text it encloses.
    let (_, unclosed) = scan_impl(source, &[]);
    let (boundaries, _) = scan_impl(source, &unclosed);
    boundaries
}

fn scan_impl(source: &str, unclosed: &[usize]) -> (Boundaries, Vec<usize>) {
    let bytes = source.as_bytes();
    let mut contexts = Vec::new();
    let mut starts = Vec::new();
    let mut opaque = Vec::new();
    let mut opaque_start = None;
    let mut at = 0;
    while at < bytes.len() {
        let was_top_level = contexts.is_empty();
        let token_start = at;
        let tail = &bytes[at..];
        match contexts.last().copied() {
            Some(Context::LineComment) => {
                at += tail
                    .iter()
                    .position(|&byte| byte == b'\n')
                    .map_or(tail.len(), |newline| newline + 1);
                contexts.pop();
            }
            Some(Context::BlockComment(depth)) => {
                if tail.starts_with(b"/-") {
                    *contexts.last_mut().expect("comment context") =
                        Context::BlockComment(depth + 1);
                    at += 2;
                } else if tail.starts_with(b"-/") {
                    contexts.pop();
                    if depth > 1 {
                        contexts.push(Context::BlockComment(depth - 1));
                    }
                    at += 2;
                } else {
                    at += 1;
                }
            }
            Some(Context::RawString(hashes)) => {
                if tail[0] == b'"'
                    && tail
                        .get(1..hashes + 1)
                        .is_some_and(|end| end.iter().all(|&byte| byte == b'#'))
                {
                    contexts.pop();
                    at += hashes + 1;
                } else {
                    at += 1;
                }
            }
            Some(Context::String | Context::InterpolatedString) => {
                if tail[0] == b'\\' {
                    at += 2.min(tail.len());
                } else if tail[0] == b'"' {
                    contexts.pop();
                    at += 1;
                } else if tail[0] == b'{'
                    && matches!(contexts.last(), Some(Context::InterpolatedString))
                {
                    contexts.push(Context::Delimited {
                        close: b'}',
                        open: token_start,
                    });
                    at += 1;
                } else {
                    at += 1;
                }
            }
            Some(Context::QuotedIdentifier) => {
                if tail.starts_with("»".as_bytes()) {
                    contexts.pop();
                    at += "»".len();
                } else {
                    at += 1;
                }
            }
            Some(Context::Delimited { .. }) | Some(Context::UnicodeTerm(_)) | None => {
                // An unbalanced ASCII bracket must not swallow later commands:
                // a column-zero declaration head drops every still-open
                // delimiter that never closes, then goes on record when the
                // stack is empty again. Anything left on the stack (a bracket
                // that closes later, an interpolation hole) keeps the head
                // unrecorded.
                if (at == 0 || bytes[at - 1] == b'\n') && is_declaration_head(tail) {
                    while let Some(open) = contexts.last().and_then(|context| match context {
                        Context::Delimited { open, .. } => Some(*open),
                        _ => None,
                    }) {
                        if unclosed.contains(&open) {
                            contexts.pop();
                        } else {
                            break;
                        }
                    }
                    if contexts.is_empty() {
                        starts.push(at);
                        if !was_top_level {
                            opaque.push(
                                opaque_start.take().expect("an opaque context has a start")
                                    ..token_start,
                            );
                        }
                    }
                }
                if tail.starts_with(b"--") {
                    contexts.push(Context::LineComment);
                    at += 2;
                } else if tail.starts_with(b"/-") {
                    contexts.push(Context::BlockComment(1));
                    at += 2;
                } else if tail.starts_with(b"s!\"") || tail.starts_with(b"m!\"") {
                    contexts.push(Context::InterpolatedString);
                    at += 3;
                } else if let Some(hashes) = raw_string_hashes(tail) {
                    contexts.push(Context::RawString(hashes));
                    at += hashes + 2;
                } else if tail[0] == b'"' {
                    contexts.push(Context::String);
                    at += 1;
                } else if tail.starts_with("«".as_bytes()) {
                    contexts.push(Context::QuotedIdentifier);
                    at += "«".len();
                } else if let Some(length) = char_literal_len(source, at) {
                    at += length;
                } else if let Some(length) = unicode_closer_len(contexts.last(), tail) {
                    contexts.pop();
                    at += length;
                } else if let Some((open, close)) = unicode_opener(tail) {
                    contexts.push(Context::UnicodeTerm(close));
                    at += open.len();
                } else {
                    match tail[0] {
                        b'(' => contexts.push(Context::Delimited {
                            close: b')',
                            open: token_start,
                        }),
                        b'[' => contexts.push(Context::Delimited {
                            close: b']',
                            open: token_start,
                        }),
                        b'{' => contexts.push(Context::Delimited {
                            close: b'}',
                            open: token_start,
                        }),
                        byte if matches!(contexts.last(), Some(Context::Delimited { close, .. }) if *close == byte) =>
                        {
                            contexts.pop();
                        }
                        _ => {}
                    }
                    at += 1;
                }
            }
        }
        if was_top_level && !contexts.is_empty() {
            opaque_start = Some(token_start);
        } else if !was_top_level && contexts.is_empty() {
            // A declaration head that popped delimiters above already closed
            // its opaque range at the head byte; anything left here ends at
            // the byte that restored the top level.
            if let Some(start) = opaque_start.take() {
                opaque.push(start..at);
            }
        }
    }
    if let Some(start) = opaque_start {
        opaque.push(start..bytes.len());
    }
    let unclosed_here = contexts
        .iter()
        .filter_map(|context| match context {
            Context::Delimited { open, .. } => Some(*open),
            _ => None,
        })
        .collect();
    debug_assert!(
        opaque.is_sorted_by(|before, after| before.end <= after.start),
        "lookups binary-search disjoint ordered intervals"
    );
    (
        Boundaries {
            declarations: starts,
            opaque,
            #[cfg(test)]
            comparisons: std::cell::Cell::default(),
        },
        unclosed_here,
    )
}

fn raw_string_hashes(bytes: &[u8]) -> Option<usize> {
    if bytes[0] != b'r' {
        return None;
    }
    let hashes = bytes[1..].iter().take_while(|&&byte| byte == b'#').count();
    (bytes.get(hashes + 1) == Some(&b'"')).then_some(hashes)
}

/// Lean character literals cannot contain a newline. Apostrophes in names
/// therefore never hide a declaration on the following row.
fn char_literal_len(source: &str, at: usize) -> Option<usize> {
    let bytes = &source.as_bytes()[at..];
    if bytes[0] != b'\'' {
        return None;
    }
    let first = source[at + 1..].chars().next()?;
    let end = if first == '\\' {
        bytes
            .get(3..)?
            .iter()
            .position(|&byte| matches!(byte, b'\'' | b'\n'))?
            + 3
    } else if first != '\n' {
        first.len_utf8() + 1
    } else {
        return None;
    };
    (bytes.get(end) == Some(&b'\'')).then_some(end + 1)
}

/// Attribute and modifier rows belong to the declaration that follows them.
/// Terms and custom-command heads are deliberately excluded: orphaned terms
/// must not become apparent commands after a failed declaration is removed.
fn is_declaration_head(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"@[") {
        return true;
    }
    let end = bytes
        .iter()
        .position(|&byte| {
            byte.is_ascii() && !byte.is_ascii_alphanumeric() && !b"_'!?.".contains(&byte)
        })
        .unwrap_or(bytes.len());
    matches!(
        &bytes[..end],
        b"def"
            | b"theorem"
            | b"lemma"
            | b"example"
            | b"abbrev"
            | b"instance"
            | b"axiom"
            | b"opaque"
            | b"constant"
            | b"structure"
            | b"class"
            | b"inductive"
            | b"public"
            | b"meta"
            | b"noncomputable"
            | b"partial"
            | b"nonrec"
            | b"private"
            | b"protected"
            | b"unsafe"
            | b"scoped"
            | b"local"
    )
}

#[cfg(test)]
mod tests {
    use super::scan;

    /// Quoted and nested forms, touching strings, a quoted declaration, and
    /// declarations recorded after it and after an unclosed delimiter.
    const MIXED: &str = "def a := \"x\"\"y\" -- tail\n«q» ⟨(1, [2])⟩ /- c /- n -/ -/\n\
                         `(command|\ndef ghost := 1\n)\ndef b := (\ndef late := 'c'\n\"open";

    #[test]
    fn indexed_lookups_agree_with_a_linear_scan() {
        let found = scan(MIXED);
        assert!(
            found
                .opaque
                .windows(2)
                .any(|two| two[0].end == two[1].start)
        );
        let at = |head| MIXED.find(head).expect("the fixture names the head");
        assert!(!found.declarations.contains(&at("def ghost")));
        assert!(found.declarations.contains(&at("def late")));
        for (source, found) in [(MIXED, found), ("def a := 1\n", scan("def a := 1\n"))] {
            for from in 0..=source.len() {
                let inside = found.opaque.iter().any(|opaque| opaque.contains(&from));
                assert_eq!(found.is_top_level(from), !inside, "{from}");
                for to in from..=source.len() {
                    let overlaps = found
                        .opaque
                        .iter()
                        .any(|opaque| opaque.start < to && from < opaque.end);
                    assert_eq!(
                        found.is_top_level_range(from..to),
                        !overlaps,
                        "{from}..{to}"
                    );
                }
            }
        }
    }

    #[test]
    fn lookups_over_256_rows_compare_at_most_ten_intervals() {
        let source: String = (0..256)
            .map(|row| format!("; def sample{row} : String := \"ok\"\n"))
            .collect();
        let found = scan(&source);
        assert_eq!(found.opaque.len(), 256);
        let (mut total, mut worst) = (0, 0);
        for at in 0..source.len() {
            found.comparisons.set(0);
            found.is_top_level_range(at..at + 1);
            total += found.comparisons.get();
            worst = worst.max(found.comparisons.get());
        }
        println!(
            "256 intervals: {} queries, {total} comparisons, at most {worst} per query",
            source.len()
        );
        assert!(worst <= 10, "a lookup compared {worst} intervals");
    }
}
