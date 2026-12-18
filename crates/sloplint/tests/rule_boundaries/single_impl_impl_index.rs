//! `slop/single-impl-abstraction`: an abstraction is reported only when exactly one type implements it.

use sloplint::{RunOptions, execute};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::rules::RuleFilter;
use sloplint_core::suppress::RulePattern;

const RULE: &str = "slop/single-impl-abstraction";

fn interface(name: &str) -> (String, String) {
    (
        format!("src/{name}.java"),
        format!("interface {name} {{\n    void run();\n}}\n"),
    )
}

fn implementor(class: &str, interface: &str) -> (String, String) {
    (
        format!("src/{class}.java"),
        format!(
            "public class {class} implements {interface} {{\n    @Override\n    public void run() {{\n    }}\n}}\n"
        ),
    )
}

/// `(path, message)` of every finding for a project made of `files`.
fn reported(files: &[(String, String)]) -> Vec<(String, String)> {
    let tmp = tempfile::tempdir().unwrap();
    for (rel, contents) in files {
        let path = tmp.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    let execution = execute(&RunOptions {
        cwd: tmp.path().to_path_buf(),
        root: Some(tmp.path().to_path_buf()),
        strictness: Some(Strictness::Standard),
        mode: Some(Mode::Threshold),
        rule_filter: RuleFilter(vec![RulePattern::parse(RULE).unwrap()]),
        use_cache: false,
        jobs: 2,
        ..RunOptions::default()
    })
    .unwrap();
    execution
        .report
        .findings
        .iter()
        .inspect(|finding| assert_eq!(&*finding.rule, RULE))
        .map(|finding| (finding.path.to_string(), finding.message.clone()))
        .collect()
}

#[test]
fn single_implementation_is_reported_with_its_location() {
    let files = [interface("Lone"), implementor("Worker", "Lone")];
    assert_eq!(
        reported(&files),
        [(
            "src/Lone.java".to_string(),
            "`Lone` has exactly one implementation (src/Worker.java:1)".to_string()
        )]
    );
}

#[test]
fn second_implementation_in_another_file_clears_the_report() {
    let files = [
        interface("Drawable"),
        implementor("Circle", "Drawable"),
        implementor("Square", "Drawable"),
    ];
    let found = reported(&files);
    assert!(
        found.is_empty(),
        "a second implementation in another file must clear the report, but got {found:?}"
    );
}

#[test]
fn second_implementation_in_the_same_file_clears_the_report() {
    let (circle_path, circle_source) = implementor("Circle", "Drawable");
    let extra =
        "\nclass Square implements Drawable {\n    @Override\n    public void run() {\n    }\n}\n";
    let files = [
        interface("Drawable"),
        (circle_path, format!("{circle_source}{extra}")),
    ];
    let found = reported(&files);
    assert!(
        found.is_empty(),
        "a second implementation in the same file must clear the report, but got {found:?}"
    );
}

#[test]
fn abstraction_without_implementation_is_not_reported() {
    let found = reported(&[interface("Orphan")]);
    assert!(
        found.is_empty(),
        "an abstraction with no implementation must not be reported, but got {found:?}"
    );
}

#[test]
fn each_abstraction_resolves_against_its_own_implementations() {
    let mut files: Vec<(String, String)> = (0..60).map(|i| interface(&format!("I{i}"))).collect();
    for i in (0..60).filter(|i| i % 3 != 0) {
        files.push(implementor(&format!("A{i}"), &format!("I{i}")));
    }
    for i in (0..60).filter(|i| i % 3 == 2) {
        files.push(implementor(&format!("B{i}"), &format!("I{i}")));
    }
    let expected: Vec<(String, String)> = {
        let mut rows: Vec<(String, String)> = (0..60)
            .filter(|i| i % 3 == 1)
            .map(|i| {
                (
                    format!("src/I{i}.java"),
                    format!("`I{i}` has exactly one implementation (src/A{i}.java:1)"),
                )
            })
            .collect();
        rows.sort();
        rows
    };
    assert_eq!(reported(&files), expected);
}

#[test]
fn rust_concrete_generic_self_impls_clear_single_impl() {
    let files = [(
        "src/collect.rs".to_string(),
        "pub(crate) mod sealed {\n\
         \x20   pub trait FromStreamPriv<T> {\n\
         \x20       fn collect(&self);\n\
         \x20   }\n\
         }\n\
         impl sealed::FromStreamPriv<()> for () {\n\
         \x20   fn collect(&self) {}\n\
         }\n\
         impl<T: AsRef<str>> sealed::FromStreamPriv<T> for String {\n\
         \x20   fn collect(&self) {}\n\
         }\n\
         impl<T> sealed::FromStreamPriv<T> for Vec<T> {\n\
         \x20   fn collect(&self) {}\n\
         }\n\
         trait Collect<T> {\n\
         \x20   fn push(&mut self, item: T);\n\
         }\n\
         impl<T> Collect<T> for Vec<T> {\n\
         \x20   fn push(&mut self, _item: T) {}\n\
         }\n\
         impl<T> Collect<T> for Box<[T]> {\n\
         \x20   fn push(&mut self, _item: T) {}\n\
         }\n"
        .to_string(),
    )];
    let found = reported(&files);
    assert!(
        found.is_empty(),
        "distinct concrete generic Self impls must clear single-impl, but got {found:?}"
    );
}

#[test]
fn rust_single_concrete_generic_self_impl_still_reports() {
    let files = [(
        "src/collect.rs".to_string(),
        "trait Collect<T> {\n\
         \x20   fn push(&mut self, item: T);\n\
         }\n\
         impl<T> Collect<T> for Vec<T> {\n\
         \x20   fn push(&mut self, _item: T) {}\n\
         }\n\
         impl<T, U: Collect<T>> Collect<T> for &mut U {\n\
         \x20   fn push(&mut self, _item: T) {}\n\
         }\n"
        .to_string(),
    )];
    assert_eq!(
        reported(&files),
        [(
            "src/collect.rs".to_string(),
            "`Collect` has exactly one implementation (src/collect.rs:4)".to_string()
        )]
    );
}

#[test]
fn rust_blanket_impl_alone_stays_silent() {
    let files = [(
        "src/blanket.rs".to_string(),
        "trait Blanket<T> {\n\
         \x20   fn take(&self, item: T);\n\
         }\n\
         impl<T> Blanket<T> for T {\n\
         \x20   fn take(&self, _item: T) {}\n\
         }\n\
         trait RefBlanket {\n\
         \x20   fn mark(&self);\n\
         }\n\
         impl<T> RefBlanket for &T {\n\
         \x20   fn mark(&self) {}\n\
         }\n"
        .to_string(),
    )];
    let found = reported(&files);
    assert!(
        found.is_empty(),
        "blanket impls must not report as single-impl, but got {found:?}"
    );
}

#[test]
fn swift_protocol_implementations_belong_to_their_declared_owners() {
    let mut files: Vec<(String, String)> = vec![
        (
            "src/Containers.swift".into(),
            "enum X { protocol P {} }\nenum Y { protocol P {} }\n".into(),
        ),
        ("src/A.swift".into(), "struct A: X.P {}\n".into()),
        (
            "src/B.swift".into(),
            "struct B {}\nextension B: Y.P {}\n".into(),
        ),
    ];
    let x: (String, String) = (
        "src/Containers.swift".into(),
        "`X.P` has exactly one implementation (src/A.swift:1)".into(),
    );
    let y: (String, String) = (
        "src/Containers.swift".into(),
        "`Y.P` has exactly one implementation (src/B.swift:2)".into(),
    );
    assert_eq!(reported(&files), [x, y.clone()]);
    files.push((
        "src/Host.swift".into(),
        "enum Host { struct C {} }\nextension Host.C: X.P {}\n".into(),
    ));
    assert_eq!(reported(&files), [y]);
}

#[test]
fn swift_qualified_conformances_never_match_an_unrelated_short_name() {
    let mut files: Vec<(String, String)> = vec![
        ("src/P.swift".into(), "protocol P {}\n".into()),
        ("src/A.swift".into(), "struct A: External.P {}\n".into()),
    ];
    assert!(reported(&files).is_empty());
    files.push((
        "src/B.swift".into(),
        "struct B {}\nextension B: P {}\n".into(),
    ));
    assert_eq!(
        reported(&files),
        [(
            "src/P.swift".into(),
            "`P` has exactly one implementation (src/B.swift:2)".into()
        )]
    );
}

#[test]
fn swift_warm_cache_rescopes_conformance_when_nested_protocol_appears() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    let cache_root = tmp.path().join("cache");
    let src = project.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&cache_root).unwrap();
    let defs = src.join("Defs.swift");
    let initial = "protocol P {}\n\nenum X {}\n";
    std::fs::write(&defs, initial).unwrap();
    std::fs::write(src.join("Impl.swift"), "extension X { struct A: P {} }\n").unwrap();
    let run = || {
        let execution = execute(&RunOptions {
            cwd: project.clone(),
            root: Some(project.clone()),
            strictness: Some(Strictness::Standard),
            mode: Some(Mode::Threshold),
            rule_filter: RuleFilter(vec![RulePattern::parse(RULE).unwrap()]),
            cache_root: Some(cache_root.clone()),
            use_cache: true,
            jobs: 2,
            ..RunOptions::default()
        })
        .unwrap();
        execution
            .report
            .findings
            .iter()
            .inspect(|finding| assert_eq!(&*finding.rule, RULE))
            .map(|finding| (finding.path.to_string(), finding.message.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        run(),
        [(
            "src/Defs.swift".to_string(),
            "`P` has exactly one implementation (src/Impl.swift:1)".to_string()
        )]
    );
    std::fs::write(&defs, "protocol P {}\n\nenum X { protocol P {} }\n").unwrap();
    assert_eq!(
        run(),
        [(
            "src/Defs.swift".to_string(),
            "`X.P` has exactly one implementation (src/Impl.swift:1)".to_string()
        )]
    );
    std::fs::write(&defs, initial).unwrap();
    assert_eq!(
        run(),
        [(
            "src/Defs.swift".to_string(),
            "`P` has exactly one implementation (src/Impl.swift:1)".to_string()
        )]
    );
}

#[test]
fn skipped_adopters_block_only_their_package_even_when_reporting_one_file() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    let cache_root = tmp.path().join("cache");
    let src = root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&cache_root).unwrap();
    let path = src.join("measured.lgo");
    std::fs::write(&path, "package parcels\ntype measured interface { const Size int }\ntype Box struct : measured { Size int }\n").unwrap();
    let generated = "// Code generated by layout. DO NOT EDIT.\npackage parcels\ntype Bin struct : measured { Size int }\n";
    std::fs::write(root.join("elsewhere.lgo"), generated).unwrap();
    let run = || {
        execute(&RunOptions {
            cwd: root.clone(),
            root: Some(root.clone()),
            paths: vec![path.clone()],
            mode: Some(Mode::Threshold),
            strictness: Some(Strictness::Standard),
            rule_filter: RuleFilter(vec![RulePattern::parse(RULE).unwrap()]),
            use_cache: true,
            cache_root: Some(cache_root.clone()),
            jobs: 1,
            ..RunOptions::default()
        })
        .unwrap()
        .report
        .findings
    };
    assert_eq!(run().len(), 1);
    let other = src.join("bin.lgo");
    std::fs::write(&other, generated).unwrap();
    assert!(run().is_empty());
    std::fs::write(&other, b"package parcels\n\xff").unwrap();
    assert!(run().is_empty());
    std::fs::write(other, "package parcels\ntype Bin struct { Capacity int }\n").unwrap();
    assert_eq!(run().len(), 1);
}
