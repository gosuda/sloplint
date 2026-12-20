use sloplint::{RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::rules::RuleFilter;
use sloplint_core::suppress::RulePattern;

const STEP: &str = "slop/step-comment";
const UNUSED: &str = "meta/unused-suppression";
const ALLOW: &str = "// sloplint-allow(slop/step-comment): headings match the published protocol";

#[test]
fn renaming_headings_preserves_the_finding_and_its_suppression_anchor() {
    for (label, compact, separator, sort) in [
        ("Step", "step", ": ", "Sort"),
        ("Quorin", "quorin", ": ", "Sort"),
        ("巡回", "巡回", ": ", "Sort"),
        ("Step", "step", " ", "Sort"),
        ("Quorin", "quorin", " ", "Sort"),
        ("巡回", "巡回", " ", "排序"),
        ("Étape", "étape", ": ", "Sort"),
        ("Straße", "STRASSE", ": ", "Sort"),
        ("Step", "step", ": ", "`parts.sort()`"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        for (path, early, late) in [
            ("plain.ts", "", ""),
            ("early.ts", ALLOW, ""),
            ("late.ts", "", ALLOW),
        ] {
            let source = format!(
                "export function normalize(input: string): string {{
  // Appendix 1: Input
  const text = input.trim();
{early}
  // {label} 2{separator}Split
  const parts = text.split(',');
{late}
  // {compact}4{separator}{sort}
  parts.sort();
  // {label} 6{separator}Join
  return parts.join(',');
}}"
            );
            std::fs::write(tmp.path().join(path), source).unwrap();
        }
        let report = run(&options(tmp.path())).unwrap();
        assert_eq!(
            (report.summary.files, report.summary.skipped),
            (3, 0),
            "{label} separator={separator:?}"
        );
        let mut actual = Vec::new();
        for finding in &report.findings {
            if &*finding.rule == STEP {
                let count = step_count(&finding.message);
                assert_eq!(
                    count,
                    Some(3),
                    "{label} separator={separator:?}: {}",
                    finding.message
                );
            }
            actual.push((&*finding.path, finding.line, &*finding.rule));
        }
        actual.sort_unstable();
        assert_eq!(
            actual,
            [
                ("late.ts", 5, STEP),
                ("late.ts", 7, UNUSED),
                ("plain.ts", 5, STEP),
            ],
            "{label} separator={separator:?}"
        );
    }
}

#[test]
fn earliest_increasing_pair_determines_the_anchor_and_count() {
    for ([first, second, third], anchor) in [([3, 1, 2], 4), ([1, 1, 2], 2), ([1, 3, 2], 2)] {
        let tmp = tempfile::tempdir().unwrap();
        let source = format!(
            "export function normalize(input: string): string {{
  // Step {first}: Trim
  const text = input.trim();
  // Step {second}: Split
  const parts = text.split(',');
  // Step {third}: Join
  return parts.join(';');
}}"
        );
        std::fs::write(tmp.path().join("order.ts"), &source).unwrap();
        let report = run(&options(tmp.path())).unwrap();
        let [finding] = report.findings.as_slice() else {
            panic!("expected one finding for {source}: {:?}", report.findings);
        };
        assert_eq!(&*finding.rule, STEP, "{source}");
        assert_eq!(finding.line, anchor, "{source}");
        assert_eq!(step_count(&finding.message), Some(2), "{source}");
    }
}

#[test]
fn separated_heading_pairs_report_once_at_the_first_operation() {
    for (first, second) in [
        ("V: Open", "VI: Read"),
        ("Flow 1: Read", "Flow 2: Write"),
        ("İ 1: Read", "i̇ 2: Write"),
        ("Step 1", "Step 2"),
        ("第1步", "第2步"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let source = format!(
            "export function copy() {{
  // {first}
  const data = read();
  // {second}
  write(data);
}}"
        );
        std::fs::write(tmp.path().join("copy.ts"), &source).unwrap();
        let report = run(&options(tmp.path())).unwrap();
        let [finding] = report.findings.as_slice() else {
            panic!("expected one finding for {source}: {:?}", report.findings);
        };
        assert_eq!(&*finding.rule, STEP, "{source}");
        assert_eq!(finding.line, 2, "{source}");
        assert_eq!(step_count(&finding.message), Some(2), "{source}");
    }
}

#[test]
fn measurements_modelines_and_local_tuple_members_are_not_steps() {
    let tmp = tempfile::tempdir().unwrap();
    let sources = [
        (
            "cache.ts",
            "// 4GiB: Small cache\nsmall();\n// 8GiB: Large cache\nlarge();",
        ),
        (
            "units.ts",
            "// 4GiB fits in memory.\nsmall();\n// 8GiB requires paging.\nlarge();",
        ),
        (
            "latency.ts",
            "// 4µs: Fast path\nfast();\n// 8µs: Slow path\nslow();",
        ),
        (
            "duration.ts",
            "// 4秒: 短い待機\nshort();\n// 8秒: 長い待機\nlong();",
        ),
        (
            "purpose.ts",
            "// Step 1: Flush to avoid data loss\nflush();\n// Step 2: Lock to prevent concurrent writes\nlock();",
        ),
        (
            "rationale.ts",
            "// Step 1: Rationale: readers still hold the old buffer\nread();\n// Step 2: Why: callbacks may reenter the allocator\nwrite();",
        ),
        (
            "constraints.ts",
            "// Step 1 Constraint: readers share the buffer\nread();\n// Step 2 Warning: callbacks may reenter\nwrite();",
        ),
        (
            "avoid.ts",
            "// Step 1: Flush to avoid data loss\nflush();\n// Step 2: Lock\nlock();",
        ),
        (
            "prevent.ts",
            "// Step 1: Flush\nflush();\n// Step 2: Lock to prevent concurrent writes\nlock();",
        ),
        (
            "rationale-only.ts",
            "// Step 1: Rationale: readers still hold the old buffer\nread();\n// Step 2: Write\nwrite();",
        ),
        (
            "why.ts",
            "// Step 1: Read\nread();\n// Step 2: Why: callbacks may reenter the allocator\nwrite();",
        ),
        (
            "constraint-only.ts",
            "// Step 1 Constraint: readers share the buffer\nread();\n// Step 2 Write\nwrite();",
        ),
        (
            "warning.ts",
            "// Step 1 Read\nread();\n// Step 2 Warning: callbacks may reenter\nwrite();",
        ),
        (
            "modeline.ts",
            "// vi: set ts=2:\nread();\n// vii: Write\nwrite();",
        ),
        (
            "tuple.ts",
            "type Pair = [\n  // Step 1: Read\n  string,\n  // Step 2: Write\n  number,\n];",
        ),
    ];
    for &(path, body) in &sources {
        let source = format!("export function processData() {{\n{body}\n}}");
        std::fs::write(tmp.path().join(path), source).unwrap();
    }
    let report = run(&options(tmp.path())).unwrap();
    assert_eq!(
        (report.summary.files, report.summary.skipped),
        (u32::try_from(sources.len()).unwrap(), 0)
    );
    assert!(report.findings.is_empty(), "{:?}", report.findings);
}

fn step_count(message: &str) -> Option<u32> {
    message.split_whitespace().find_map(|s| s.parse().ok())
}

fn options(root: &std::path::Path) -> RunOptions {
    let patterns = [STEP, UNUSED, "meta/parse-error"]
        .into_iter()
        .map(|id| RulePattern::parse(id).unwrap())
        .collect();
    RunOptions {
        cwd: root.to_path_buf(),
        root: Some(root.to_path_buf()),
        strictness: Some(Strictness::Strict),
        mode: Some(Mode::Threshold),
        rule_filter: RuleFilter(patterns),
        use_cache: false,
        fail_on_skipped: true,
        jobs: 1,
        ..RunOptions::default()
    }
}
