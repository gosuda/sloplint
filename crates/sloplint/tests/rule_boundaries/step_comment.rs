use sloplint::{RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::rules::RuleFilter;
use sloplint_core::suppress::RulePattern;

const STEP: &str = "slop/step-comment";
const UNUSED: &str = "meta/unused-suppression";
const ALLOW: &str = "// sloplint-allow(slop/step-comment): headings match the published protocol";

#[test]
fn renaming_headings_preserves_the_finding_and_its_suppression_anchor() {
    for (label, separator, sort) in [
        ("Step", ": ", "Sort"),
        ("Quorin", ": ", "Sort"),
        ("巡回", ": ", "Sort"),
        ("Step", " ", "Sort"),
        ("Quorin", " ", "Sort"),
        ("巡回", " ", "排序"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let compact = label.to_ascii_lowercase();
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
        let patterns = [STEP, UNUSED, "meta/parse-error"]
            .into_iter()
            .map(|id| RulePattern::parse(id).unwrap())
            .collect();
        let report = run(&RunOptions {
            cwd: tmp.path().to_path_buf(),
            root: Some(tmp.path().to_path_buf()),
            strictness: Some(Strictness::Strict),
            mode: Some(Mode::Threshold),
            rule_filter: RuleFilter(patterns),
            use_cache: false,
            fail_on_skipped: true,
            jobs: 1,
            ..RunOptions::default()
        })
        .unwrap();
        assert_eq!(
            (report.summary.files, report.summary.skipped),
            (3, 0),
            "{label} separator={separator:?}"
        );
        let mut actual = Vec::new();
        for finding in &report.findings {
            if &*finding.rule == STEP {
                let count = finding
                    .message
                    .split_whitespace()
                    .find_map(|s| s.parse::<u32>().ok());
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
