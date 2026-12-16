//! Filtered and gated cache runs: filters never poison later runs.

use std::path::PathBuf;
use std::process::{Command, Output};

use super::isolated_cache::{CacheHome, GENERIC_TEXT, sample_project};
use super::{tempdir, write};

/// A cache populated by a `--rule` run must not hide rules from the next unfiltered run.
#[test]
fn audit_filter_cache_stays_unfiltered() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", "");
    write(
        &root,
        "sample.rs",
        "/// Handle.\npub fn handle(flag: bool) {}\n",
    );
    let home = CacheHome::new();
    let filtered = home.check(&root, &["--rule", "grep/generic-name"]);
    assert!(
        filtered.contains("[grep/generic-name]"),
        "the filtered run missed its rule"
    );
    assert!(
        !filtered.contains("[slop/echo-comment]"),
        "the filter leaked another rule"
    );
    assert_eq!(
        home.cache_files().len(),
        1,
        "the filtered run stored no cache, so the full run would pass cold"
    );
    let full = home.check(&root, &[]);
    assert!(
        full.contains("[grep/generic-name]"),
        "the full run after the filtered cache missed generic-name"
    );
    assert!(
        full.contains("[slop/echo-comment]"),
        "the filtered cache poisoned the later full run"
    );
}

/// Gate-only flags must not invalidate stored analysis, while a rule level must.
/// The shard bytes stay identical across `--fail-on` and `--min-confidence` runs
/// and change once `grep/generic-name` is disabled.
#[test]
fn gate_only_flags_reuse_stored_shards_while_rule_levels_do_not() {
    let (_tmp, root) = sample_project();
    let home = CacheHome::new();
    let run = |extra: &[&str]| -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sloplint"));
        command
            .current_dir(&root)
            .args(["check", "--strictness", "standard"])
            .args(extra);
        home.isolate(&mut command)
            .output()
            .unwrap_or_else(|e| panic!("spawn sloplint: {e}"))
    };
    let cold = run(&["--fail-on", "never"]);
    assert!(
        cold.status.success(),
        "the cold run must succeed: {:?}: {}",
        cold.status,
        String::from_utf8_lossy(&cold.stderr)
    );
    assert!(
        String::from_utf8_lossy(&cold.stdout).contains(GENERIC_TEXT),
        "the cold run must report the generic-name finding"
    );
    let files = home.cache_files();
    assert_eq!(files.len(), 1, "one project stores one shard: {files:?}");
    let before = std::fs::read(&files[0]).unwrap_or_else(|e| panic!("read shard: {e}"));
    let gated = run(&["--fail-on", "major", "--min-confidence", "high"]);
    assert!(
        gated.status.success(),
        "the gated run must succeed: {:?}: {}",
        gated.status,
        String::from_utf8_lossy(&gated.stderr)
    );
    let after = std::fs::read(&files[0]).unwrap_or_else(|e| panic!("read shard: {e}"));
    assert_eq!(
        before, after,
        "gate-only flags must reuse the stored shard bytes"
    );
    write(
        &root,
        "sloplint.toml",
        "[rules.\"grep/generic-name\"]\nlevel = \"off\"\n",
    );
    let releveled = run(&["--fail-on", "never"]);
    assert!(
        releveled.status.success(),
        "the releveled run must succeed: {:?}: {}",
        releveled.status,
        String::from_utf8_lossy(&releveled.stderr)
    );
    assert!(
        !String::from_utf8_lossy(&releveled.stdout).contains(GENERIC_TEXT),
        "disabling the rule must drop its finding"
    );
    let rotated = std::fs::read(&files[0]).unwrap_or_else(|e| panic!("read shard: {e}"));
    assert_ne!(
        before, rotated,
        "a rule level changes analysis and must not reuse the stored shard bytes"
    );
}

const DEEP_LEVELS: &str = "[rules.\"complexity/cognitive-depth\"]\nlevel = \"minor\"\n[rules.\"complexity/nesting-depth\"]\nlevel = \"minor\"\n";

const DEEP_FN: &str = "pub fn reconcile_ledger(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {\n    if a > 0 {\n        if b > 0 {\n            if c > 0 {\n                if d > 0 {\n                    if e > 0 {\n                        if f > 0 {\n                            return 1;\n                        }\n                    }\n                }\n            }\n        }\n    }\n    0\n}\n";

fn deep_project() -> (tempfile::TempDir, PathBuf) {
    let (tmp, root) = tempdir();
    write(&root, "sloplint.toml", DEEP_LEVELS);
    write(&root, "src/lib.rs", DEEP_FN);
    (tmp, root)
}

#[test]
fn filtered_cache_keeps_sibling_depth_finding() {
    let (_tmp, root) = deep_project();
    let home = CacheHome::new();
    let cognitive = home.check(&root, &["--rule", "complexity/cognitive-depth"]);
    assert!(
        cognitive.contains("[complexity/cognitive-depth]"),
        "the cognitive run missed its finding: {cognitive}"
    );
    let nesting = home.check(&root, &["--rule", "complexity/nesting-depth"]);
    assert!(
        nesting.contains("[complexity/nesting-depth]"),
        "the cached file hid the nesting finding: {nesting}"
    );
}

#[test]
fn warm_unfiltered_matches_cold_after_filtered_warmup() {
    let (_tmp, root) = deep_project();
    let home = CacheHome::new();
    home.check(&root, &["--rule", "complexity/nesting-depth"]);
    let warm = home.check(&root, &[]);
    let cold = CacheHome::new().check(&root, &[]);
    assert_eq!(
        warm, cold,
        "a filtered warmup changed the later unfiltered run"
    );
}

#[test]
fn cached_implementation_counts_follow_package_peers() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", "");
    write(
        &root,
        "contract.go",
        include_str!("../fixtures/slop/single-impl-abstraction__go/contract.go"),
    );
    write(
        &root,
        "device.go",
        include_str!("../fixtures/slop/single-impl-abstraction__go/device.go"),
    );
    let home = CacheHome::new();
    let rules = [
        "--rule",
        "slop/single-impl-abstraction",
        "--rule",
        "meta/parse-error",
    ];
    for (peer, report) in [
        (
            "package stream_test\ntype sender interface { send() }\ntype fake struct{}\nfunc (fake) send() {}\nvar _ sender = fake{}\n",
            true,
        ),
        (
            "package stream\ntype fake struct{}\nfunc (fake) send() {}\n",
            false,
        ),
        (
            "package stream\ntype fake struct{}\nfunc (fake) other() {}\n",
            true,
        ),
    ] {
        write(&root, "peer_test.go", peer);
        let warm = home.check(&root, &rules);
        assert_eq!(warm, CacheHome::new().check(&root, &rules));
        assert!(!warm.contains("[meta/parse-error]"), "{warm}");
        assert_eq!(warm.contains("contract.go:2"), report, "{warm}");
    }
    assert!(!home.cache_files().is_empty());
}

#[test]
fn cached_protocols_follow_inherited_implementations_in_other_files() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", "");
    write(
        &root,
        "Source.m",
        include_str!("../fixtures/slop/single-impl-abstraction-near-miss__objc/Source.m"),
    );
    let home = CacheHome::new();
    let rules = [
        "--rule",
        "slop/single-impl-abstraction",
        "--rule",
        "meta/parse-error",
    ];
    for (source, report) in [
        ("@class Chapter;\n", true),
        (
            include_str!("../fixtures/slop/single-impl-abstraction-near-miss__objc/Child.m"),
            false,
        ),
        ("@class Chapter;\n", true),
    ] {
        write(&root, "Child.m", source);
        let warm = home.check(&root, &rules);
        assert_eq!(warm, CacheHome::new().check(&root, &rules));
        assert!(!warm.contains("[meta/parse-error]"), "{warm}");
        assert_eq!(warm.contains("Source.m:6"), report, "{warm}");
    }
    assert!(!home.cache_files().is_empty());
}

#[test]
fn cached_aliases_follow_the_current_declaring_package() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", "");
    write(
        &root,
        "Front.kt",
        "package front\ntypealias Product = bridge.Item\n",
    );
    write(
        &root,
        "Bridge.kt",
        "package bridge\ntypealias Item = catalog.Item\n",
    );
    let home = CacheHome::new();
    let rules = ["--rule", "slop/barrel-file", "--rule", "meta/parse-error"];
    let catalog = "package catalog\nclass Item\n";
    write(&root, "Stock.kt", catalog);
    let cold = home.check(&root, &rules);
    assert!(
        cold.contains("Front.kt:1")
            && cold.contains("[slop/barrel-file]")
            && cold.contains("Bridge.kt"),
        "{cold}"
    );
    assert!(!home.cache_files().is_empty());
    assert_eq!(home.check(&root, &rules), cold);
    for changed in [
        "package another\nclass Item\n",
        "package catalog\nclass Item\nfun broken( {\n",
    ] {
        write(&root, "Stock.kt", changed);
        let updated = home.check(&root, &rules);
        assert_eq!(updated, CacheHome::new().check(&root, &rules));
        assert!(!updated.contains("[slop/barrel-file]"), "{updated}");
        assert_eq!(
            updated.contains("[meta/parse-error]"),
            changed.contains("broken"),
            "{updated}"
        );
        write(&root, "Stock.kt", catalog);
        assert_eq!(home.check(&root, &rules), cold);
    }
    for name in ["Bridge.kt", "Stock.kt"] {
        let production = root.join(name);
        let test = root.join("tests").join(name);
        std::fs::create_dir_all(root.join("tests")).expect("create test sources");
        std::fs::rename(&production, &test).expect("move declaration to tests");
        let moved = home.check(&root, &rules);
        assert_eq!(moved, CacheHome::new().check(&root, &rules));
        assert!(!moved.contains("[slop/barrel-file]"), "{moved}");
        std::fs::rename(&test, &production).expect("restore production source");
        assert_eq!(home.check(&root, &rules), cold);
    }
}

#[test]
fn cached_swift_exports_follow_the_selected_source() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", "");
    write(
        &root,
        "Sources/Front/API.swift",
        "@_exported import Bridge\n",
    );
    write(
        &root,
        "Sources/Bridge/Pass.swift",
        "@_exported import Leaf\n",
    );
    write(
        &root,
        "Sources/Bridge/Direct.swift",
        "public struct Direct {}\n",
    );
    write(
        &root,
        "Sources/Leaf/Payload.swift",
        "public struct Payload {}\n",
    );
    let home = CacheHome::new();
    let rules = ["--rule", "slop/barrel-file", "--rule", "meta/parse-error"];
    let manifest = include_str!("../fixtures/slop/barrel-file__swift/Package.swift");
    for (source, chain) in [
        (manifest.to_owned(), true),
        (manifest.replace("Pass.swift", "Direct.swift"), false),
        (format!("\n{manifest}"), true),
    ] {
        write(&root, "Package.swift", &source);
        let warm = home.check(&root, &rules);
        assert_eq!(warm, CacheHome::new().check(&root, &rules));
        assert!(!warm.contains("[meta/parse-error]"), "{warm}");
        assert_eq!(warm.contains("[slop/barrel-file]"), chain, "{warm}");
        if chain {
            assert!(
                warm.contains("Sources/Front/API.swift:1")
                    && warm.contains("Sources/Bridge/Pass.swift"),
                "{warm}"
            );
        }
    }
    write(
        &root,
        "Sources/Leaf/Payload.swift",
        "public struct Payload {\n",
    );
    let broken = home.check(&root, &rules);
    assert_eq!(broken, CacheHome::new().check(&root, &rules));
    assert!(
        broken.contains("[meta/parse-error]") && broken.contains("Sources/Leaf/Payload.swift:"),
        "{broken}"
    );
    assert!(!broken.contains("[slop/barrel-file]"), "{broken}");
    assert!(!home.cache_files().is_empty());
}

#[test]
fn cached_dart_exports_follow_the_nearest_pubspec() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", "");
    write(&root, "pubspec.yaml", "name: other\n");
    write(
        &root,
        "pkg/lib/front.dart",
        "export 'package:other/bridge.dart';\n",
    );
    write(&root, "pkg/lib/bridge.dart", "export 'leaf.dart';\n");
    write(
        &root,
        "pkg/lib/reverse.dart",
        "export 'bridge.dart' if (dart.library.io) 'package:other/leaf.dart';\n",
    );
    write(
        &root,
        "pkg/lib/conditional.dart",
        "export 'leaf.dart' if (dart.library.io) 'package:other/leaf.dart';\n",
    );
    write(
        &root,
        "pkg/lib/through.dart",
        "export 'conditional.dart';\n",
    );
    write(
        &root,
        "pkg/lib/same.dart",
        "export 'bridge.dart' if (dart.library.io) 'package:other/bridge.dart';\n",
    );
    write(&root, "pkg/lib/leaf.dart", "class Leaf {}\n");
    let home = CacheHome::new();
    let rules = ["--rule", "slop/barrel-file", "--rule", "meta/parse-error"];
    for (manifest, local) in [
        ("name: local_app\n", false),
        ("name: 'other' # package\n", true),
        ("dependencies:\n  name: other\n", false),
        ("name: other\nname: local_app\n", false),
        ("name: other\n", true),
    ] {
        write(&root, "pkg/pubspec.yaml", manifest);
        let warm = home.check(&root, &rules);
        assert_eq!(warm, CacheHome::new().check(&root, &rules));
        assert!(!warm.contains("[meta/parse-error]"), "{warm}");
        assert_eq!(
            warm.contains("[slop/barrel-file]"),
            local,
            "{manifest}: {warm}"
        );
        for path in ["pkg/lib/through.dart:1", "pkg/lib/same.dart:1"] {
            assert_eq!(warm.contains(path), local, "{manifest}: {warm}");
        }
        assert!(
            !warm.contains("pkg/lib/reverse.dart:1"),
            "{manifest}: {warm}"
        );
        if local {
            assert!(
                warm.contains("pkg/lib/front.dart:1") && warm.contains("pkg/lib/bridge.dart"),
                "{warm}"
            );
        }
    }
}
