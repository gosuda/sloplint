//! Baseline construction budgets: entry and byte ceilings are enforced while
//! the document is built and streamed, and a refused write keeps the old file.

use std::path::Path;

use sloplint_core::SkippedEntry;
use sloplint_core::baseline::{Baseline, MAX_BASELINE_ENTRIES};
use sloplint_core::finding::{Confidence, Finding, Severity};

use crate::store::record_baseline_within;

fn finding(path: &str, rule: &str, fingerprint: &str) -> Finding {
    Finding {
        rule: rule.into(),
        owner: None,
        severity: Severity::Minor,
        confidence: Confidence::Medium,
        path: path.into(),
        line: 1,
        column: 1,
        message: String::new(),
        fix: String::new(),
        context: "".into(),
        identity: Box::from(""),
        fingerprint: fingerprint.into(),
        context_pending: false,
        file_wide: false,
    }
}

fn skipped(path: &str) -> SkippedEntry {
    SkippedEntry {
        path: path.into(),
        reason: "unreadable".into(),
    }
}

fn leftovers(root: &Path) -> Vec<String> {
    std::fs::read_dir(root)
        .unwrap_or_else(|e| panic!("read_dir: {e}"))
        .map(|entry| {
            entry
                .unwrap_or_else(|e| panic!("entry: {e}"))
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".tmp"))
        .collect()
}

#[test]
fn a_write_past_the_entry_budget_is_refused_and_keeps_the_old_file() {
    let findings = [finding("a.rs", "r", "fp-a"), finding("b.rs", "r", "fp-b")];
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = tmp.path().join("baseline.json");
    crate::store::record_baseline(&path, &findings[..1], &[])
        .unwrap_or_else(|e| panic!("seed baseline: {e}"));
    let before = std::fs::read(&path).unwrap_or_else(|e| panic!("read: {e}"));

    let two_findings = findings.as_slice();
    let one_finding = &findings[..1];
    let one_skip = [skipped("c.rs")];
    let two_skips = [skipped("c.rs"), skipped("d.rs")];
    for (findings, skips) in [
        (two_findings, one_skip.as_slice()),
        (one_finding, two_skips.as_slice()),
    ] {
        let error = record_baseline_within(&path, findings, skips, 2, u64::MAX)
            .expect_err("three distinct entries must exceed a two-entry budget");
        assert!(
            format!("{error:?}").contains("FileTooLarge"),
            "the entry refusal must be a ceiling error: {error:?}"
        );
    }
    assert_eq!(
        std::fs::read(&path).unwrap_or_else(|e| panic!("read: {e}")),
        before,
        "a refused write must leave the old baseline untouched"
    );
    assert!(
        leftovers(tmp.path()).is_empty(),
        "temporary files remain: {:?}",
        leftovers(tmp.path())
    );
}

#[test]
fn duplicate_identities_do_not_spend_the_entry_budget() {
    let finding = finding("a.rs", "r", "fp-a");
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = tmp.path().join("baseline.json");
    record_baseline_within(
        &path,
        &[finding.clone(), finding.clone(), finding],
        &[],
        1,
        u64::MAX,
    )
    .unwrap_or_else(|e| panic!("one distinct entry fits a one-entry budget: {e}"));
    let stored = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read: {e}"));
    assert_eq!(
        Baseline::from_json(&stored)
            .unwrap_or_else(|e| panic!("reload: {e}"))
            .entries
            .len(),
        1
    );
}

#[test]
fn a_write_at_the_byte_ceiling_is_kept_and_one_byte_below_is_refused() {
    let findings = [finding("a\"b.rs", "r\\ule", "fp-a")];
    let skips = [SkippedEntry {
        path: "c\u{1F600}.rs".into(),
        reason: "why\nnot".into(),
    }];
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = tmp.path().join("baseline.json");
    record_baseline_within(&path, &findings, &skips, MAX_BASELINE_ENTRIES, u64::MAX)
        .unwrap_or_else(|e| panic!("unbounded record: {e}"));
    let exact = std::fs::read(&path).unwrap_or_else(|e| panic!("read: {e}"));
    let exact_len = u64::try_from(exact.len()).unwrap_or(u64::MAX);
    assert!(
        exact.ends_with(b"\n"),
        "the baseline document ends in a newline"
    );

    record_baseline_within(&path, &findings, &skips, MAX_BASELINE_ENTRIES, exact_len)
        .unwrap_or_else(|e| panic!("a document at the byte ceiling must record: {e}"));
    assert_eq!(
        std::fs::read(&path).unwrap_or_else(|e| panic!("read: {e}")),
        exact,
        "the streamed bytes must equal the baseline representation"
    );

    let error = record_baseline_within(
        &path,
        &findings,
        &skips,
        MAX_BASELINE_ENTRIES,
        exact_len - 1,
    )
    .expect_err("one byte below the ceiling must be refused");
    assert!(
        format!("{error:?}").contains("FileTooLarge"),
        "the byte refusal must be a ceiling error: {error:?}"
    );
    assert_eq!(
        std::fs::read(&path).unwrap_or_else(|e| panic!("read: {e}")),
        exact,
        "a refused write must leave the old baseline untouched"
    );
    assert!(
        leftovers(tmp.path()).is_empty(),
        "temporary files remain: {:?}",
        leftovers(tmp.path())
    );
}
