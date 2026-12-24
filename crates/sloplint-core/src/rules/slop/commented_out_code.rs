use super::{comments, step_comment};
use crate::facts::FileFacts;
use crate::finding::{Finding, Severity};
use crate::rules::{Build, EmptyOptions, FileRule, RuleInfo, Settings, parse_options};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/commented-out-code",
    summary: "comment blocks that hold disabled code",
    why: "Disabled code is not compiled or tested, and version control already keeps the old text.",
    build: Build::File(build),
    ..step_comment::INFO
};

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(CommentedOutCode))
}

struct CommentedOutCode;

impl FileRule for CommentedOutCode {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        for group in comments::groups(facts) {
            let first = group[0].text;
            if comments::is_directive(first)
                || ["/**", "///", "//!", "##"]
                    .iter()
                    .any(|doc| first.starts_with(doc))
            {
                continue;
            }
            let mut statements = 0;
            let mut prose = false;
            for line in group
                .iter()
                .flat_map(|comment| comments::lines(comment.text))
            {
                if comments::protected(line)
                    || illustrates(line)
                    || !(statement(line) || fragment(line))
                {
                    prose = true;
                    break;
                }
                statements += usize::from(statement(line));
            }
            if !prose && statements >= 1 {
                out.push(Finding::at(
                    facts,
                    group[0].pos,
                    INFO.id,
                    Severity::Info,
                    "comment holds disabled code".to_owned(),
                    "delete the code, or restore it and test it".to_owned(),
                ));
            }
        }
    }
}

fn name(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with(|c: char| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | ':' | '[' | ']'))
}

fn call(text: &str) -> bool {
    text.split_once('(').is_some_and(|(callee, rest)| {
        rest.ends_with(')') && name(callee.trim_start_matches("await "))
    })
}

fn illustrates(line: &str) -> bool {
    line.contains("://") || line.contains("...") || line.contains('…')
}

fn code_head(head: &str) -> bool {
    const GLUE: &[&str] = &[
        "a", "an", "the", "to", "as", "of", "is", "or", "and", "in", "on", "like", "with", "see",
        "same", "use", "uses", "call", "calls",
    ];
    let mut tokens = head.split_whitespace().rev();
    tokens.next().is_some()
        && tokens.clone().count() <= 2
        && tokens
            .all(|token| token.chars().all(|c| c.is_ascii_lowercase()) && !GLUE.contains(&token))
}

fn statement(line: &str) -> bool {
    if let Some(header) = line.strip_suffix('{') {
        return header.trim_end().ends_with(')');
    }
    if let Some(body) = line.strip_suffix(';') {
        let body = body.trim_end();
        return match body.split_once('=') {
            Some((target, value)) => !target.trim().is_empty() && !value.trim().is_empty(),
            None => {
                body.ends_with(')')
                    && body
                        .split_once('(')
                        .is_some_and(|(head, _)| head.is_empty() || code_head(head))
            }
        };
    }
    if call(line) {
        return true;
    }
    line.split_once(" = ").is_some_and(|(target, value)| {
        let target = target.rsplit(' ').next().unwrap_or_default();
        let value = value.trim();
        name(target)
            && (call(value)
                || name(value)
                || value.starts_with(['"', '\'', '[', '{'])
                || value.parse::<f64>().is_ok())
    })
}

fn fragment(line: &str) -> bool {
    line.strip_suffix(';')
        .is_some_and(|body| body.split_whitespace().count() <= 2 && !body.contains(['.', ',']))
        || matches!(
            line,
            "}" | "{" | "})" | "});" | "};" | ")" | ");" | "]" | "];"
        )
        || line.ends_with(['{', ','])
        || line
            .strip_suffix(':')
            .is_some_and(|head| head.ends_with(')') || head == "else")
        || line.starts_with("} ")
}
