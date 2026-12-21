//! Project root discovery stops at the nearest `.git`, so a planted ancestor config cannot capture a repository.
//!
//! A031: `sloplint.toml` was searched in every ancestor before `.git` was consulted, so
//! `/tmp/sloplint.toml` became the root, exclude list, and baseline location of any
//! checkout that had no config of its own.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SAMPLE: &str = "pub fn handle(flag: bool) {}\n";
const GENERIC: &str = "grep/generic-name";
const EXCLUDE_ALL: &str =
    "[project]\nextend_exclude = [\"**/*.rs\"]\nbaseline = \"planted-baseline.json\"\n";
const GENERIC_OFF: &str = "[rules.\"grep/generic-name\"]\nlevel = \"off\"\n";

fn base() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let root = std::fs::canonicalize(tmp.path()).unwrap_or_else(|e| panic!("canonicalize: {e}"));
    (tmp, root)
}

fn put(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap_or_else(|e| panic!("mkdir {}: {e}", dir.display()));
    }
    std::fs::write(&path, body).unwrap_or_else(|e| panic!("write {rel}: {e}"));
}

fn cli(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("spawn {args:?}: {e}"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `check` from `cwd` with no PATHS; returns stdout after asserting the run did not fail.
fn check(cwd: &Path) -> String {
    let out = cli(cwd, &["check", "--no-cache", "--fail-on", "never"]);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    text(&out.stdout)
}

#[test]
fn a_planted_config_above_the_git_root_is_ignored() {
    let (_tmp, base) = base();
    put(&base, "sloplint.toml", EXCLUDE_ALL);
    std::fs::create_dir_all(base.join("repo/.git")).unwrap_or_else(|e| panic!("mkdir: {e}"));
    put(&base, "repo/src/lib.rs", SAMPLE);
    let cwd = base.join("repo/src");

    let stdout = check(&cwd);
    assert!(
        stdout.contains(GENERIC),
        "the planted exclude applied: {stdout}"
    );
    assert!(stdout.contains("files=1 "), "{stdout}");

    let out = cli(&cwd, &["baseline", "--no-cache"]);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert!(
        base.join("repo/sloplint-baseline.json").is_file(),
        "baseline belongs to the repo"
    );
    assert!(
        !base.join("planted-baseline.json").exists()
            && !base.join("sloplint-baseline.json").exists(),
        "nothing may be written next to the planted config"
    );
}

#[test]
fn a_git_file_marks_the_boundary_like_a_git_directory() {
    let (_tmp, base) = base();
    put(&base, "sloplint.toml", EXCLUDE_ALL);
    put(&base, "repo/.git", "gitdir: /elsewhere\n");
    put(&base, "repo/src/lib.rs", SAMPLE);

    let stdout = check(&base.join("repo/src"));
    assert!(
        stdout.contains(GENERIC),
        "a .git file must stop the ancestor search so the planted config is ignored: {stdout}"
    );
}

#[test]
fn a_config_inside_the_git_root_still_applies() {
    let (_tmp, base) = base();
    std::fs::create_dir_all(base.join("repo/.git")).unwrap_or_else(|e| panic!("mkdir: {e}"));
    put(&base, "repo/sloplint.toml", GENERIC_OFF);
    put(&base, "repo/src/lib.rs", SAMPLE);

    let stdout = check(&base.join("repo/src"));
    assert!(
        !stdout.contains(GENERIC),
        "the config inside the git root must switch the rule off: {stdout}"
    );
}

#[test]
fn a_nearer_config_below_the_git_root_wins() {
    let (_tmp, base) = base();
    std::fs::create_dir_all(base.join("repo/.git")).unwrap_or_else(|e| panic!("mkdir: {e}"));
    put(&base, "repo/sloplint.toml", EXCLUDE_ALL);
    put(&base, "repo/pkg/sloplint.toml", "");
    put(&base, "repo/pkg/src/lib.rs", SAMPLE);

    let stdout = check(&base.join("repo/pkg/src"));
    assert!(
        stdout.contains(GENERIC),
        "the package config is the nearest: {stdout}"
    );
}

#[test]
fn an_ancestor_config_is_used_when_no_git_boundary_intervenes() {
    let (_tmp, base) = base();
    put(&base, "sloplint.toml", GENERIC_OFF);
    put(&base, "a/b/src/lib.rs", SAMPLE);

    let stdout = check(&base.join("a/b/src"));
    assert!(
        !stdout.contains(GENERIC),
        "with no .git boundary the ancestor config must still apply: {stdout}"
    );
}

fn assert_broken_package_boundary(plant: impl FnOnce(&Path)) {
    let (_tmp, root) = base();
    put(
        &root,
        "sloplint.toml",
        "[project]\nbaseline = \"outer.json\"\n",
    );
    put(&root, "outer.rs", SAMPLE);
    put(&root, "pkg/src/lib.rs", SAMPLE);
    let cwd = root.join("pkg/src");
    let marker = root.join("pkg").join("sloplint.toml");
    let snapshot = root.join("outer.json");
    plant(&marker);

    let assert_refused = |args: &[&str]| {
        let out = cli(&cwd, args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{args:?}: {stderr}");
        assert!(
            stderr.contains(&marker.display().to_string()),
            "{args:?}: {stderr}"
        );
    };
    for command in ["check", "baseline"] {
        assert_refused(&[command, "--no-cache", "--root", ".."]);
        assert_refused(&[command, "--no-cache"]);
    }
    assert!(!snapshot.exists());
    let prior = "{\"version\":1,\"findings\":[]}\n";
    put(&root, "outer.json", prior);
    assert_refused(&["baseline", "--no-cache"]);
    assert_eq!(
        std::fs::read(&snapshot).expect("parent baseline"),
        prior.as_bytes()
    );

    let explicit = cli(
        &cwd,
        &[
            "check",
            "--no-cache",
            "--config",
            "../../sloplint.toml",
            "--fail-on",
            "never",
        ],
    );
    assert!(explicit.status.success(), "{}", text(&explicit.stderr));
    std::fs::rename(&marker, root.join("parked")).expect("move broken marker");
    let inherited = cli(&cwd, &["baseline", "--no-cache"]);
    assert!(inherited.status.success(), "{}", text(&inherited.stderr));
    assert!(
        std::fs::read_to_string(snapshot)
            .expect("new parent baseline")
            .contains("outer.rs")
    );
}

#[test]
fn a_directory_at_the_package_config_stops_discovery() {
    assert_broken_package_boundary(|path| std::fs::create_dir(path).expect("config directory"));
}

#[cfg(unix)]
#[test]
fn a_dangling_package_config_stops_discovery() {
    assert_broken_package_boundary(|path| {
        std::os::unix::fs::symlink("removed.toml", path).expect("dangling config")
    });
}

#[test]
fn an_explicit_config_overrides_discovery() {
    let (_tmp, base) = base();
    put(&base, "sloplint.toml", EXCLUDE_ALL);
    std::fs::create_dir_all(base.join("repo/.git")).unwrap_or_else(|e| panic!("mkdir: {e}"));
    put(&base, "repo/src/lib.rs", SAMPLE);
    put(&base, "elsewhere/sloplint.toml", GENERIC_OFF);
    put(&base, "elsewhere/lib.rs", SAMPLE);

    let config = base.join("elsewhere/sloplint.toml");
    let root = base.join("elsewhere");
    let out = cli(
        &base.join("repo/src"),
        &[
            "check",
            "--no-cache",
            "--fail-on",
            "never",
            "-c",
            &config.to_string_lossy(),
            &root.to_string_lossy(),
        ],
    );
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(!stdout.contains(GENERIC), "{stdout}");
    assert!(
        stdout.contains("files=1 "),
        "the explicit root holds one source: {stdout}"
    );
}

#[test]
fn an_explicit_root_pins_the_tree_when_config_lives_elsewhere() {
    let (_tmp, base) = base();
    put(&base, "elsewhere/sloplint.toml", GENERIC_OFF);
    put(&base, "elsewhere/lib.rs", SAMPLE);
    put(&base, "checkout/src/lib.rs", SAMPLE);
    put(&base, "checkout/tests/other.rs", "fn helper() {}\n");
    let config = base.join("elsewhere/sloplint.toml");
    let root = base.join("checkout");
    let out = cli(
        &base,
        &[
            "check",
            "--no-cache",
            "--fail-on",
            "never",
            "--strictness",
            "strict",
            "--root",
            &root.to_string_lossy(),
            "-c",
            &config.to_string_lossy(),
        ],
    );
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("files=2 "),
        "the pinned root holds two sources: {stdout}"
    );
    assert!(
        stdout.contains("src/lib.rs"),
        "the checkout is linted: {stdout}"
    );
    assert!(
        !stdout.contains("elsewhere"),
        "the config dir is not linted: {stdout}"
    );
}
