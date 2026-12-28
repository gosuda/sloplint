use crate::config::Strictness;
use crate::facts::{Call, CallKind, FileFacts, Function};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{CodeRole, RolePolicy, Shift};
use crate::rules::{
    Build, EmptyOptions, Family, FileRule, Preset, RuleInfo, Settings, parse_options,
};
use crate::text::identifier_words;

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
    if debugger(facts.lang, call) {
        return Some(Leftover::Debugger);
    }
    if stack_trace(facts.lang, call) {
        // A test or a command line tool often has no logger to send the trace to.
        let library = facts.role_at(call.pos.line) == CodeRole::Library;
        let in_entry = enclosing(facts, call).any(|function| function.entry_point);
        return (library && !in_entry).then_some(Leftover::StackTrace);
    }
    if prints(facts.lang, call) && opening(facts, call).is_some_and(marked) {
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

fn debugger(lang: Lang, call: &Call<'_>) -> bool {
    let names: &[&str] = match lang {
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
    call.is_simple_path && names.contains(&call.callee)
}

fn stack_trace(lang: Lang, call: &Call<'_>) -> bool {
    // With an argument the trace goes to a stream the caller chose.
    matches!(lang, Lang::Java | Lang::Kotlin | Lang::Scala)
        && call.args.is_empty()
        && call.callee.rsplit(['.', '?']).next() == Some("printStackTrace")
}

/// Console writes only. A level tag on a logging call is a hand-made log level.
fn prints(lang: Lang, call: &Call<'_>) -> bool {
    let names: &[&str] = match lang {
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
    let rest = facts.source.get(call.pos.byte as usize..)?;
    let rest = rest.strip_prefix(call.callee)?;
    let rest = rest.strip_prefix('!').unwrap_or(rest).trim_start();
    let openers: &[char] = match call.kind {
        CallKind::Macro => &['(', '[', '{'],
        _ => &['('],
    };
    let rest = past_comments(facts.lang, rest.strip_prefix(openers).unwrap_or(rest));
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
mod tests {
    use super::*;
    use crate::facts::{Arg, ArgShape, Pos, Visibility};
    use crate::finding::line_starts;

    fn facts<'s>(
        lang: Lang,
        path: &'static str,
        role: CodeRole,
        source: &'s str,
        functions: Vec<Function<'s>>,
        calls: Vec<Call<'s>>,
    ) -> FileFacts<'s> {
        FileFacts {
            lang,
            path,
            source,
            line_starts: line_starts(source),
            line_identities: std::collections::HashMap::new(),
            role,
            regions: Vec::new(),
            line_count: source.lines().count() as u32,
            package: String::new(),
            is_generated: false,
            functions,
            calls,
            bindings: Vec::new(),
            imports: Vec::new(),
            types: Vec::new(),
            impls: Vec::new(),
            wildcard_arms: Vec::new(),
            handlers: Vec::new(),
            closure_scopes: Vec::new(),
            function_symbols: Default::default(),
            redundant_elses: Vec::new(),
            blocking_sleeps: Vec::new(),
            assertions: Vec::new(),
            field_copies: Vec::new(),
            field_copy_origins: std::collections::HashMap::new(),
            dynamic_symbols: Vec::new(),
            ambient: Vec::new(),
            body_comments: Vec::new(),
            type_module: None,
            barrel: None,
            has_inline_tests: false,
        }
    }

    fn function<'s>(source: &'s str, name: &'s str, entry_point: bool) -> Function<'s> {
        Function {
            body_start_byte: 0,
            end_byte: source.len() as u32,
            shadow_params: Vec::new(),
            name,
            pos: Pos { line: 1, byte: 0 },
            doc: Vec::new(),
            doc_pos: None,
            visibility: Visibility::Private,
            signature_forced: false,
            entry_point,
            in_test: false,
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            is_method: false,
            receiver: None,
            params: Vec::new(),
            return_type: None,
            untyped_throws: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            deepest_line: 1,
            end_line: 1,
            has_value_return: false,
            sole_call: None,
        }
    }

    /// The call that `source` opens with, with `args` arguments.
    fn call<'s>(source: &'s str, kind: CallKind, args: usize) -> Call<'s> {
        let end = source.find(['(', '!', ' ']).unwrap_or(source.len());
        let arg = Arg {
            shape: ArgShape::Other,
            start_line: 1,
            end_line: 1,
        };
        Call {
            pos: Pos { line: 1, byte: 0 },
            callee: &source[..end],
            kind,
            callee_root: None,
            is_simple_path: true,
            initializes_binding: false,
            args: vec![arg; args],
        }
    }

    fn found(lang: Lang, source: &str, kind: CallKind, args: usize) -> Option<Leftover> {
        let call = call(source, kind, args);
        let facts = facts(
            lang,
            "src/lib",
            CodeRole::Library,
            source,
            Vec::new(),
            vec![call.clone()],
        );
        leftover(&facts, &call)
    }

    #[test]
    fn debugger_calls_are_reported_by_exact_name() {
        for (lang, source, kind) in [
            (Lang::Rust, "dbg!(total)", CallKind::Macro),
            (Lang::Python, "breakpoint()", CallKind::Plain),
            (Lang::Python, "pdb.set_trace()", CallKind::Plain),
            (Lang::Ruby, "binding.pry", CallKind::Plain),
            (Lang::Php, "var_dump($total)", CallKind::Plain),
            (Lang::Go, "spew.Dump(total)", CallKind::Plain),
            (Lang::CSharp, "Debugger.Break()", CallKind::Plain),
            (Lang::Dart, "debugger()", CallKind::Plain),
        ] {
            assert_eq!(
                found(lang, source, kind, 0),
                Some(Leftover::Debugger),
                "{source}"
            );
        }
        for (lang, source, kind) in [
            (Lang::Rust, "dbg(total)", CallKind::Plain),
            (Lang::Python, "self.breakpoint()", CallKind::Plain),
            (Lang::Go, "breakpoint()", CallKind::Plain),
            (Lang::Ruby, "binding.local_variables", CallKind::Plain),
        ] {
            assert_eq!(found(lang, source, kind, 0), None, "{source}");
        }
    }

    #[test]
    fn a_stack_trace_without_a_target_is_reported() {
        for source in [
            "e.printStackTrace()",
            "e.cause?.printStackTrace()",
            "printStackTrace()",
        ] {
            let call = Call {
                callee: source.trim_end_matches("()"),
                ..call(source, CallKind::Plain, 0)
            };
            let facts = facts(
                Lang::Kotlin,
                "src/Sync.kt",
                CodeRole::Library,
                source,
                Vec::new(),
                vec![call.clone()],
            );
            assert_eq!(
                leftover(&facts, &call),
                Some(Leftover::StackTrace),
                "{source}"
            );
        }
        assert_eq!(
            found(Lang::Java, "e.printStackTrace(out)", CallKind::Plain, 1),
            None
        );
        assert_eq!(
            found(Lang::Python, "e.printStackTrace()", CallKind::Plain, 0),
            None
        );
    }

    #[test]
    fn a_stack_trace_in_a_test_or_an_entry_point_is_accepted() {
        let source = "e.printStackTrace()";
        let call = call(source, CallKind::Plain, 0);
        let test = facts(
            Lang::Java,
            "src/SyncTest.java",
            CodeRole::Test,
            source,
            Vec::new(),
            vec![call.clone()],
        );
        assert_eq!(leftover(&test, &call), None);
        let entry = facts(
            Lang::Java,
            "src/Sync.java",
            CodeRole::Library,
            source,
            vec![function(source, "main", true)],
            vec![call.clone()],
        );
        assert_eq!(leftover(&entry, &call), None);
    }

    #[test]
    fn a_print_that_opens_with_a_debug_marker_is_reported() {
        for (lang, source, kind) in [
            (Lang::Python, "print(\"DEBUG:\", total)", CallKind::Plain),
            (Lang::Python, "print(f'DEBUG {total}')", CallKind::Plain),
            (
                Lang::Rust,
                "eprintln!(\"[DEBUG] {total}\")",
                CallKind::Macro,
            ),
            (Lang::Rust, "println!(r#\"debug: \"#)", CallKind::Macro),
            (
                Lang::Kotlin,
                "println(\"[DEBUG_LOG] total\")",
                CallKind::Plain,
            ),
            (
                Lang::Kotlin,
                "println(\n  \"\"\"DEBUG\"\"\")",
                CallKind::Plain,
            ),
            (Lang::Ruby, "puts \"Debug: #{total}\"", CallKind::Plain),
            (
                Lang::CSharp,
                "Console.WriteLine($\"<debug> {total}\")",
                CallKind::Plain,
            ),
            (
                Lang::TypeScript,
                "console.log(`DEBUG ${total}`)",
                CallKind::Plain,
            ),
            (
                Lang::TypeScript,
                "console.log(/* temporary */ \"DEBUG: total\")",
                CallKind::Plain,
            ),
            (
                Lang::TypeScript,
                "console.log(\n  // temporary\n  \"DEBUG: total\")",
                CallKind::Plain,
            ),
            (
                Lang::Python,
                "print(\n    # temporary\n    \"DEBUG:\", total)",
                CallKind::Plain,
            ),
            (Lang::Rust, "println![\"DEBUG: total\"]", CallKind::Macro),
            (Lang::Rust, "eprintln! {\"DEBUG: total\"}", CallKind::Macro),
        ] {
            assert_eq!(
                found(lang, source, kind, 1),
                Some(Leftover::MarkedPrint),
                "{source}"
            );
        }
    }

    #[test]
    fn other_prints_and_other_calls_stay_silent() {
        for (lang, source) in [
            (Lang::Python, "print(\"Debug mode is on\")"),
            (Lang::Python, "print(\"debug output follows\")"),
            (Lang::Python, "print(\"DEBUGGING the sync\")"),
            (Lang::Python, "print(\"debug]\")"),
            (Lang::Python, "print(total, \"DEBUG\")"),
            (Lang::Python, "print(DEBUG)"),
            (Lang::Python, "getenv(\"DEBUG\")"),
            (Lang::Python, "logger.info(\"DEBUG: total\")"),
            (Lang::TypeScript, "print(\"DEBUG: total\")"),
            (Lang::Python, "print(\"sync: DEBUG\")"),
            (Lang::Go, "log.Printf(\"[DEBUG] total\")"),
            (Lang::Php, "error_log(\"DEBUG: total\")"),
            (Lang::TypeScript, "console.log(/* DEBUG: sizes */ total)"),
            (
                Lang::Kotlin,
                "println(/* a /* b */ \"DEBUG: total\" */ \"ready\")",
            ),
            (Lang::Python, "print(\n    # DEBUG: sizes\n    total)"),
            (Lang::Kotlin, "println [\"DEBUG: total\"]"),
        ] {
            assert_eq!(found(lang, source, CallKind::Plain, 1), None, "{source}");
        }
    }

    #[test]
    fn a_marked_print_inside_a_logging_function_is_the_logger() {
        let source = "console.log(\"[DEBUG]\", message)";
        let call = call(source, CallKind::Plain, 2);
        for (name, expected) in [
            ("debug", None),
            ("writeLog", None),
            ("log_debug", None),
            ("Debugf", None),
            ("Logln", None),
            ("login", Some(Leftover::MarkedPrint)),
            ("syncOrders", Some(Leftover::MarkedPrint)),
        ] {
            let facts = facts(
                Lang::TypeScript,
                "src/sync.ts",
                CodeRole::Library,
                source,
                vec![function(source, name, false)],
                vec![call.clone()],
            );
            assert_eq!(leftover(&facts, &call), expected, "{name}");
        }
    }

    #[test]
    fn the_finding_names_a_macro_with_its_bang() {
        let source = "dbg!(total)";
        let facts = facts(
            Lang::Rust,
            "src/lib.rs",
            CodeRole::Test,
            source,
            Vec::new(),
            vec![call(source, CallKind::Macro, 1)],
        );
        let mut out = Vec::new();
        DebugLeftover.check(&facts, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].message, "`dbg!` is a debugging call");
    }
}
