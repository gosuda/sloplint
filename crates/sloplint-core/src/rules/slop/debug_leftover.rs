use crate::config::Strictness;
use crate::facts::{ArgShape, Call, CallKind, FileFacts, Function};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{CodeRole, RolePolicy, Shift};
use crate::rules::{
    Build, EmptyOptions, Family, FileRule, Preset, RuleInfo, Settings, parse_options,
};
use crate::text::identifier_words;

mod python;

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/debug-leftover",
    family: Family::Slop,
    summary: "debugger calls and debug prints left in the code",
    why: "A leftover from debugging halts the program or writes to an output nobody reads.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Keep,
        test: Shift::Keep,
        support: Shift::Keep,
        bench: Shift::Keep,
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
    Ok(Box::new(DebugLeftover))
}

struct DebugLeftover;

impl FileRule for DebugLeftover {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        for call in &facts.calls {
            let Some(leftover) = leftover(facts, call) else {
                continue;
            };
            let bang = if call.kind == CallKind::Macro {
                "!"
            } else {
                ""
            };
            let (says, fix) = leftover.advice();
            out.push(Finding::at(
                facts,
                call.pos,
                INFO.id,
                Severity::Info,
                format!("`{}{bang}` {says}", call.callee),
                fix.to_owned(),
            ));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leftover {
    Debugger,
    StackTrace,
    MarkedPrint,
}

impl Leftover {
    fn advice(self) -> (&'static str, &'static str) {
        match self {
            Leftover::Debugger => ("is a debugging call", "remove the call"),
            Leftover::StackTrace => (
                "writes the stack trace to the console",
                "log the error through the logger of the project, or let it propagate",
            ),
            Leftover::MarkedPrint => (
                "prints a message marked as debug output",
                "remove the print, or send the message through the logger of the project",
            ),
        }
    }
}

fn leftover(facts: &FileFacts<'_>, call: &Call<'_>) -> Option<Leftover> {
    if debugger(facts, call) {
        return Some(Leftover::Debugger);
    }
    if stack_trace(facts.lang, call) {
        // A test or a command line tool often has no logger to send the trace to.
        let library = facts.role_at(call.pos.line) == CodeRole::Library;
        let in_entry = enclosing(facts, call).any(|function| function.entry_point);
        return (library && !in_entry).then_some(Leftover::StackTrace);
    }
    if prints(facts, call) && opening(facts, call).is_some_and(marked) {
        // A function named for logging is the logger that writes the level tag.
        let in_logger = enclosing(facts, call).any(|function| logs(function.name));
        return (!in_logger).then_some(Leftover::MarkedPrint);
    }
    None
}

fn enclosing<'a, 's>(
    facts: &'a FileFacts<'s>,
    call: &Call<'_>,
) -> impl Iterator<Item = &'a Function<'s>> {
    let at = call.pos.byte;
    facts
        .functions
        .iter()
        .filter(move |function| function.pos.byte <= at && at < function.end_byte)
}

fn logs(name: &str) -> bool {
    identifier_words(name).any(|word| {
        // Go names such as `Debugf` and `Logln` end with a format suffix.
        let stem = word
            .strip_suffix("ln")
            .or_else(|| word.strip_suffix('f'))
            .unwrap_or(&word);
        matches!(
            stem,
            "debug" | "log" | "logger" | "logging" | "trace" | "verbose"
        )
    })
}

fn debugger(facts: &FileFacts<'_>, call: &Call<'_>) -> bool {
    let names: &[&str] = match facts.lang {
        Lang::Rust if call.kind == CallKind::Macro => &["dbg"],
        Lang::Python => &[
            "breakpoint",
            "pdb.set_trace",
            "ipdb.set_trace",
            "pudb.set_trace",
        ],
        Lang::Ruby => &["binding.pry", "binding.irb", "binding.break", "binding.b"],
        Lang::Php => &["var_dump", "dd", "xdebug_break"],
        Lang::Go => &["spew.Dump", "runtime.Breakpoint"],
        Lang::CSharp => &[
            "Debugger.Break",
            "Debugger.Launch",
            "System.Diagnostics.Debugger.Break",
            "System.Diagnostics.Debugger.Launch",
        ],
        Lang::Dart => &["debugger"],
        _ => return false,
    };
    call.is_simple_path && names.contains(&call.callee) && !python::shadows_breakpoint(facts, call)
}

fn stack_trace(lang: Lang, call: &Call<'_>) -> bool {
    // With an argument the trace goes to a stream the caller chose.
    matches!(lang, Lang::Java | Lang::Kotlin | Lang::Scala)
        && call.args.is_empty()
        && call.callee.rsplit(['.', '?']).next() == Some("printStackTrace")
}

/// Console writes only. A level tag on a logging call is a hand-made log level.
fn prints(facts: &FileFacts<'_>, call: &Call<'_>) -> bool {
    if facts.lang == Lang::Python && python::writes_to_file(facts, call) {
        return false;
    }
    let names: &[&str] = match facts.lang {
        Lang::Rust if call.kind == CallKind::Macro => &["println", "print", "eprintln", "eprint"],
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => &[
            "console.log",
            "console.error",
            "console.warn",
            "console.info",
            "console.debug",
            "console.trace",
        ],
        Lang::Python => &["print"],
        Lang::Go => &["fmt.Println", "fmt.Printf", "fmt.Print"],
        Lang::Java => &[
            "System.out.println",
            "System.out.print",
            "System.out.printf",
            "System.err.println",
            "System.err.print",
            "System.err.printf",
        ],
        Lang::Kotlin => &[
            "println",
            "print",
            "System.out.println",
            "System.err.println",
        ],
        Lang::Scala => &[
            "println",
            "print",
            "Console.println",
            "Console.err.println",
            "System.out.println",
            "System.err.println",
        ],
        Lang::CSharp => &[
            "Console.WriteLine",
            "Console.Write",
            "Console.Error.WriteLine",
        ],
        Lang::Ruby => &["puts", "print", "p", "pp", "warn"],
        Lang::Swift => &["print", "debugPrint"],
        Lang::Dart => &["print", "debugPrint"],
        _ => return false,
    };
    names.contains(&call.callee)
}

/// The text that opens a string literal passed as the first argument.
fn opening<'s>(facts: &FileFacts<'s>, call: &Call<'_>) -> Option<&'s str> {
    if matches!(facts.lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript) {
        let first = call.args.first()?;
        if !matches!(first.shape, ArgShape::Str { .. } | ArgShape::Concat { .. }) {
            return None;
        }
    }
    let rest = facts.source.get(call.pos.byte as usize..)?;
    let rest = rest.strip_prefix(call.callee)?;
    let rest = rest.strip_prefix('!').unwrap_or(rest).trim_start();
    let openers: &[char] = match call.kind {
        CallKind::Macro => &['(', '[', '{'],
        _ => &['('],
    };
    let mut rest = past_comments(facts.lang, rest.strip_prefix(openers).unwrap_or(rest));
    while let Some(inner) = rest.strip_prefix('(') {
        rest = past_comments(facts.lang, inner);
    }
    // Prefixes such as `f"`, `s"`, `$"` and `r#"` come before the quote.
    let rest = rest.trim_start_matches(|ch: char| ch.is_ascii_alphabetic() || "$@#".contains(ch));
    let quote = rest.chars().next().filter(|ch| "\"'`".contains(*ch))?;
    Some(rest.trim_start_matches(quote))
}

fn past_comments(lang: Lang, mut rest: &str) -> &str {
    let line = match lang {
        Lang::Python | Lang::Ruby => "#",
        _ => "//",
    };
    loop {
        rest = rest.trim_start();
        let comment = if rest.starts_with(line) {
            rest.split_once('\n')
        } else {
            rest.strip_prefix("/*")
                .and_then(|block| block.split_once("*/"))
                // A nested comment may still be open after its first closer.
                .filter(|(body, _)| !body.contains("/*"))
        };
        let Some((_, after)) = comment else {
            return rest;
        };
        rest = after;
    }
}

fn marked(text: &str) -> bool {
    let text = text.trim_start();
    let bracketed = text.strip_prefix(['[', '(', '<']);
    let word = bracketed.unwrap_or(text);
    let Some(head) = word
        .get(..5)
        .filter(|head| head.eq_ignore_ascii_case("debug"))
    else {
        return false;
    };
    match word[5..].chars().next() {
        Some(next) if next.is_ascii_alphabetic() => false,
        // Lower case `debug` is also an ordinary word that opens a sentence.
        _ if head == "DEBUG" => true,
        Some(':') => true,
        Some(']' | ')' | '>') => bracketed.is_some(),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
