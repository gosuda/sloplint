use std::collections::BTreeSet;

use sloplint_core::config::Strictness;
use sloplint_core::finding::Severity;
use sloplint_core::lang::{ALL_CONFIG_KEYS, ALL_LANGS, Lang};

use super::{Report, audit_filter_of, run_ok, standard, tempdir, write};

const CASES: &[(&str, &str, &str)] = &[
    ("rs", "const RATE: i32 = 1;", "fn scale("),
    ("ts", "const rate: number = 1;", "const rate: = ;"),
    ("tsx", "const row = <td>{1}</td>;", "const row = <td>{1;"),
    ("js", "const rate = /[a/b]/;", "const rate = ;"),
    ("py", "rate = 1", "def scale(:"),
    (
        "go",
        "package scale\nconst Rate = 1",
        "package scale\nfunc Scale(",
    ),
    (
        "lgo",
        "package scale\nconst Rate = 1",
        "package scale\nfunc Scale(",
    ),
    (
        "java",
        "class Scale { int rate = 1; }",
        "class Scale { int rate = ; }",
    ),
    ("kt", "val rate = 1", "fun scale( {"),
    (
        "cs",
        "class Scale { int rate = 1; }",
        "class Scale { int rate = ; }",
    ),
    ("c", "int rate = 1;", "int rate = ;"),
    ("cc", "constexpr int rate = 1;", "constexpr int rate = ;"),
    ("m", "int rate = 1;", "@interface Scale :"),
    ("php", "<?php $rate = 1;", "<?php $rate = ;"),
    ("rb", "rate = 1", "def scale("),
    (
        "sh",
        "rate=1\ncat > \"$dest\" <<< \"$rate\"",
        "if true; then",
    ),
    ("ps1", "$rate = 1", "function Scale { $rate = ("),
    ("swift", "let rate = 1", "func scale( {"),
    ("R", "rate <- 1", "rate <- function("),
    (
        "scala",
        "object Scale { val rate = 1 }",
        "object Scale { val rate = }",
    ),
    ("dart", "const rate = 1;", "const rate = ;"),
    (
        "zig",
        "const rate = 1;\npub const App = struct {};",
        "const rate = ;",
    ),
    ("ml", "let rate = 1", "let rate = ("),
    ("mli", "val rate : int", "val rate : ("),
    (
        "odin",
        "package scale\nrate :: 1",
        "package scale\nrate :: proc(",
    ),
    ("bzl", "rate = 1", "def scale(:"),
    (
        "lean",
        "def rate : Nat := 1\ndef magnitude (f : ℝ → ℝ) (x : ℝ) := ‖f x‖ₑ",
        "def rate : Nat := (",
    ),
    (
        "qnt",
        "module Scale { pure val rate = 1 }",
        "module Scale { pure def f( = 1 }",
    ),
    (
        "tla",
        "---- MODULE Scale ----\nRate == 1\n====",
        "---- MODULE Scale ----\nRate == (\n====",
    ),
    (
        "als",
        "module scale\nsig Rate {}",
        "module scale\nsig Rate {",
    ),
    ("dfy", "const rate: int := 1", "method Scale( {"),
    (
        "rkt",
        "#lang racket\n(define rate 1)",
        "#lang racket\n(define rate 1",
    ),
    ("nim", "const rate = 1", "proc scale( ="),
];

const CUSTOM_CAP: &str = "meta/custom-cap";
const INVALID_SUPPRESSION: &str = "meta/invalid-suppression";
const UNUSED_SUPPRESSION: &str = "meta/unused-suppression";

fn marker_source<'a>(key: &str, comments: impl IntoIterator<Item = &'a str>) -> String {
    let (open, close) = match key {
        "ocaml" => ("(*", " *)"),
        "bash" | "powershell" | "python" | "r" | "ruby" | "nim" | "starlark" => ("#", ""),
        "lean" => ("--", ""),
        "tlaplus" => ("\\*", ""),
        "racket" => (";", ""),
        _ => ("//", ""),
    };
    let header = match key {
        "php" => "<?php",
        "racket" => "#lang racket",
        "go" | "logos" | "odin" => "package scale",
        "tlaplus" => "---- MODULE Scale ----",
        "quint" => "module Scale {",
        "alloy" => "module scale",
        _ => "",
    };
    let footer = match key {
        "racket" => "(define rate 1)",
        "tlaplus" => "Rate == 1\n====",
        "quint" => "pure val rate = 1\n}",
        "alloy" => "sig Rate {}",
        _ => "",
    };
    let mut source = String::new();
    if !header.is_empty() {
        source.push_str(header);
        source.push('\n');
    }
    for comment in comments {
        source.push_str(open);
        source.push(' ');
        source.push_str(comment);
        source.push_str(close);
        source.push('\n');
    }
    if !footer.is_empty() {
        source.push_str(footer);
        source.push('\n');
    }
    source
}

fn custom_marks_config() -> String {
    let mut config = String::new();
    for key in ALL_CONFIG_KEYS {
        config.push_str(&format!(
            "[[custom_rules]]\nid = \"custom/marks-{key}\"\nlanguage = \"{key}\"\nseverity = \"minor\"\nmessage = \"mark\"\nwhy = \"repeated syntax\"\nfix = \"remove only unused marks\"\nquery = '((_) @match (#match? @match \"^[^a-zA-Z ]{{1,3}} Mark[^a-zA-Z]*$\"))'\n\n"
        ));
    }
    config
}

fn assert_exact_findings(
    report: &Report,
    expected: &BTreeSet<(String, u32, String, Severity)>,
    files: usize,
) {
    assert_eq!(report.summary.skipped, 0);
    assert_eq!(usize::try_from(report.summary.files), Ok(files));
    let actual: BTreeSet<(String, u32, String, Severity)> = report
        .findings
        .iter()
        .map(|finding| {
            (
                finding.path.to_string(),
                finding.line,
                finding.rule.to_string(),
                finding.severity,
            )
        })
        .collect();
    assert_eq!(report.findings.len(), expected.len(), "duplicate findings");
    assert_eq!(&actual, expected);
}

#[test]
fn strict_run_reports_each_broken_file_once_without_rejecting_valid_crlf_siblings() {
    let (_tmp, root) = tempdir();
    let mut broken = BTreeSet::new();
    let mut languages = BTreeSet::new();
    for &(ext, valid, invalid) in CASES {
        let path = format!("{ext}/broken.{ext}");
        languages.insert(Lang::from_path(&path).expect("known source suffix"));
        write(&root, &path, invalid);
        broken.insert(path);
        write(
            &root,
            &format!("{ext}/clean.{ext}"),
            &valid.replace('\n', "\r\n"),
        );
    }
    assert_eq!(languages, ALL_LANGS.iter().copied().collect());
    let mut options = standard(&root);
    options.strictness = Some(Strictness::Strict);
    options.jobs = 1;
    let report = run_ok(&options);
    assert_eq!(report.summary.skipped, 0);
    assert_eq!(usize::try_from(report.summary.files), Ok(2 * CASES.len()));
    let mut problems = Vec::new();
    for finding in &report.findings {
        if &*finding.rule != "meta/parse-error" || !broken.remove(&*finding.path) {
            problems.push(format!(
                "{}:{} {}",
                finding.path, finding.line, finding.rule
            ));
        }
    }
    assert!(
        broken.is_empty() && problems.is_empty(),
        "missing: {broken:?}; unexpected: {problems:?}"
    );
}

#[test]
fn custom_cap_fires_once_only_past_1024_hits_in_every_language() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", &custom_marks_config());
    let mut expected: BTreeSet<(String, u32, String, Severity)> = BTreeSet::new();
    for &(ext, _, _) in CASES {
        for hits in [1024_usize, 1025_usize] {
            let path = format!("{ext}/{hits}/Scale.{ext}");
            let key = Lang::from_path(&path)
                .expect("known source suffix")
                .config_key();
            write(
                &root,
                &path,
                &marker_source(key, std::iter::repeat_n("Mark", hits)),
            );
            if hits == 1025 {
                expected.insert((path, 1, CUSTOM_CAP.to_string(), Severity::Major));
            }
        }
    }
    let mut options = standard(&root);
    options.rule_filter = audit_filter_of(&["meta/*"]);
    options.jobs = 1;
    let report = run_ok(&options);
    assert_exact_findings(&report, &expected, 2 * CASES.len());
}

#[test]
fn mixed_crlf_suppressions_report_invalid_and_unused_in_every_language() {
    let (_tmp, root) = tempdir();
    let directives = [
        "sloplint-allow(meta/parse-error): disallowed diagnostic",
        "sloplint-allow(grep/generic-name, complexity/boolean-params): external signatures",
        "sloplint-allow-file(grep/unknown): unknown rule",
    ];
    let mut expected: BTreeSet<(String, u32, String, Severity)> = BTreeSet::new();
    for &(ext, _, _) in CASES {
        let path = format!("{ext}/Scale.{ext}");
        let key = Lang::from_path(&path)
            .expect("known source suffix")
            .config_key();
        let source = marker_source(key, directives);
        write(&root, &path, &source.replace('\n', "\r\n"));
        let line_of = |needle: &str| -> u32 {
            source
                .lines()
                .position(|line| line.contains(needle))
                .map(|index| u32::try_from(index + 1).expect("line index fits in u32"))
                .unwrap_or_else(|| panic!("{ext} source is missing {needle}"))
        };
        expected.insert((
            path.clone(),
            line_of("sloplint-allow(meta/parse-error)"),
            INVALID_SUPPRESSION.to_string(),
            Severity::Major,
        ));
        expected.insert((
            path.clone(),
            line_of("sloplint-allow(grep/generic-name,"),
            UNUSED_SUPPRESSION.to_string(),
            Severity::Minor,
        ));
        expected.insert((
            path,
            line_of("sloplint-allow-file(grep/unknown)"),
            INVALID_SUPPRESSION.to_string(),
            Severity::Major,
        ));
    }
    let mut options = standard(&root);
    options.strictness = Some(Strictness::Strict);
    options.rule_filter =
        audit_filter_of(&["meta/*", "grep/generic-name", "complexity/boolean-params"]);
    options.jobs = 1;
    let report = run_ok(&options);
    assert_exact_findings(&report, &expected, CASES.len());
    for finding in &report.findings {
        if &*finding.rule == UNUSED_SUPPRESSION {
            assert!(
                finding.message.contains("grep/generic-name")
                    && finding.message.contains("complexity/boolean-params"),
                "{}: {}",
                finding.path,
                finding.message
            );
        }
    }
}

#[test]
fn used_crlf_suppression_leaves_only_second_mark_in_every_language() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", &custom_marks_config());
    let mut paths: Vec<String> = CASES
        .iter()
        .map(|&(ext, _, _)| format!("{ext}/Scale.{ext}"))
        .collect();
    for ext in [
        "mts", "cts", "h", "jsx", "hpp", "mjs", "r", "kts", "pyi", "psm1", "nims", "sc", "bazel",
    ] {
        paths.push(format!("extra-{ext}/Scale.{ext}"));
    }
    let mut expected: BTreeSet<(String, u32, String, Severity)> = BTreeSet::new();
    for path in &paths {
        let key = Lang::from_path(path)
            .unwrap_or_else(|| panic!("{path} has a known source suffix"))
            .config_key();
        let directive = format!("sloplint-allow(custom/marks-{key}): expected mark");
        let source = marker_source(key, [directive.as_str(), "Mark", "Mark"]);
        write(&root, path, &source.replace('\n', "\r\n"));
        let second_mark = source
            .lines()
            .enumerate()
            .filter(|(_, line)| line.contains("Mark"))
            .nth(1)
            .map(|(index, _)| u32::try_from(index + 1).expect("line fits u32"))
            .unwrap_or_else(|| panic!("{path} source is missing its second Mark"));
        expected.insert((
            path.clone(),
            second_mark,
            format!("custom/marks-{key}"),
            Severity::Minor,
        ));
    }
    let mut options = standard(&root);
    options.rule_filter = audit_filter_of(&["meta/*", "custom/*"]);
    options.jobs = 1;
    let report = run_ok(&options);
    let files = paths.len();
    assert_exact_findings(&report, &expected, files);
    for finding in &report.findings {
        assert_eq!(finding.column, 1, "{}: {}", finding.path, finding.message);
    }
}
