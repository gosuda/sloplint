//! Baseline entry budgets shared across `findings` and `skipped`, enforced
//! while a document is read and while one is written.

use std::collections::BTreeSet;

use sloplint_core::baseline::{Baseline, BaselineError, SkippedEntry};
use sloplint_core::{BaselineEntry, Confidence, Finding, Severity};

fn entry(path: &str, rule: &str, fingerprint: &str) -> BaselineEntry {
    BaselineEntry {
        path: path.into(),
        rule: rule.into(),
        owner: None,
        fingerprint: fingerprint.into(),
        severity: None,
    }
}

fn skip(path: &str) -> SkippedEntry {
    SkippedEntry {
        path: path.into(),
        reason: "unreadable".into(),
    }
}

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

fn baseline(entries: Vec<BaselineEntry>, skipped: Vec<SkippedEntry>) -> Baseline {
    Baseline {
        entries: entries.into_iter().collect(),
        skipped: skipped.into_iter().collect(),
        graded: false,
    }
}

#[test]
fn a_shared_read_budget_refuses_the_third_wire_entry_in_either_field_order() {
    let two_findings = r#"{"version":1,"findings":[{"path":"a","rule":"r","fingerprint":"f1"},{"path":"b","rule":"r","fingerprint":"f2"}],"skipped":[{"path":"c","reason":"x"}]}"#;
    let two_skips = r#"{"version":1,"findings":[{"path":"a","rule":"r","fingerprint":"f1"}],"skipped":[{"path":"b","reason":"x"},{"path":"c","reason":"y"}]}"#;
    for document in [two_findings, two_skips] {
        let error = Baseline::from_json_within(document, 2)
            .expect_err("three wire entries must exceed a two-entry budget");
        assert!(
            matches!(error, BaselineError::TooManyEntries { .. }),
            "expected TooManyEntries, got {error:?}"
        );
    }

    let swapped_findings = r#"{"version":1,"skipped":[{"path":"c","reason":"x"}],"findings":[{"path":"a","rule":"r","fingerprint":"f1"},{"path":"b","rule":"r","fingerprint":"f2"}]}"#;
    let swapped_skips = r#"{"version":1,"skipped":[{"path":"b","reason":"x"},{"path":"c","reason":"y"}],"findings":[{"path":"a","rule":"r","fingerprint":"f1"}]}"#;
    for document in [swapped_findings, swapped_skips] {
        let error = Baseline::from_json_within(document, 2)
            .expect_err("three wire entries must exceed a two-entry budget");
        assert!(
            matches!(error, BaselineError::TooManyEntries { .. }),
            "expected TooManyEntries, got {error:?}"
        );
    }

    let within = r#"{"version":1,"findings":[{"path":"a","rule":"r","fingerprint":"f1"},{"path":"b","rule":"r","fingerprint":"f2"}]}"#;
    Baseline::from_json_within(within, 2)
        .unwrap_or_else(|e| panic!("two wire entries fit a two-entry budget: {e}"));
}

#[test]
fn the_shared_budget_counts_wire_entries_not_distinct_ones() {
    let duplicates = r#"{"version":1,"findings":[{"path":"a","rule":"r","fingerprint":"f"},{"path":"a","rule":"r","fingerprint":"f"}]}"#;
    let error = Baseline::from_json_within(duplicates, 1)
        .expect_err("two wire entries exceed a one-entry budget even when identical");
    assert!(
        matches!(error, BaselineError::TooManyEntries { .. }),
        "expected TooManyEntries, got {error:?}"
    );
}

#[test]
fn construction_shares_one_budget_across_both_lists() {
    let findings = [finding("a.rs", "r", "fp-a"), finding("b.rs", "r", "fp-b")];
    let skips = [skip("c.rs")];
    let two_findings = findings.as_slice();
    let one_finding = &findings[..1];
    let two_skips = [skip("c.rs"), skip("d.rs")];
    for (findings, skips) in [
        (two_findings, skips.as_slice()),
        (one_finding, two_skips.as_slice()),
    ] {
        let error = Baseline::try_from_findings_and_skipped(findings, skips, 2)
            .expect_err("three distinct entries must exceed a two-entry budget");
        assert!(
            matches!(error, BaselineError::TooManyEntries { .. }),
            "expected TooManyEntries, got {error:?}"
        );
    }

    let deduped = Baseline::try_from_findings_and_skipped(
        &[finding("a.rs", "r", "fp-a"), finding("a.rs", "r", "fp-a")],
        &[],
        1,
    )
    .unwrap_or_else(|e| panic!("one distinct entry fits a one-entry budget: {e}"));
    assert_eq!(deduped.entries.len(), 1);
}

#[test]
fn the_streamed_document_is_byte_identical_to_the_v1_string() {
    let baseline = baseline(
        vec![
            entry("a\"b.rs", "r\\ule", "fp-a"),
            entry("plain.rs", "rule", "0123456789abcdef0123456789abcdef"),
        ],
        vec![SkippedEntry {
            path: "c\u{1F600}.rs".into(),
            reason: "why\nnot \"quoted\"".into(),
        }],
    );
    let streamed = baseline
        .to_json_within(usize::MAX, u64::MAX)
        .expect("an unbounded write always succeeds");
    assert_eq!(streamed, baseline.to_json(), "streamed bytes must equal to_json");
    let golden = "{\n  \"version\": 1,\n  \"findings\": [\n    {\n      \"path\": \"a\\\"b.rs\",\n      \"rule\": \"r\\\\ule\",\n      \"fingerprint\": \"fp-a\"\n    },\n    {\n      \"path\": \"plain.rs\",\n      \"rule\": \"rule\",\n      \"fingerprint\": \"0123456789abcdef0123456789abcdef\"\n    }\n  ],\n  \"skipped\": [\n    {\n      \"path\": \"c\u{1F600}.rs\",\n      \"reason\": \"why\\nnot \\\"quoted\\\"\"\n    }\n  ]\n}\n";
    assert_eq!(streamed, golden, "the streamed bytes must be the exact v1 representation");
}

#[test]
fn the_byte_ceiling_accepts_the_exact_size_and_refuses_one_below() {
    let baseline = baseline(
        vec![entry("a\"b.rs", "r\\ule", "fp-a")],
        vec![SkippedEntry {
            path: "c\u{1F600}.rs".into(),
            reason: "why\nnot".into(),
        }],
    );
    let exact = baseline
        .to_json_within(usize::MAX, u64::MAX)
        .expect("unbounded write")
        .len() as u64;

    let at_limit = baseline
        .to_json_within(usize::MAX, exact)
        .expect("a document at the byte ceiling must serialize");
    assert_eq!(at_limit.len() as u64, exact);

    let error = baseline
        .to_json_within(usize::MAX, exact - 1)
        .expect_err("one byte below the ceiling must be refused");
    assert!(
        matches!(error, BaselineError::TooManyBytes { .. }),
        "expected TooManyBytes, got {error:?}"
    );
}

#[test]
fn the_entry_ceiling_counts_distinct_entries_across_both_lists() {
    let baseline = baseline(
        vec![entry("a", "r", "f1"), entry("b", "r", "f2")],
        vec![skip("c")],
    );
    let error = baseline
        .to_json_within(2, u64::MAX)
        .expect_err("three distinct entries must exceed a two-entry budget");
    assert!(
        matches!(error, BaselineError::TooManyEntries { .. }),
        "expected TooManyEntries, got {error:?}"
    );
}

#[test]
fn a_full_budget_document_still_roundtrips() {
    let entries: BTreeSet<BaselineEntry> = (0..3)
        .map(|i| entry(&format!("p{i}.rs"), "r", &format!("fp{i:032}")))
        .collect();
    let baseline = Baseline {
        entries,
        skipped: BTreeSet::from([skip("s.rs")]),
        graded: false,
    };
    let json = baseline.to_json();
    let reparsed = Baseline::from_json(&json).expect("own output parses");
    assert_eq!(reparsed, baseline);
}
