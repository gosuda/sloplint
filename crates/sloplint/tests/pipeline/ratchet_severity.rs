//! `--mode ratchet-severity` reports a recorded finding again only when its severity rose, gated by
//! the current policy; `ratchet` stays identity-only.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BASELINE: &str = "sloplint-baseline.json";
const CONFIG: &str = "[project]\nfail_on = \"major\"\n\n[rules.\"agent/file-token-budget\"]\nlevel = \"blocker\"\nminor_at = 2\nmajor_at = 4\ncritical_at = 5\nblocker_at = 6\n";

const MINOR: &str = "const A: u8 = 0;\nconst B: u8 = 0;\n";
const MINOR_WITH_BLANK: &str = "const A: u8 = 0;\n\nconst B: u8 = 0;\n";
const MAJOR: &str = "const A: u8 = 0;\nconst B: u8 = 0;\nconst C: u8 = 0;\nconst D: u8 = 0;\n";

fn put(root: &Path, rel: &str, text: &str) {
    std::fs::write(root.join(rel), text).unwrap_or_else(|e| panic!("write {rel}: {e}"));
}

fn project() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let root = tmp.path().to_path_buf();
    put(&root, "sloplint.toml", CONFIG);
    put(&root, "sample.rs", MINOR);
    (tmp, root)
}

fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(root)
        .args(args)
        .args(["--no-cache"])
        .output()
        .unwrap_or_else(|e| panic!("spawn {args:?}: {e}"))
}

fn record(root: &Path) {
    let out = cli(root, &["baseline"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "baseline: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn check(root: &Path, mode: &str, extra: &[&str]) -> Output {
    let mut args = vec!["check", "--rule", "agent/file-token-budget", "--mode", mode];
    args.extend_from_slice(extra);
    cli(root, &args)
}

fn exit_findings_baselined_stale(
    root: &Path,
    mode: &str,
    extra: &[&str],
) -> (Option<i32>, u32, u32, u32) {
    let out = check(root, mode, extra);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let summary = stdout
        .lines()
        .find(|line| line.starts_with("summary: "))
        .unwrap_or_else(|| {
            panic!(
                "{mode} {extra:?}: no summary: {stdout}{}",
                String::from_utf8_lossy(&out.stderr)
            )
        });
    let field = |name: &str| {
        summary
            .split_whitespace()
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('=')?.parse().ok())
            .unwrap_or_else(|| panic!("no {name} in {summary}"))
    };
    (
        out.status.code(),
        field("findings"),
        field("baselined"),
        field("stale"),
    )
}

#[test]
fn ratchet_severity_reports_only_a_rise_and_gates_it_by_the_current_policy() {
    const SEVERITY: &str = "ratchet-severity";
    let (_tmp, root) = project();
    record(&root);

    assert_eq!(
        exit_findings_baselined_stale(&root, SEVERITY, &[]),
        (Some(0), 0, 1, 0),
        "unchanged"
    );
    put(&root, "sample.rs", MINOR_WITH_BLANK);
    assert_eq!(
        exit_findings_baselined_stale(&root, SEVERITY, &[]),
        (Some(0), 0, 1, 0),
        "a blank line within one grade"
    );

    put(&root, "sample.rs", MAJOR);
    assert_eq!(
        exit_findings_baselined_stale(&root, SEVERITY, &[]),
        (Some(1), 1, 0, 0),
        "threshold crossing"
    );
    assert_eq!(
        exit_findings_baselined_stale(&root, SEVERITY, &["--fail-on", "critical"]),
        (Some(0), 1, 0, 0),
        "a rise below the severity gate"
    );
    assert_eq!(
        exit_findings_baselined_stale(&root, SEVERITY, &["--min-confidence", "high"]),
        (Some(0), 1, 0, 0),
        "a rise below the confidence gate"
    );
    assert_eq!(
        exit_findings_baselined_stale(&root, "ratchet", &[]),
        (Some(0), 0, 1, 0),
        "ratchet matches identity only"
    );

    record(&root);
    put(&root, "sample.rs", MINOR);
    assert_eq!(
        exit_findings_baselined_stale(&root, SEVERITY, &[]),
        (Some(0), 0, 1, 0),
        "decrease"
    );
}

#[test]
fn ratchet_severity_needs_recorded_severities() {
    let (_tmp, root) = project();
    record(&root);
    let recorded = std::fs::read_to_string(root.join(BASELINE))
        .unwrap_or_else(|e| panic!("read baseline: {e}"));
    let v1 = recorded
        .replace("\"version\": 2", "\"version\": 1")
        .replace(",\n      \"severity\": \"minor\"", "");
    assert!(
        v1.contains("\"version\": 1") && !v1.contains("severity"),
        "{recorded}"
    );
    put(&root, "sample.rs", MAJOR);

    for (case, body) in [
        ("v1", v1.as_str()),
        ("empty v1", r#"{"version":1,"findings":[]}"#),
    ] {
        put(&root, BASELINE, body);
        let out = check(&root, "ratchet-severity", &[]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{case}: {stderr}");
        assert!(stderr.contains("sloplint baseline"), "{case}: {stderr}");
    }
    put(&root, BASELINE, &v1);
    assert_eq!(
        exit_findings_baselined_stale(&root, "ratchet", &[]),
        (Some(0), 0, 1, 0),
        "v1"
    );

    let ungraded = v1.replace("\"version\": 1", "\"version\": 2");
    put(&root, BASELINE, &ungraded);
    for out in [
        check(&root, "ratchet", &[]),
        cli(&root, &["baseline"]),
    ] {
        assert_eq!(
            out.status.code(),
            Some(2),
            "a v2 entry without severity: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    put(&root, BASELINE, &v1);
    record(&root);
    assert_eq!(
        exit_findings_baselined_stale(&root, "ratchet-severity", &[]),
        (Some(0), 0, 1, 0),
        "an explicit refresh enables comparison"
    );
}
