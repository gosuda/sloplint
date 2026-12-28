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

pub(super) fn trailing_comment(lang: Lang, rest: &str) -> bool {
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
