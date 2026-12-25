//! An audit-only selector sees every enabled operand, and the minor gate fails on it.

use std::path::Path;
use std::process::{Command, Output};

const DECL: &str = "// sloplint-allow(grep/generic-name): historical name\npub fn settle() {}\n";

fn sloplint(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("spawn sloplint: {e}"))
}

fn project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let src = tmp.path().join("src");
    std::fs::create_dir_all(&src).unwrap_or_else(|e| panic!("mkdir: {e}"));
    std::fs::write(src.join("lib.rs"), DECL).unwrap_or_else(|e| panic!("write: {e}"));
    tmp
}

#[test]
fn audit_selector_alone_gates_at_the_minor_rung() {
    let tmp = project();
    for selector in ["meta/unused-suppression", "meta/*"] {
        let out = sloplint(
            tmp.path(),
            &[
                "check",
                "--no-cache",
                "--fail-on",
                "minor",
                "--rule",
                selector,
            ],
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.status.code(),
            Some(1),
            "{selector}: unused directive must gate, stdout={stdout} stderr={stderr}"
        );
        assert!(
            stdout.contains("suppression for grep/generic-name matches no finding"),
            "{selector}: the gate must name the filtered operand: {stdout}"
        );
    }
}

#[test]
fn audit_selector_keeps_an_unselected_operand_silent_at_the_gate() {
    let tmp = project();
    let out = sloplint(
        tmp.path(),
        &[
            "check",
            "--no-cache",
            "--fail-on",
            "minor",
            "--rule",
            "meta/unused-suppression",
            "--rule",
            "slop/echo-comment",
        ],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "an operand outside the selector must not gate: {stdout}"
    );
    assert!(
        !stdout.contains("matches no finding"),
        "no unused finding for an operand outside the selector: {stdout}"
    );
}
