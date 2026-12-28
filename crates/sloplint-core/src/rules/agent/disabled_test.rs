use crate::config::Strictness;
use crate::facts::{ArgShape, Call, FileFacts, Function, Pos};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{CodeRole, RolePolicy, Shift};
use crate::rules::{
    Build, EmptyOptions, Family, FileRule, Preset, RuleInfo, Settings, parse_options,
};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "agent/disabled-test",
    family: Family::Agent,
    summary: "tests switched off without a reason",
    why: "A test that never runs protects nothing, and without a reason nobody turns it back on.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Off,
        test: Shift::Keep,
        support: Shift::Keep,
        bench: Shift::Off,
        example: Shift::Off,
    },
    preset,
    build: Build::File(build),
};

fn preset(strictness: Strictness) -> Preset {
    Preset {
        level: match strictness {
            Strictness::Minimal | Strictness::Basic | Strictness::Standard => Level::Off,
            Strictness::Strict => Level::At(Severity::Info),
        },
        options: toml::Table::new(),
    }
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(DisabledTest))
}

struct DisabledTest;

/// `top..=bottom` are the lines of the declaration head that the switch sits in.
struct Site<'s> {
    pos: Pos,
    name: &'s str,
    top: u32,
    bottom: u32,
}

impl FileRule for DisabledTest {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        let calls = facts
            .calls
            .iter()
            .filter(|call| disables(facts.lang, call) && !placeholder(facts, call))
            .map(|call| Site {
                pos: call.pos,
                name: call.callee,
                top: call.pos.line,
                bottom: call
                    .args
                    .iter()
                    .map(|arg| arg.start_line)
                    .fold(call.pos.line, u32::max),
            });
        let markers = facts
            .functions
            .iter()
            .filter_map(|function| marker(facts, function));
        let mut sites: Vec<Site<'_>> = calls.chain(markers).collect();
        // Kotlin gives `xit("name") { }` two calls at one place.
        sites.dedup_by_key(|site| site.pos.byte);
        for site in sites {
            let role = facts.role_at(site.pos.line);
            if !matches!(role, CodeRole::Test | CodeRole::Support) || explained(facts, &site) {
                continue;
            }
            out.push(Finding::at(
                facts,
                site.pos,
                INFO.id,
                Severity::Info,
                format!("`{}` switches the test off and gives no reason", site.name),
                "say why in a comment next to it, or fix the test and turn it back on".to_owned(),
            ));
        }
    }
}

fn disables(lang: Lang, call: &Call<'_>) -> bool {
    match lang {
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
            matches!(
                call.callee,
                "xit" | "xtest" | "xdescribe" | "xcontext" | "xspecify"
            ) || skips(call)
        }
        Lang::Kotlin => matches!(
            call.callee,
            "xit"
                | "xtest"
                | "xdescribe"
                | "xcontext"
                | "xshould"
                | "xexpect"
                | "xfeature"
                | "xscenario"
                | "xgiven"
                | "xwhen"
                | "xthen"
        ),
        Lang::Ruby => matches!(
            call.callee,
            "xit" | "xspecify" | "xexample" | "xdescribe" | "xcontext" | "xfeature" | "xscenario"
        ),
        _ => false,
    }
}

/// `test.skip("name", body)` declares a test that never runs. The other forms skip from inside
/// a running test, under a condition or with a reason.
fn skips(call: &Call<'_>) -> bool {
    let named = matches!(
        call.callee,
        "it.skip"
            | "test.skip"
            | "describe.skip"
            | "context.skip"
            | "specify.skip"
            | "suite.skip"
            | "test.fixme"
            | "test.describe.skip"
            | "test.describe.fixme"
    );
    let titled = call
        .args
        .first()
        .is_some_and(|arg| matches!(arg.shape, ArgShape::Str { .. } | ArgShape::Concat { .. }));
    named && titled && matches!(call.args.len(), 2 | 3)
}

/// A switched off test with an empty body only reports the skip. Its name says why.
fn placeholder(facts: &FileFacts<'_>, call: &Call<'_>) -> bool {
    if facts.lang == Lang::Ruby {
        return ruby_placeholder(facts, call);
    }
    let last = call
        .args
        .iter()
        .map(|arg| arg.end_line)
        .fold(call.pos.line, u32::max);
    let body = facts
        .functions
        .iter()
        .filter(|function| function.pos.byte > call.pos.byte && function.pos.line <= last)
        .min_by_key(|function| function.pos.byte)
        .and_then(|function| {
            facts
                .source
                .get(function.body_start_byte as usize..function.end_byte as usize)
        });
    body.is_some_and(|text| {
        text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '{' | '}'))
            .is_empty()
    })
}

fn ruby_placeholder(facts: &FileFacts<'_>, call: &Call<'_>) -> bool {
    let Some(rest) = facts.source.get(call.pos.byte as usize..) else {
        return false;
    };
    let Some((body, braces)) = ruby_block_body(rest) else {
        return false;
    };
    empty_ruby_block_body(body, braces)
}

fn ruby_block_body(rest: &str) -> Option<(&str, bool)> {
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
                let len = ruby_percent_literal_len(&rest[at..])?;
                at += len;
                continue;
            }
            b'<' if bytes.get(at + 1) == Some(&b'<') => return None,
            b'(' => parens += 1,
            b')' => parens = parens.saturating_sub(1),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'{' if parens == 0 && brackets == 0 => return Some((&rest[at + 1..], true)),
            b'd' if parens == 0 && brackets == 0 && ruby_keyword_at(rest, at, "do") => {
                return Some((&rest[at + 2..], false));
            }
            _ => {}
        }
        at += 1;
    }
    None
}

fn ruby_percent_literal_len(text: &str) -> Option<usize> {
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

fn ruby_keyword_at(text: &str, at: usize, keyword: &str) -> bool {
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

fn empty_ruby_block_body(body: &str, braces: bool) -> bool {
    let mut at = ruby_body_padding(body, 0);
    let bytes = body.as_bytes();
    if bytes.get(at) == Some(&b'|') {
        let Some(end) = body[at + 1..].find('|') else {
            return false;
        };
        at = ruby_body_padding(body, at + end + 2);
    }
    if braces {
        return bytes.get(at) == Some(&b'}');
    }
    ruby_keyword_at(body, at, "end")
}

fn ruby_body_padding(text: &str, mut at: usize) -> usize {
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

fn marker<'s>(facts: &FileFacts<'s>, function: &Function<'s>) -> Option<Site<'s>> {
    if !function.in_test {
        return None;
    }
    let bottom = function.pos.line;
    // The region of a test starts at its first annotation or attribute.
    let top = facts
        .regions
        .iter()
        .filter(|region| {
            region.role == CodeRole::Test
                && region.end_line == function.end_line
                && region.start_line <= bottom
        })
        .map(|region| region.start_line)
        .max()?;
    (top..=bottom).find_map(|line| {
        let start = *facts.line_starts.get(line.checked_sub(1)? as usize)?;
        let text = facts.source.get(start as usize..)?.lines().next()?;
        let (at, name) = bare_marker(facts.lang, text)?;
        let pos = Pos {
            line,
            byte: start + u32::try_from(at).ok()?,
        };
        Some(Site {
            pos,
            name,
            top,
            bottom,
        })
    })
}

/// Finds `@Disabled`, `@Ignore` or `#[ignore]` without a reason among the annotations that
/// open a line.
fn bare_marker(lang: Lang, line: &str) -> Option<(usize, &str)> {
    if !matches!(lang, Lang::Java | Lang::Kotlin | Lang::Rust) {
        return None;
    }
    let mut rest = line.trim_start();
    loop {
        let found = annotation(lang, rest)?;
        let disables = match lang {
            Lang::Rust => found.name == "ignore",
            _ => matches!(found.name.rsplit('.').next(), Some("Disabled" | "Ignore")),
        };
        if disables {
            let token = match lang {
                Lang::Rust => &rest[..found.len],
                _ => &rest[..1 + found.name.len()],
            };
            let bare = found.args.trim().is_empty() || empty_reason(found.args);
            return bare.then_some((line.len() - rest.len(), token));
        }
        rest = rest[found.len..].trim_start();
    }
}

fn empty_reason(args: &str) -> bool {
    let reason = args.trim().trim_start_matches('=').trim();
    reason == "\"\"" || reason == "''"
}

struct Annotation<'s> {
    name: &'s str,
    args: &'s str,
    len: usize,
}

/// The annotation or attribute that opens `text`. Arguments that do not close on the line
/// give `None`, because the reason may follow on the next line.
fn annotation(lang: Lang, text: &str) -> Option<Annotation<'_>> {
    let word = |text: &str| {
        text.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.')))
            .unwrap_or(text.len())
    };
    if lang == Lang::Rust {
        let list = text
            .strip_prefix('#')
            .filter(|list| list.starts_with('['))?;
        let close = closing(lang, list)?;
        let body = list[1..close].trim();
        let name = &body[..word(body)];
        return Some(Annotation {
            name,
            args: &body[name.len()..],
            len: close + 2,
        });
    }
    let named = text.strip_prefix('@')?;
    let name = &named[..word(named)];
    let after = &named[name.len()..];
    let gap = after.len() - after.trim_start().len();
    if name.is_empty() || !after[gap..].starts_with('(') {
        return (!name.is_empty()).then_some(Annotation {
            name,
            args: "",
            len: 1 + name.len(),
        });
    }
    let close = closing(lang, &after[gap..])?;
    Some(Annotation {
        name,
        args: &after[gap + 1..gap + close],
        len: 1 + name.len() + gap + close + 1,
    })
}

/// Offset of the bracket that closes the bracket `text` opens with.
fn closing(lang: Lang, text: &str) -> Option<usize> {
    let mut quotes = Quotes::of(lang);
    let mut depth = 0_u32;
    for (at, ch) in text.char_indices() {
        if !quotes.code(ch) {
            continue;
        }
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// Tracks the string literal that a scan of one line is inside.
struct Quotes {
    marks: &'static [char],
    open: Option<char>,
    escaped: bool,
}

impl Quotes {
    fn of(lang: Lang) -> Quotes {
        Quotes {
            // A Rust `'` opens a lifetime more often than a character.
            marks: match lang {
                Lang::Rust => &['"'],
                _ => &['"', '\'', '`'],
            },
            open: None,
            escaped: false,
        }
    }

    /// Whether `ch` is outside a string literal.
    fn code(&mut self, ch: char) -> bool {
        let Some(quote) = self.open else {
            self.open = self.marks.contains(&ch).then_some(ch);
            return self.open.is_none();
        };
        if self.escaped {
            self.escaped = false;
        } else if ch == '\\' {
            self.escaped = true;
        } else if ch == quote {
            self.open = None;
        }
        false
    }
}

/// A comment right above the head, inside it, or after the switch on its line is the reason.
fn explained(facts: &FileFacts<'_>, site: &Site<'_>) -> bool {
    let near = facts
        .body_comments
        .iter()
        .any(|comment| comment.end_line + 1 >= site.top && comment.pos.line <= site.bottom);
    let rest = facts.source.get(site.pos.byte as usize..);
    let rest = rest
        .and_then(|rest| rest.lines().next())
        .unwrap_or_default();
    near || head_comment(facts, site) || trailing_comment(facts.lang, rest)
}

fn head_comment(facts: &FileFacts<'_>, site: &Site<'_>) -> bool {
    let first = site.top.saturating_sub(1).max(1);
    (first..=site.bottom).any(|line| {
        let Some(start) = facts.line_starts.get(line.saturating_sub(1) as usize) else {
            return false;
        };
        facts
            .source
            .get(*start as usize..)
            .and_then(|rest| rest.lines().next())
            .is_some_and(|text| trailing_comment(facts.lang, text))
    })
}

fn trailing_comment(lang: Lang, rest: &str) -> bool {
    if matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
        return script_trailing_comment(lang, rest);
    }
    let mut quotes = Quotes::of(lang);
    let mut slash = None;
    for (at, ch) in rest.char_indices() {
        if !quotes.code(ch) {
            continue;
        }
        let opens = match (lang, ch) {
            (Lang::Ruby, _) => ch == '#',
            (_, '/' | '*') => slash == Some(at),
            _ => false,
        };
        if opens {
            return true;
        }
        slash = (ch == '/').then_some(at + 1);
    }
    // A quote left open means the scan lost track of the literals, so any opener counts.
    quotes.open.is_some()
        && match lang {
            Lang::Ruby => rest.contains('#'),
            _ => rest.contains("//") || rest.contains("/*"),
        }
}

fn script_trailing_comment(lang: Lang, rest: &str) -> bool {
    let mut quotes = Quotes::of(lang);
    let mut chars = rest.char_indices().peekable();
    let mut regex = false;
    let mut regex_class = false;
    let mut regex_escaped = false;
    let mut previous = None;
    let mut word = String::new();
    while let Some((_, ch)) = chars.next() {
        if regex {
            if regex_escaped {
                regex_escaped = false;
            } else if ch == '\\' {
                regex_escaped = true;
            } else if ch == '[' {
                regex_class = true;
            } else if ch == ']' {
                regex_class = false;
            } else if ch == '/' && !regex_class {
                regex = false;
                previous = Some('/');
                word.clear();
            }
            continue;
        }
        if !quotes.code(ch) {
            continue;
        }
        if ch == '/' {
            if matches!(chars.peek().copied().map(|(_, next)| next), Some('/' | '*')) {
                return true;
            }
            if script_regex_opens(previous, &word) {
                regex = true;
                regex_class = false;
                regex_escaped = false;
                continue;
            }
        }
        if ch.is_whitespace() {
            continue;
        }
        if ch.is_alphanumeric() || matches!(ch, '_' | '$') {
            word.push(ch);
        } else {
            word.clear();
        }
        previous = Some(ch);
    }
    false
}

fn script_regex_opens(previous: Option<char>, word: &str) -> bool {
    match previous {
        None => true,
        Some(
            '(' | '[' | '{' | '=' | ':' | ',' | ';' | '!' | '&' | '|' | '?' | '+' | '-' | '*' | '%'
            | '^' | '~' | '<' | '>',
        ) => true,
        Some(_) => matches!(
            word,
            "return" | "throw" | "case" | "delete" | "void" | "typeof" | "yield" | "await"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_marker_without_a_reason() {
        let cases = [
            (Lang::Java, "    @Disabled", Some((4, "@Disabled"))),
            (
                Lang::Java,
                "@Test @Ignore public void x() {",
                Some((6, "@Ignore")),
            ),
            (
                Lang::Java,
                "@org.junit.Ignore",
                Some((0, "@org.junit.Ignore")),
            ),
            (Lang::Kotlin, "  @Disabled // flaky", Some((2, "@Disabled"))),
            (Lang::Java, "@Disabled()", Some((0, "@Disabled"))),
            (Lang::Java, "@Disabled(\"\")", Some((0, "@Disabled"))),
            (Lang::Kotlin, "@Ignore( )", Some((0, "@Ignore"))),
            (
                Lang::Java,
                "@Test(timeout = 1000) @Ignore",
                Some((22, "@Ignore")),
            ),
            (
                Lang::Java,
                "@Tag(\"slow (db)\") @Disabled void x() {",
                Some((18, "@Disabled")),
            ),
            (Lang::Rust, "    #[ignore]", Some((4, "#[ignore]"))),
            (
                Lang::Rust,
                "#[ignore = \"\"]",
                Some((0, "#[ignore = \"\"]")),
            ),
            (
                Lang::Rust,
                "#[test] #[ignore] fn x() {}",
                Some((8, "#[ignore]")),
            ),
        ];
        for (lang, line, expected) in cases {
            assert_eq!(bare_marker(lang, line), expected, "{line}");
        }
    }

    #[test]
    fn skips_a_marker_with_a_reason_or_another_name() {
        let cases = [
            (Lang::Java, "@Disabled(\"flaky on CI\")"),
            (Lang::Java, "@Ignore (\"flaky on CI\")"),
            (Lang::Java, "@Disabled(value = \"flaky (CI)\")"),
            (Lang::Java, "@Disabled("),
            (Lang::Java, "@DisabledOnOs(OS.WINDOWS)"),
            (Lang::Java, "@DisabledIfApiServerTest"),
            (Lang::Java, "@Tag(\"about @Ignore\") void x() {"),
            (Lang::Java, "public void ignore() {"),
            (Lang::Kotlin, "@Test fun disabled() {"),
            (Lang::Rust, "#[ignore = \"needs a database\"]"),
            (Lang::Rust, "#[cfg_attr(windows, ignore)]"),
            (Lang::Rust, "#[cfg(feature = \"a]b\")] #[ignore = \"slow\"]"),
            (Lang::Python, "@Ignore"),
        ];
        for (lang, line) in cases {
            assert_eq!(bare_marker(lang, line), None, "{line}");
        }
    }

    #[test]
    fn empty_ruby_spec_blocks_are_placeholders() {
        let empty = [
            "xit \"waits\" do; end",
            "xit \"waits\" do\nend",
            "xit \"waits\" do |result|\nend",
            "xit \"waits\" { }",
            "xit \"do is text\" do; end",
            "xit %q{} do; end",
        ];
        for source in empty {
            let (body, braces) = ruby_block_body(source).expect(source);
            assert!(empty_ruby_block_body(body, braces), "{source}");
        }
        let nonempty = [
            "xit \"waits\" do\n  expect(result).to be true\nend",
            "xit \"waits\" { expect(result).to be true }",
            "xit \"waits\" do |result|\n  result\nend",
        ];
        for source in nonempty {
            let (body, braces) = ruby_block_body(source).expect(source);
            assert!(!empty_ruby_block_body(body, braces), "{source}");
        }
    }

    #[test]
    fn a_comment_opener_inside_a_string_is_not_a_comment() {
        let cases = [
            (
                Lang::TypeScript,
                "it.skip(\"https://example.com\", () => {",
                false,
            ),
            (Lang::TypeScript, "it.skip('a /* b */ c', () => {", false),
            (
                Lang::TypeScript,
                "it.skip(\"trims\", () => { // waits for the parser",
                true,
            ),
            (
                Lang::TypeScript,
                "it.skip(\"doesn't trim\", () => { /* flaky */",
                true,
            ),
            (Lang::TypeScript, "it.skip(\"a\", () => 6 / 3 * 2);", false),
            (
                Lang::TypeScript,
                "it.skip(\"punctuation\", () => expect(/[/*]/.test(input)).toBe(true));",
                false,
            ),
            (Lang::Ruby, "xit \"keeps the # sign\" do", false),
            (Lang::Ruby, "xit \"trims\" do # waits for the parser", true),
            (Lang::Rust, "#[ignore] fn keeps<'a>() {} // slow", true),
            (
                Lang::TypeScript,
                "it.skip(\"quote\", () => expect(/'/.test(a)).toBe(true)); // parser fix",
                true,
            ),
            (Lang::Ruby, "xit %q{doesn't work} do # parser issue", true),
            (Lang::Java, "@Disabled // flaky", true),
        ];
        for (lang, rest, expected) in cases {
            assert_eq!(trailing_comment(lang, rest), expected, "{rest}");
        }
    }
}
