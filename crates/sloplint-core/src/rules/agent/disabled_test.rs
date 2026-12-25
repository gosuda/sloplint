use crate::config::Strictness;
use crate::facts::{Arg, ArgShape, Call, FileFacts, Function, Pos};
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
                bottom: call.pos.line,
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
    let is_body = |arg: &Arg<'_>| matches!(arg.shape, ArgShape::CodeBody);
    named && call.args.last().is_some_and(is_body) && !call.args.first().is_some_and(is_body)
}

/// A switched off test with an empty body only reports the skip. Its name says why.
fn placeholder(facts: &FileFacts<'_>, call: &Call<'_>) -> bool {
    let body = facts
        .functions
        .iter()
        .filter(|function| function.pos.line == call.pos.line && function.pos.byte > call.pos.byte)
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

/// Finds `@Disabled`, `@Ignore` or `#[ignore]` without a reason argument among the annotations
/// that open a line.
fn bare_marker(lang: Lang, line: &str) -> Option<(usize, &str)> {
    let opener = match lang {
        Lang::Java | Lang::Kotlin => "@",
        Lang::Rust => "#[",
        _ => return None,
    };
    let mut rest = line.trim_start();
    loop {
        let token = rest.split_whitespace().next()?;
        if !token.starts_with(opener) || token.contains('(') {
            return None;
        }
        let after = &rest[token.len()..];
        let found = match lang {
            Lang::Rust => token == "#[ignore]",
            _ => matches!(token.rsplit(['@', '.']).next(), Some("Disabled" | "Ignore")),
        };
        if found {
            let reasoned = after.trim_start().starts_with('(');
            return (!reasoned).then_some((line.len() - rest.len(), token));
        }
        rest = after.trim_start();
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
    let trailing = match facts.lang {
        Lang::Ruby => rest.contains(" # "),
        _ => rest.contains("//") || rest.contains("/*"),
    };
    near || trailing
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
            (Lang::Rust, "    #[ignore]", Some((4, "#[ignore]"))),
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
            (Lang::Java, "@DisabledOnOs(OS.WINDOWS)"),
            (Lang::Java, "@DisabledIfApiServerTest"),
            (Lang::Java, "@Tag(\"about @Ignore\") void x() {"),
            (Lang::Java, "public void ignore() {"),
            (Lang::Kotlin, "@Test fun disabled() {"),
            (Lang::Rust, "#[ignore = \"needs a database\"]"),
            (Lang::Rust, "#[cfg_attr(windows, ignore)]"),
            (Lang::Python, "@Ignore"),
        ];
        for (lang, line) in cases {
            assert_eq!(bare_marker(lang, line), None, "{line}");
        }
    }
}
