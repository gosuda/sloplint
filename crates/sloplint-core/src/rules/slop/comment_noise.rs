mod narration;

use super::{comments, echo_comment, step_comment};
use crate::facts::{BodyComment, FileFacts};
use crate::finding::{Finding, Severity};
use crate::rules::{Build, EmptyOptions, FileRule, RuleInfo, Settings, parse_options};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/comment-noise",
    summary: "decorative dividers, empty comments, markers for omitted code and narration that repeats the next operation",
    why: "Decoration and filler make it harder to find comments that explain a constraint.",
    build: Build::File(build),
    ..step_comment::INFO
};

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(CommentNoise))
}

struct CommentNoise;

impl FileRule for CommentNoise {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        let mut docs = facts
            .functions
            .iter()
            .filter_map(|function| Some((function.doc_pos?.byte, function)))
            .peekable();
        for group in comments::groups(facts) {
            if comments::is_directive(group[0].text) {
                continue;
            }
            for paragraph in group.chunk_by(|left, right| {
                left.end_line.saturating_add(1) == right.pos.line
                    && comments::lines(left.text).next().is_some()
                    && comments::lines(right.text).next().is_some()
            }) {
                let Some((message, advice)) = classify(facts, paragraph) else {
                    continue;
                };
                let first = paragraph[0].pos;
                let last = paragraph.last().expect("nonempty comment chunk");
                let end = last.pos.byte as usize + last.text.len();
                let echo = std::iter::from_fn(|| docs.next_if(|&(byte, _)| (byte as usize) < end))
                    .any(|(byte, function)| {
                        byte >= first.byte && echo_comment::is_echo(facts.lang, function)
                    });
                if !echo {
                    out.push(Finding::at(
                        facts,
                        first,
                        INFO.id,
                        Severity::Info,
                        message.to_owned(),
                        advice.to_owned(),
                    ));
                }
            }
        }
    }
}

fn classify(
    facts: &FileFacts<'_>,
    paragraph: &[BodyComment<'_>],
) -> Option<(&'static str, &'static str)> {
    let first = &paragraph[0];
    let mut lines = paragraph
        .iter()
        .flat_map(|comment| comments::lines(comment.text));
    let text = lines.next()?;
    if comments::protected(text) {
        return None;
    }
    if comments::decoration(text) {
        let mut caption = text.chars().any(char::is_alphanumeric);
        let mut closed = true;
        for line in lines {
            if comments::protected(line) {
                return None;
            }
            closed = comments::decoration(line);
            if !closed || line.chars().any(char::is_alphanumeric) {
                if caption || line.contains(['|', '→', '>', '<', '`', '{', '}']) {
                    return None;
                }
                caption = true;
            }
        }
        return closed.then_some((
            "decorative comment divider",
            "remove only the decoration; keep the caption as plain text",
        ));
    }
    if lines.next().is_some() || step_comment::is_heading(text) {
        return None;
    }
    if elision(text) {
        return Some((
            "comment stands in for omitted code",
            "restore the omitted code or remove the marker",
        ));
    }
    if filler(text) {
        return Some((
            "empty placeholder or transition",
            "remove the filler or state the specific work that remains",
        ));
    }
    narration::restates(facts, first, text).then_some((
        "comment restates the next operation",
        "omit the repetition or explain why the operation is necessary",
    ))
}

fn elision(text: &str) -> bool {
    const SUBJECTS: &[&str] = &[
        "code",
        "implementation",
        "logic",
        "file",
        "class",
        "function",
        "functions",
        "method",
        "methods",
        "imports",
        "fields",
        "cases",
        "handlers",
        "tests",
    ];
    const REMAINDERS: &[&str] = &["rest", "remainder", "remaining", "existing", "previous"];
    const DOTTED_REMAINDERS: &[&str] = &["other", "more", "same"];
    const STATES: &[&str] = &[
        "unchanged",
        "unmodified",
        "same",
        "before",
        "omitted",
        "here",
        "brevity",
    ];
    const GLUE: &[&str] = &[
        "the",
        "of",
        "your",
        "this",
        "all",
        "and",
        "as",
        "is",
        "are",
        "for",
        "remain",
        "remains",
        "stay",
        "stays",
        "goes",
        "go",
        "continues",
        "kept",
    ];
    let dotted = text.starts_with("...") || text.starts_with('…');
    let (mut subject, mut remainder, mut state) = (false, false, false);
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        let word = word.to_ascii_lowercase();
        let word = word.as_str();
        let names = SUBJECTS.contains(&word);
        let remains = REMAINDERS.contains(&word) || dotted && DOTTED_REMAINDERS.contains(&word);
        let settles = STATES.contains(&word);
        subject |= names;
        remainder |= remains;
        state |= settles;
        let known = names || remains || settles;
        if !known && !GLUE.contains(&word) {
            return false;
        }
    }
    subject && remainder && (dotted || state)
}

fn filler(text: &str) -> bool {
    let text = text.trim_end_matches([' ', '.', ':', '!', '…']);
    let (lead, rest) = text.split_at(text.find([':', ' ', '\t']).unwrap_or(text.len()));
    let text = if lead.eq_ignore_ascii_case("todo") || lead.eq_ignore_ascii_case("fixme") {
        let rest = rest.trim_start_matches([':', ' ', '\t']);
        if rest.is_empty() || rest.eq_ignore_ascii_case("implement") {
            return true;
        }
        rest
    } else {
        text
    };
    let matches = |phrase: &str| {
        let mut words = text.split_ascii_whitespace();
        phrase.split_ascii_whitespace().all(|expected| {
            words
                .next()
                .is_some_and(|word| word.eq_ignore_ascii_case(expected))
        }) && words.next().is_none()
    };
    [
        "next",
        "now we proceed",
        "now we continue",
        "let's proceed",
        "let's continue",
        "moving on",
        "not yet implemented",
        "to be implemented",
        "placeholder",
        "placeholder code",
        "do something",
        "do stuff",
        "it is important to note that",
        "it's important to note that",
        "it is worth noting that",
        "note that",
    ]
    .into_iter()
    .any(matches)
        || implementation_placeholder(text)
}

fn implementation_placeholder(text: &str) -> bool {
    let mut words = text.split_ascii_whitespace().peekable();
    let mut take = |expected: &str| {
        words
            .next_if(|word| word.eq_ignore_ascii_case(expected))
            .is_some()
    };
    take("please");
    if take("implement") {
        return (take("here") || take("this") || take("me")) && words.next().is_none();
    }
    if !take("insert") {
        take("add");
    }
    take("your");
    if take("implementation") {
        if take("details") {
            return take("go") && take("here") && words.next().is_none();
        }
    } else if !take("code") {
        return false;
    }
    take("goes");
    take("here") && words.next().is_none()
}
