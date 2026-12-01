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

/// One forward scan over Dart lexical structure, shared by `cut_generics`
/// and `code_end` so the two can never disagree about what counts as code.
/// Block comments nest; strings come plain, raw (`r` prefix, no escapes or
/// interpolation), and triple-quoted; `${ … }` inside a non-raw string
/// scans as code again with its own brace nesting. A backtick is code:
/// Dart has no backtick strings.
#[derive(Clone, Copy)]
enum Segment {
    Code {
        start: usize,
        end: usize,
        interp: bool,
    },
    Str {
        end: usize,
    },
    Comment,
}

#[derive(Clone, Copy)]
struct Open {
    quote: u8,
    triple: bool,
    raw: bool,
    fresh: bool,
}

#[derive(Clone, Copy)]
struct Resume {
    quote: u8,
    triple: bool,
    depth: u32,
}

const MAX_INTERP: usize = 16;

struct Scanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    open: Option<Open>,
    stack: [Resume; MAX_INTERP],
    len: usize,
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

/// Quote and triple flag for the string opening at a quote byte.
fn open_at(bytes: &[u8], i: usize) -> (u8, bool) {
    let quote = bytes[i];
    let triple = i + 2 < bytes.len() && bytes[i + 1] == quote && bytes[i + 2] == quote;
    (quote, triple)
}

/// `r` directly before a quote starts a raw string, unless the `r`
/// continues an identifier.
fn is_raw_open(bytes: &[u8], i: usize) -> bool {
    bytes[i] == b'r'
        && i + 1 < bytes.len()
        && (bytes[i + 1] == b'\'' || bytes[i + 1] == b'"')
        && (i == 0 || !is_ident(bytes[i - 1]))
}

impl<'a> Scanner<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            open: None,
            stack: [Resume {
                quote: 0,
                triple: false,
                depth: 0,
            }; MAX_INTERP],
            len: 0,
        }
    }

    fn next(&mut self) -> Option<Segment> {
        if self.pos >= self.bytes.len() {
            return None;
        }
        if let Some(string) = self.open {
            return Some(self.string_chunk(string));
        }
        Some(self.code_chunk())
    }

    /// Maximal code run, stopping where a comment, a string, or the `}`
    /// closing the innermost `${ … }` needs action. `{` only nests inside
    /// `${ … }`; at top level both braces are plain code.
    fn code_chunk(&mut self) -> Segment {
        let start = self.pos;
        let interp = self.len > 0;
        let mut i = start;
        while i < self.bytes.len() {
            let byte = self.bytes[i];
            if byte == b'/'
                && i + 1 < self.bytes.len()
                && (self.bytes[i + 1] == b'/' || self.bytes[i + 1] == b'*')
            {
                break;
            }
            if byte == b'\'' || byte == b'"' || is_raw_open(self.bytes, i) {
                break;
            }
            if byte == b'}' && self.len > 0 && self.stack[self.len - 1].depth == 1 {
                break;
            }
            if byte == b'{' && self.len > 0 {
                self.stack[self.len - 1].depth += 1;
            } else if byte == b'}' && self.len > 0 {
                self.stack[self.len - 1].depth -= 1;
            }
            i += 1;
        }
        if i > start {
            self.pos = i;
            return Segment::Code {
                start,
                end: i,
                interp,
            };
        }
        match self.bytes[i] {
            b'/' => self.comment_chunk(),
            b'\'' | b'"' => {
                let (quote, triple) = open_at(self.bytes, i);
                let string = Open {
                    quote,
                    triple,
                    raw: false,
                    fresh: true,
                };
                self.open = Some(string);
                self.string_chunk(string)
            }
            b'r' => {
                let (quote, triple) = open_at(self.bytes, i + 1);
                let string = Open {
                    quote,
                    triple,
                    raw: true,
                    fresh: true,
                };
                self.string_chunk(string)
            }
            _ => {
                self.pos = i + 1;
                let resume = self.stack[self.len - 1];
                self.len -= 1;
                self.open = Some(Open {
                    quote: resume.quote,
                    triple: resume.triple,
                    raw: false,
                    fresh: false,
                });
                Segment::Code {
                    start,
                    end: i + 1,
                    interp,
                }
            }
        }
    }

    /// String body from the opening `r` or quote through its closer (kept
    /// in the segment), or to the end when unterminated. A body resumed
    /// after an interpolation `}` has no opener, so it starts at `self.pos`.
    /// `${` stays in the segment and re-enters code after it; `$name`
    /// skips its identifier.
    fn string_chunk(&mut self, string: Open) -> Segment {
        let mut i = if string.fresh {
            self.pos + usize::from(string.raw) + 1 + usize::from(string.triple) * 2
        } else {
            self.pos
        };
        while i < self.bytes.len() {
            let byte = self.bytes[i];
            if !string.raw && byte == b'\\' {
                i = (i + 2).min(self.bytes.len());
                continue;
            }
            if !string.raw && byte == b'$' && i + 1 < self.bytes.len() {
                let after = self.bytes[i + 1];
                if after == b'{' {
                    if self.len < MAX_INTERP {
                        self.stack[self.len] = Resume {
                            quote: string.quote,
                            triple: string.triple,
                            depth: 1,
                        };
                        self.len += 1;
                        self.open = None;
                        self.pos = i + 2;
                        return Segment::Str { end: i + 2 };
                    }
                    i += 2;
                    continue;
                }
                if is_name_start(after) {
                    i += 2;
                    while i < self.bytes.len()
                        && (self.bytes[i].is_ascii_alphanumeric() || self.bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    continue;
                }
            }
            if byte == string.quote
                && (!string.triple
                    || i + 2 < self.bytes.len()
                        && self.bytes[i + 1] == string.quote
                        && self.bytes[i + 2] == string.quote)
            {
                self.open = None;
                self.pos = i + if string.triple { 3 } else { 1 };
                return Segment::Str { end: self.pos };
            }
            i += 1;
        }
        self.open = None;
        self.pos = self.bytes.len();
        Segment::Str {
            end: self.bytes.len(),
        }
    }

    /// Comment from its opener through the line end or the matching closer
    /// (a nested `/*` deepens), or to the end when unterminated.
    fn comment_chunk(&mut self) -> Segment {
        let start = self.pos;
        if self.bytes[start + 1] == b'*' {
            let mut depth = 1;
            let mut i = start + 2;
            while i < self.bytes.len() && depth > 0 {
                if self.bytes[i] == b'/' && i + 1 < self.bytes.len() && self.bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if self.bytes[i] == b'*'
                    && i + 1 < self.bytes.len()
                    && self.bytes[i + 1] == b'/'
                {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            self.pos = i;
            return Segment::Comment;
        }
        let mut i = start + 2;
        while i < self.bytes.len() && self.bytes[i] != b'\n' {
            i += 1;
        }
        self.pos = i;
        Segment::Comment
    }
}
/// Cut a trailing generic argument list: the first `<` that is code, not
/// inside a comment or a string. A `<` inside `/* … */`, `// …`, quotes, or
/// `${ … }` interpolation belongs to the comment or string, so
/// `log /* size < limit */ .flush` keeps its member suffix and only a bare
/// `<` opens type arguments. Dart nests block comments, so an opener
/// inside one deepens it.
pub(crate) fn cut_generics(t: &str) -> &str {
    let bytes = t.as_bytes();
    let mut scanner = Scanner::new(bytes);
    while let Some(segment) = scanner.next() {
        if let Segment::Code {
            start,
            end,
            interp: false,
        } = segment
            && let Some(at) = bytes[start..end].iter().position(|&byte| byte == b'<')
        {
            return &t[..start + at];
        }
    }
    t
}

pub(crate) fn last_ident(t: &str) -> &str {
    // The trailing identifier of a type name: `cut_generics` skips a
    // comment's `<` without removing its text, so a backward scan through
    // `Interface /* < note */ ` would land on the comment's `note` and
    // record the implementation against the wrong type. Comments are
    // skipped first, and the scan then runs exactly as before.
    let base = cut_generics(t);
    let bytes = base.as_bytes();
    let mut end = code_end(bytes);
    while end > 0 && !(bytes[end - 1].is_ascii_alphanumeric() || bytes[end - 1] == b'_') {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    &base[start..end]
}

// One past the last code byte of `bytes`: strings count as code with
// everything they hold, so a `//` or `/*` inside quotes never hides the
// code after the string. Type texts hold no string literals, so this
// matches the old comment-only scan on every real input.
fn code_end(bytes: &[u8]) -> usize {
    let mut scanner = Scanner::new(bytes);
    let mut end = 0;
    while let Some(segment) = scanner.next() {
        match segment {
            Segment::Code {
                start, end: stop, ..
            } => {
                let mut trimmed = stop;
                while trimmed > start && bytes[trimmed - 1].is_ascii_whitespace() {
                    trimmed -= 1;
                }
                // Later segments sit after earlier ones, so a segment holding
                // real code always moves the end forward; a whitespace-only
                // tail after a comment leaves it alone.
                if trimmed > start {
                    end = trimmed;
                }
            }
            Segment::Str { end: stop } => {
                end = end.max(stop);
            }
            Segment::Comment => {}
        }
    }
    end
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

#[cfg(test)]
mod tests {
    use super::{code_end, cut_generics, last_ident};

    #[test]
    fn cut_generics_ignores_brackets_in_comments_and_strings() {
        let cases: &[(&str, &str)] = &[
            ("Foo<int>", "Foo"),
            ("Map<String, List<int>>", "Map"),
            ("Future<Map<String, int>>", "Future"),
            ("Foo", "Foo"),
            ("Foo // size < limit", "Foo // size < limit"),
            ("Foo /* size < limit */ <int>", "Foo /* size < limit */ "),
            (
                "Foo /* a /* b < c */ d */ <int>",
                "Foo /* a /* b < c */ d */ ",
            ),
            ("Foo // /* < \n<int>", "Foo // /* < \n"),
            ("Foo /* // < */ <int>", "Foo /* // < */ "),
            ("Foo \"a<b\" <int>", "Foo \"a<b\" "),
            ("Foo \"http://x\" <int>", "Foo \"http://x\" "),
            ("Foo r\"\\\" <int>", "Foo r\"\\\" "),
            ("Foo '''a<b''' <int>", "Foo '''a<b''' "),
            ("Foo \"a\\\"<b\" <int>", "Foo \"a\\\"<b\" "),
            ("Foo \"${a /* < */ b}\"", "Foo \"${a /* < */ b}\""),
            ("\"${x}\" <int>", "\"${x}\" "),
            ("'''${x}''' <int>", "'''${x}''' "),
            ("factory('${a < b}')", "factory('${a < b}')"),
            ("Foo `a<b`", "Foo `a"),
            ("Foo /* < ", "Foo /* < "),
        ];
        for (input, want) in cases {
            assert_eq!(
                cut_generics(input),
                *want,
                "cut of {input:?} stops at the first code bracket"
            );
        }
    }

    #[test]
    fn code_end_skips_trailing_trivia_but_keeps_strings() {
        let cases: &[(&str, usize)] = &[
            ("foo", 3),
            ("foo // trailing", 3),
            ("foo /* mid */ bar", 17),
            ("foo /* a /* b */ c */", 3),
            ("/* only a comment */", 0),
            ("", 0),
            ("foo /* < ", 3),
            ("\"a // b\"", 8),
            ("\"a\" // c", 3),
            ("\"/* x */\"", 9),
            ("r\"a<b\" // c", 6),
            ("\"${a /* < */ b}\"", 16),
            ("\"${x}\" // trailing", 6),
        ];
        for (input, want) in cases {
            assert_eq!(
                code_end(input.as_bytes()),
                *want,
                "code end of {input:?} skips trivia after the last code byte"
            );
        }
    }

    #[test]
    fn last_ident_reads_through_generics_and_trivia() {
        let cases: &[(&str, &str)] = &[
            ("Foo<int>", "Foo"),
            ("Map<String, List<int>>", "Map"),
            ("Interface /* < note */ ", "Interface"),
            ("Foo // Bar", "Foo"),
            ("\"a // b\"", "b"),
        ];
        for (input, want) in cases {
            assert_eq!(
                last_ident(input),
                *want,
                "last identifier of {input:?} ignores generics and trivia"
            );
        }
    }
}
