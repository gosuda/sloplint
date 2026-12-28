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
        comments: Vec::new(),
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
        shape: ArgShape::Str { longest_static: 0 },
        start_line: 1,
        end_line: 1,
    };
    Call {
        pos: Pos { line: 1, byte: 0 },
        end_line: 1,
        end_byte: source.len() as u32,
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
