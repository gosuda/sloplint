use unicase::UniCase;

use super::super::comments::protected_prefix;

#[derive(PartialEq, Eq, Hash)]
pub(super) enum Key<'s> {
    Decimal(UniCase<&'s str>, UniCase<&'s str>),
    Named(UniCase<&'s str>),
    Letter,
    Roman,
    Transition,
}

pub(super) struct Heading<'s> {
    primary: (Key<'s>, u8),
    alternate: Option<(Key<'s>, u8)>,
}

impl<'s> Heading<'s> {
    fn new(key: Key<'s>, rank: u8) -> Self {
        Self {
            primary: (key, rank),
            alternate: None,
        }
    }

    pub(super) fn readings(self) -> impl Iterator<Item = (Key<'s>, u8)> {
        std::iter::once(self.primary).chain(self.alternate)
    }
}

pub(super) fn parse(text: &str) -> Option<Heading<'_>> {
    let (line, closer) = match text.chars().next()? {
        '[' => (&text[1..], Some(']')),
        '(' => (&text[1..], Some(')')),
        _ => (text, None),
    };
    let (prefix, tail) = word(line.trim_start());
    let rest = tail.trim_start();
    let rest = rest.strip_prefix('#').unwrap_or(rest).trim_start();
    if rest.starts_with(|c: char| c.is_ascii_digit()) {
        return decimal(prefix, tail, rest, closer);
    }
    if prefix.is_empty() {
        return None;
    }
    if delimited(tail.trim_start(), closer) {
        return enumerator(prefix);
    }
    if closer.is_some() {
        return None;
    }
    worded(prefix, tail, rest)
}

fn worded<'s>(prefix: &'s str, tail: &str, rest: &str) -> Option<Heading<'s>> {
    if tail.strip_prefix(',').is_some_and(title) {
        return transition(prefix);
    }
    let (number, title) = word(rest);
    if number.is_empty() || !delimited(title.trim_start(), None) {
        return None;
    }
    let rank = position(number, &CARDINALS)?;
    Some(Heading::new(Key::Named(UniCase::new(prefix)), rank))
}

fn decimal<'s>(
    prefix: &'s str,
    after_prefix: &str,
    rest: &'s str,
    closer: Option<char>,
) -> Option<Heading<'s>> {
    let digits = rest.bytes().take(3).take_while(u8::is_ascii_digit).count();
    if digits > 2 {
        return None;
    }
    let (number, after) = rest.split_at(digits);
    let (suffix, tail) = word(after);
    let compact = !prefix.is_empty() && after_prefix.len() == rest.len();
    if !compact && !suffix.is_empty() && !suffix_label(suffix) {
        return None;
    }
    let title = tail.trim_start();
    let named = compact || (!prefix.is_empty() && suffix.is_empty());
    let marker_only = matches!(title, "" | ":" | "：");
    let spaced_title = tail.len() > title.len() && title_case(title) && !protected_prefix(title);
    let weak = closer.is_none() && named && (marker_only || spaced_title);
    if !weak && !delimited(title, closer) {
        return None;
    }
    let key = Key::Decimal(UniCase::new(prefix), UniCase::new(suffix));
    Some(Heading::new(key, number.parse().ok()?))
}

fn word(text: &str) -> (&str, &str) {
    let Some(tail) = text.strip_prefix(char::is_alphabetic) else {
        return ("", text);
    };
    let rest = tail.trim_start_matches(|c: char| {
        c.is_alphabetic() || (!c.is_ascii() && !c.is_numeric() && unicode_ident::is_xid_continue(c))
    });
    text.split_at(text.len() - rest.len())
}

fn suffix_label(suffix: &str) -> bool {
    suffix.chars().all(uncased)
        && suffix
            .chars()
            .filter(|&c| unicode_ident::is_xid_start(c))
            .nth(1)
            .is_some()
}

fn uncased(c: char) -> bool {
    !c.is_uppercase() && !c.is_lowercase()
}

fn title_case(text: &str) -> bool {
    let (first, _) = word(text);
    let mut chars = first.chars();
    match chars.next() {
        Some(c) if c.is_uppercase() => !chars.as_str().is_empty() && chars.all(char::is_lowercase),
        Some(c) => !c.is_lowercase() && chars.all(uncased),
        None => false,
    }
}

fn delimited(text: &str, closer: Option<char>) -> bool {
    let mut chars = text.chars();
    let Some(mark) = chars.next() else {
        return false;
    };
    if let Some(expected) = closer {
        let rest = chars.as_str().trim_start();
        let rest = rest.strip_prefix([':', '：', '.', '-']).unwrap_or(rest);
        return mark == expected && title(rest);
    }
    match mark {
        '.' | '-' if !chars.as_str().starts_with(char::is_whitespace) => false,
        '.' | '-' | ')' | ']' | ':' | '：' | '、' | '。' | '–' | '—' => {
            title(chars.as_str())
        }
        _ => false,
    }
}

fn title(text: &str) -> bool {
    let text = text.trim_start();
    if text.starts_with(char::is_alphabetic) {
        return !protected_prefix(text);
    }
    for (open, close) in [
        ("`", "`"),
        ("**", "**"),
        ("__", "__"),
        ("*", "*"),
        ("_", "_"),
        ("\"", "\""),
        ("'", "'"),
        ("“", "”"),
        ("‘", "’"),
        ("«", "»"),
        ("「", "」"),
    ] {
        if let Some(rest) = text.strip_prefix(open) {
            return rest.split_once(close).is_some_and(|(token, tail)| {
                token.contains(char::is_alphanumeric)
                    && !tail.starts_with(close)
                    && !protected_prefix(token.trim_start())
            });
        }
    }
    false
}

fn enumerator(token: &str) -> Option<Heading<'_>> {
    if let [letter] = token.as_bytes()
        && letter.is_ascii_alphabetic()
    {
        let mut heading = Heading::new(Key::Letter, letter.to_ascii_uppercase() - b'A');
        heading.alternate = roman(token).map(|rank| (Key::Roman, rank));
        return Some(heading);
    }
    roman(token)
        .map(|rank| Heading::new(Key::Roman, rank))
        .or_else(|| transition(token))
}

fn roman(token: &str) -> Option<u8> {
    const TENS: [&str; 10] = ["", "X", "XX", "XXX", "XL", "L", "LX", "LXX", "LXXX", "XC"];
    const ONES: [&str; 10] = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX"];
    let rest = token.trim_start_matches(['x', 'X', 'l', 'L', 'c', 'C']);
    let tens = &token[..token.len() - rest.len()];
    Some(position(tens, &TENS)? * 10 + position(rest, &ONES)?)
}

const CARDINALS: [&str; 11] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];

fn transition(token: &str) -> Option<Heading<'_>> {
    const MARKERS: [&str; 13] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth", "next", "then", "finally",
    ];
    Some(Heading::new(Key::Transition, position(token, &MARKERS)?))
}

fn position(token: &str, words: &[&str]) -> Option<u8> {
    let index = words
        .iter()
        .position(|word| token.eq_ignore_ascii_case(word))?;
    u8::try_from(index).ok()
}
