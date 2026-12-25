//! The versioned JSON report records the lint decision next to the inputs that produced it.
//!
//! Version 1 output is frozen: it carries no decision record. Version 2 adds a
//! `decision` object holding the gate mode, the severity and confidence
//! thresholds, the skip policy, the counts those inputs produced, and the
//! `failed` verdict that the process exit code reports. Every case asserts the
//! recorded verdict against the real exit status, and the skip cases cover the
//! `--fail-on never` interaction plus known versus new skips under ratchet.

use std::fs;
#[cfg(unix)]
use std::io::pipe;
use std::path::Path;
#[cfg(unix)]
use std::process::Stdio;
use std::process::{Command, Output};

use serde::Deserialize;

const RULE: &str = "slop/echo-comment";
const ECHO_LIB: &str = "/// Handles.\npub fn handle() {}\n";

#[derive(Deserialize)]
struct Decision {
    mode: String,
    fail_on: String,
    min_confidence: String,
    skip_policy: String,
    qualifying_findings: u32,
    gating_skips: u32,
    failed: bool,
}

#[derive(Deserialize)]
struct Document {
    version: u32,
    #[serde(default)]
    decision: Option<Decision>,
}

fn sloplint(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("spawn sloplint: {e}"))
}

fn json(cwd: &Path, args: &[&str]) -> (Output, Document) {
    let out = sloplint(cwd, args);
    let doc: Document = sonic_rs::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    (out, doc)
}

fn exit_code(out: &Output) -> i32 {
    out.status.code().expect("sloplint exited by signal")
}

fn verdict(out: &Output, doc: &Document) -> (i32, bool) {
    let decision = doc
        .decision
        .as_ref()
        .expect("v2 report carries a decision");
    assert_eq!(doc.version, 2, "decision reports require --json-version 2");
    (exit_code(out), decision.failed)
}

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    fs::write(tmp.path().join("sloplint.toml"), "").expect("write config");
    for (name, bytes) in files {
        fs::write(tmp.path().join(name), bytes).expect("write source");
    }
    tmp
}

fn check_v2(cwd: &Path, extra: &[&str]) -> (Output, Document) {
    let mut args = vec![
        "check",
        "--no-cache",
        "--format",
        "json",
        "--json-version",
        "2",
        "--rule",
        RULE,
    ];
    args.extend_from_slice(extra);
    json(cwd, &args)
}

#[test]
fn json_v1_has_no_decision_record() {
    let tmp = project(&[("lib.rs", ECHO_LIB.as_bytes())]);
    let out = sloplint(
        tmp.path(),
        &[
            "check",
            "--no-cache",
            "--format",
            "json",
            "--rule",
            RULE,
            "--fail-on",
            "minor",
        ],
    );
    assert_eq!(exit_code(&out), 1, "a qualifying finding fails the run");
    let doc: Document = sonic_rs::from_slice(&out.stdout).expect("stdout is JSON");
    assert_eq!(doc.version, 1, "default JSON stays on version 1");
    assert!(
        doc.decision.is_none(),
        "version 1 bytes carry no decision record"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("\"decision\""),
        "version 1 output must not name the decision field: {stdout}"
    );
    assert!(
        !stdout.contains("\"owner\""),
        "ordinary JSON findings must omit null owner fields: {stdout}"
    );
    assert!(
        !stdout.contains("\"identity\""),
        "JSON findings must not leak internal identity text: {stdout}"
    );
}

#[test]
fn json_v2_records_the_gate_decision() {
    let tmp = project(&[("lib.rs", ECHO_LIB.as_bytes())]);
    let (out, doc) = check_v2(tmp.path(), &["--fail-on", "minor"]);
    let decision = doc.decision.as_ref().expect("decision record");
    assert_eq!(decision.mode, "threshold");
    assert_eq!(decision.fail_on, "minor");
    assert_eq!(decision.min_confidence, "low");
    assert_eq!(decision.skip_policy, "off");
    assert_eq!(decision.qualifying_findings, 1);
    assert_eq!(decision.gating_skips, 0);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("\"owner\"") && !stdout.contains("\"identity\""),
        "v2 findings keep the clean wire contract: {stdout}"
    );
    let (code, failed) = verdict(&out, &doc);
    assert_eq!(code, 1, "exit code");
    assert!(failed, "recorded decision must agree with exit 1");
}

#[test]
fn json_v2_min_confidence_high_passes() {
    let tmp = project(&[("lib.rs", ECHO_LIB.as_bytes())]);
    let (out, doc) = check_v2(
        tmp.path(),
        &["--fail-on", "minor", "--min-confidence", "high"],
    );
    let decision = doc.decision.as_ref().expect("decision record");
    assert_eq!(decision.min_confidence, "high");
    assert_eq!(decision.qualifying_findings, 0);
    let (code, failed) = verdict(&out, &doc);
    assert_eq!(code, 0, "exit code");
    assert!(!failed, "recorded decision must agree with exit 0");
}

#[test]
fn json_v2_fail_on_never_with_gating_skip_fails() {
    let tmp = project(&[("bad.py", b"\xff\xfe not utf-8\n")]);
    let (out, doc) = check_v2(tmp.path(), &["--fail-on", "never", "--fail-on-skipped"]);
    let decision = doc.decision.as_ref().expect("decision record");
    assert_eq!(decision.fail_on, "never");
    assert_eq!(decision.skip_policy, "all");
    assert_eq!(decision.qualifying_findings, 0);
    assert_eq!(decision.gating_skips, 1, "the skipped file gates the run");
    let (code, failed) = verdict(&out, &doc);
    assert_eq!(code, 1, "a gating skip fails even under --fail-on never");
    assert!(failed, "recorded decision must agree with exit 1");
}

#[test]
fn json_v2_ratchet_known_skip_passes_new_skip_fails() {
    let tmp = project(&[("bad.py", b"\xff\xfe not utf-8\n")]);
    let baseline = sloplint(tmp.path(), &["baseline", "--no-cache"]);
    assert_eq!(exit_code(&baseline), 0, "baseline records the skip");

    let (known, doc) = check_v2(
        tmp.path(),
        &[
            "--mode",
            "ratchet",
            "--fail-on",
            "never",
            "--fail-on-skipped",
        ],
    );
    let decision = doc.decision.as_ref().expect("decision record");
    assert_eq!(decision.mode, "ratchet");
    assert_eq!(decision.skip_policy, "newly_skipped");
    assert_eq!(
        decision.gating_skips, 0,
        "a skip already in the baseline does not gate"
    );
    let (code, failed) = verdict(&known, &doc);
    assert_eq!(code, 0, "exit code for known skips");
    assert!(!failed, "recorded decision must agree with exit 0");

    fs::write(tmp.path().join("bad2.py"), b"\xff\xfe also not utf-8\n")
        .expect("write second skipped file");
    let (new, doc) = check_v2(
        tmp.path(),
        &[
            "--mode",
            "ratchet",
            "--fail-on",
            "never",
            "--fail-on-skipped",
        ],
    );
    let decision = doc.decision.as_ref().expect("decision record");
    assert_eq!(
        decision.gating_skips, 1,
        "only the newly skipped path gates"
    );
    let (code, failed) = verdict(&new, &doc);
    assert_eq!(code, 1, "exit code for a new skip");
    assert!(failed, "recorded decision must agree with exit 1");
}

#[test]
fn json_version_flag_requires_json_format() {
    let tmp = project(&[("lib.rs", ECHO_LIB.as_bytes())]);
    for version in ["1", "2"] {
        let out = sloplint(
            tmp.path(),
            &[
                "check",
                "--no-cache",
                "--format",
                "agent",
                "--json-version",
                version,
            ],
        );
        assert_eq!(
            exit_code(&out),
            2,
            "a non-JSON format rejects explicit version {version}"
        );
    }
}

#[cfg(unix)]
#[test]
fn json_v2_write_failure_after_decision_exits_three() {
    let full = Path::new("/dev/full");
    if !full.exists() {
        return;
    }
    let Ok(file) = fs::OpenOptions::new().write(true).open(full) else {
        return;
    };
    let tmp = project(&[("lib.rs", ECHO_LIB.as_bytes())]);
    let output = Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(tmp.path())
        .args([
            "check",
            "--no-cache",
            "--format",
            "json",
            "--json-version",
            "2",
            "--rule",
            RULE,
            "--fail-on",
            "minor",
            "--min-confidence",
            "high",
        ])
        .stdout(Stdio::from(file))
        .stderr(Stdio::piped())
        .output()
        .expect("spawn sloplint");
    assert_eq!(
        output.status.code(),
        Some(3),
        "an output failure after the lint decision returns 3, not the verdict"
    );
    assert!(
        !output.stderr.is_empty(),
        "the output failure is reported on stderr"
    );
}

#[cfg(unix)]
#[test]
fn json_v2_broken_pipe_keeps_the_recorded_verdict() {
    let tmp = project(&[("lib.rs", ECHO_LIB.as_bytes())]);
    let (reader, writer) = pipe().expect("create stdout pipe");
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(tmp.path())
        .args([
            "check",
            "--no-cache",
            "--format",
            "json",
            "--json-version",
            "2",
            "--rule",
            RULE,
            "--fail-on",
            "minor",
        ])
        .stdout(writer)
        .stderr(Stdio::piped())
        .output()
        .expect("run sloplint");
    assert_eq!(
        output.status.code(),
        Some(1),
        "a closed consumer keeps the recorded failure verdict"
    );
}
