use sloplint::{RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::finding::Severity::{self, Info, Major, Minor};
use sloplint_core::{RuleFilter, RulePattern};

const INVALID: &str = "meta/invalid-suppression";
const UNUSED: &str = "meta/unused-suppression";
const NAME: &str = "grep/generic-name";
const FLAGS: &str = "complexity/boolean-params";

type Hit = (u32, &'static str, Severity);

fn check<const N: usize>(cases: impl Iterator<Item = (&'static str, String, [Hit; N])>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_path_buf();
    let mut files = 0;
    let mut expected = Vec::new();
    for (path, source, hits) in cases {
        std::fs::write(root.join(path), source).expect("write sample");
        files += 1;
        expected.extend(hits.map(|(line, rule, severity)| (path, line, rule, severity)));
    }
    let selectors = [INVALID, UNUSED, NAME, FLAGS, "meta/parse-error"];
    let report = run(&RunOptions {
        cwd: root.clone(),
        root: Some(root),
        mode: Some(Mode::Threshold),
        strictness: Some(Strictness::Strict),
        use_cache: false,
        jobs: 1,
        rule_filter: RuleFilter(
            selectors
                .map(|id| RulePattern::parse(id).expect("rule"))
                .into(),
        ),
        ..RunOptions::default()
    })
    .expect("analyze samples");
    assert_eq!((report.summary.files, report.summary.skipped), (files, 0));
    let mut actual: Vec<_> = report
        .findings
        .iter()
        .map(|f| (&*f.path, f.line, &*f.rule, f.severity))
        .collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(actual, expected);
}

#[test]
fn only_a_valid_covering_line_directive_hides_the_target() {
    let cases = [
        ("Probe.ts", "", "//", "export function handle(): void {}"),
        ("Probe.tsx", "", "//", "export function handle(): void {}"),
        ("Probe.js", "", "//", "export function handle() {}"),
        (
            "Probe.cs",
            "public class Handler {",
            "//",
            "public void Handle() {}\n}",
        ),
        ("Probe.cpp", "", "//", "void handle() {}"),
        ("Probe.m", "", "//", "void handle(void) {}"),
        ("Probe.php", "<?php", "//", "function handle() {}"),
        ("Probe.swift", "", "//", "public func handle() {}"),
        ("Probe.R", "", "#", "handle <- function() {}"),
        (
            "Probe.scala",
            "object Handler {",
            "//",
            "  def handle(): Unit = {}\n}",
        ),
        ("Probe.dart", "", "//", "void handle() {}"),
        ("Probe.zig", "", "//", "pub fn handle() void {}"),
        ("Probe.odin", "package probe", "//", "handle :: proc() {}"),
        ("Probe.bzl", "", "#", "def handle(value):\n    return value"),
        ("Probe.lean", "", "--", "def handle : Nat := 1"),
        (
            "Probe.tla",
            "---- MODULE Probe ----",
            "\\*",
            "Enabled[a, b \\in BOOLEAN] == a \\/ b\n====",
        ),
        (
            "Probe.als",
            "module Probe",
            "//",
            "pred helper[] { some univ }",
        ),
        ("Probe.dfy", "", "//", "method handle() {}"),
        (
            "Probe.rkt",
            "#lang racket",
            ";",
            "(define (handle value) value)\n(provide handle)",
        ),
        ("Probe.nim", "", "#", "proc handle*() = discard"),
    ];
    let samples = cases.into_iter().map(|(path, head, mark, body)| {
        let (rule, severity) = if path == "Probe.tla" {
            (FLAGS, Info)
        } else {
            (NAME, Minor)
        };
        (path, head, mark, body, rule, severity)
    });
    check(
        samples
            .clone()
            .map(|(path, head, mark, body, rule, severity)| {
                let source = format!(
                    "{head}\n\
             {mark} sloplint-allow(nope/rule): required by protocol\n\
             {mark} sloplint-allow({rule}):\n\
             {mark} sloplint-allow({rule}): required by protocol\n\
             \n\
             \n\
             {body}\n"
                );
                let hits = [
                    (2, INVALID, Major),
                    (3, INVALID, Major),
                    (4, UNUSED, Minor),
                    (7, rule, severity),
                ];
                (path, source, hits)
            }),
    );
    check(samples.map(|(path, head, mark, body, rule, _)| {
        let source =
            format!("{head}\n{mark} sloplint-allow({rule}): required by protocol\n{body}\n");
        (path, source, [])
    }));
}

#[test]
fn a_block_closer_is_not_a_reason_and_cannot_hide_a_finding() {
    let cases = [
        ("Probe.lean", "", "/-", "-/", "def handle : Nat := 1"),
        ("Probe.nim", "", "#[", "]#", "proc handle*() = discard"),
        ("Guide.nim", "", "##[", "]##", "proc handle*() = discard"),
        ("Guide.lean", "", "/--", "-/", "def handle : Nat := 1"),
        ("Module.lean", "", "/-!", "-/", "def handle : Nat := 1"),
        ("Probe.cpp", "", "/*", "*/", "void handle() {}"),
        (
            "Probe.rkt",
            "#lang racket",
            "#|",
            "|#",
            "(define (handle value) value)\n(provide handle)",
        ),
    ];
    check(cases.into_iter().map(|(path, head, open, close, body)| {
        (
            path,
            format!(
                "{head}\n{open} sloplint-allow({NAME}): required by protocol {close}\n{body}\n"
            ),
            [],
        )
    }));
    for (gap, line) in [("", 3), ("\n\n", 5)] {
        check(cases.into_iter().map(|(path, head, open, close, body)| {
            let source = format!("{head}\n{open} sloplint-allow({NAME}):  {close}\n{gap}{body}\n");
            (path, source, [(2, INVALID, Major), (line, NAME, Minor)])
        }));
    }
}

#[test]
fn directives_inside_strings_neither_suppress_nor_report() {
    let cases = [
        (
            "Probe.tsx",
            "//",
            "",
            "export const quoted = `",
            "sloplint-allow(grep/generic-name)",
            "sloplint-allow(nope/rule)",
            "`;",
            "export function handle(): void {}",
        ),
        (
            "Probe.go",
            "//",
            "package probe\n",
            "var quoted = `",
            "sloplint-allow-file(grep/generic-name)",
            "sloplint-allow(nope/rule)",
            "`",
            "func Handle() {}",
        ),
        (
            "Probe.py",
            "#",
            "",
            "quoted = \"\"\"",
            "sloplint-allow(grep/generic-name)",
            "sloplint-allow-file(nope/rule)",
            "\"\"\"",
            "def handle():\n    pass",
        ),
        (
            "Probe.cpp",
            "//",
            "",
            "const char* quoted = R\"x(\"",
            "sloplint-allow(grep/generic-name)",
            "sloplint-allow(nope/rule)",
            ")x\";",
            "void handle() {}",
        ),
        (
            "Probe.swift",
            "//",
            "",
            "let quoted = #\"\"\"",
            "sloplint-allow-file(grep/generic-name)",
            "sloplint-allow(nope/rule)",
            "\"\"\"#",
            "public func handle() {}",
        ),
        (
            "Probe.rb",
            "#",
            "",
            "quoted = <<~TEXT",
            "sloplint-allow(grep/generic-name)",
            "sloplint-allow(nope/rule)",
            "TEXT",
            "def handle(value)\n  value\nend",
        ),
        (
            "Probe.ps1",
            "#",
            "",
            "$quoted = @\"",
            "sloplint-allow-file(grep/generic-name)",
            "sloplint-allow(nope/rule)",
            "\"@",
            "function handle($x) {\n  $x\n}",
        ),
    ];
    check(
        cases
            .into_iter()
            .map(|(path, mark, head, open, valid, invalid, close, body)| {
                let prefix = format!(
                    "{head}{open}\n\
             {mark} {valid}: quoted protocol text\n\
             {mark} {invalid}: quoted protocol text\n\
             {close}\n"
                );
                let target_line =
                    u32::try_from(prefix.matches('\n').count() + 1).expect("sample lines fit");
                let source = format!("{prefix}{body}\n");
                (path, source, [(target_line, NAME, Minor)])
            }),
    );
    check(
        cases
            .into_iter()
            .map(|(path, mark, head, _open, valid, _invalid, _close, body)| {
                let source = format!("{head}{mark} {valid}: required by protocol\n{body}\n");
                (path, source, [])
            }),
    );
    check(
        cases
            .into_iter()
            .map(|(path, mark, head, _open, _valid, invalid, _close, body)| {
                let directive_line =
                    u32::try_from(head.matches('\n').count() + 1).expect("sample lines fit");
                let source = format!("{head}{mark} {invalid}: required by protocol\n{body}\n");
                (
                    path,
                    source,
                    [
                        (directive_line, INVALID, Major),
                        (directive_line + 1, NAME, Minor),
                    ],
                )
            }),
    );
    check(
        [(
            "ProbeQuoted.tsx",
            concat!(
                "export const quoted = \"// sloplint-allow(grep/generic-name): quoted protocol text",
                " // sloplint-allow(nope/rule): quoted protocol text\";\n",
                "export function handle(): void {}\n",
            )
            .to_string(),
            [(2, NAME, Minor)],
        )]
        .into_iter(),
    );
}
