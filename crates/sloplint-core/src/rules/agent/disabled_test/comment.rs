use crate::lang::Lang;

pub(super) struct Quotes {
    marks: &'static [char],
    open: Option<char>,
    escaped: bool,
}

impl Quotes {
    pub(super) fn of(lang: Lang) -> Quotes {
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
    pub(super) fn code(&mut self, ch: char) -> bool {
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

pub(super) fn script_tail_comment(text: &str) -> bool {
    let after_close = text
        .match_indices("//")
        .chain(text.match_indices("/*"))
        .any(|(at, _)| text[..at].contains(')'));
    after_close
        || text.rfind(')').is_some_and(|close| {
            let before = &text[..close];
            before
                .find("/*")
                .is_some_and(|open| before[open + 2..].contains("*/"))
        })
}

pub(super) fn trailing_comment(lang: Lang, rest: &str) -> bool {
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
    let mut previous: Option<char> = None;
    let mut word = String::new();
    while let Some((at, ch)) = chars.next() {
        let next = chars.peek().copied().map(|(_, next)| next);
        let short_year = ch == '\''
            && next.is_some_and(|next| next.is_ascii_digit())
            && rest.get(at + 1..).is_some_and(|after| {
                let digits = after.chars().take_while(|ch| ch.is_ascii_digit()).count();
                let following = after.chars().nth(digits);
                digits == 2
                    && !matches!(
                        following,
                        Some(ch) if ch.is_alphanumeric() || matches!(ch, '\'' | '/' | '\\')
                    )
            });
        let contraction = ch == '\''
            && (short_year
                || (rest
                    .get(..at)
                    .and_then(|before| before.chars().next_back())
                    .is_some_and(|last| last.is_alphanumeric())
                    && next.is_some_and(|next| next.is_alphanumeric())));
        if contraction {
            word.clear();
            previous = Some(ch);
            continue;
        }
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
            let closes_jsx_tag = rest.get(..at).is_some_and(|before| before.ends_with('<'));
            if !closes_jsx_tag && script_regex_opens(previous, &word) {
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
