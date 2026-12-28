use super::*;
use crate::facts::{Function, Visibility};
use crate::finding::line_starts;
use crate::lang::Lang;
use crate::role::{RoleRegion, Shift};

fn world_facts(role: CodeRole) -> WorldFacts {
    WorldFacts {
        lang: Lang::Rust,
        role,
        regions: Vec::new(),
        package: "ledger".to_string(),
        package_from_manifest: false,
        has_inline_tests: false,
        public_functions: 0,
        definitions: Vec::new(),
        abstractions: Vec::new(),
        impls: Vec::new(),
        type_module: None,
        barrel: None,
        imports: Vec::new(),
        reexports: Vec::new(),
    }
}

fn test_preset(_: Strictness) -> Preset {
    Preset {
        level: Level::At(Severity::Major),
        options: toml::Table::new(),
    }
}

fn test_build(_: toml::Table) -> Result<Box<dyn WorldRule>, String> {
    Err("unused".to_string())
}

#[test]
fn world_findings_shift_by_file_role() {
    let info = RuleInfo {
        id: "test/world-shift",
        family: Family::Agent,
        summary: "test",
        why: "test",
        confidence: Confidence::High,
        roles: RolePolicy {
            entry: Shift::Keep,
            test: Shift::Off,
            support: Shift::Keep,
            bench: Shift::Lower1,
            example: Shift::Keep,
        },
        preset: test_preset,
        build: Build::World(test_build),
    };
    let set = RuleSet {
        file_rules: Vec::new(),
        world_rules: Vec::new(),
        resolved: Vec::new(),
        levels: BTreeMap::from([("test/world-shift".to_string(), Level::At(Severity::Major))]),
        graded: BTreeSet::new(),
        active: BTreeSet::new(),
        filter: RuleFilter::default(),
        custom: Vec::new(),
    };
    let library = world_facts(CodeRole::Library);
    let tested = world_facts(CodeRole::Test);
    let bench = world_facts(CodeRole::Bench);
    let files = [
        WorldFile {
            parsed: true,
            path: "a.rs",
            facts: &library,
        },
        WorldFile {
            parsed: true,
            path: "m.rs",
            facts: &tested,
        },
        WorldFile {
            parsed: true,
            path: "z.rs",
            facts: &bench,
        },
    ];
    let mut found = vec![
        Finding::at_file(
            "z.rs",
            info.id,
            Severity::Major,
            "z".to_string(),
            "f".to_string(),
        ),
        Finding::at_file(
            "a.rs",
            info.id,
            Severity::Major,
            "a".to_string(),
            "f".to_string(),
        ),
        Finding::at_file(
            "m.rs",
            info.id,
            Severity::Major,
            "m".to_string(),
            "f".to_string(),
        ),
    ];
    let index = files.iter().map(|file| (file.path, file.facts)).collect();
    set.finish_world_findings(&info, &index, &mut found);
    let mut got: Vec<(&str, Severity)> = found
        .iter()
        .map(|finding| (&*finding.path, finding.severity))
        .collect();
    got.sort_unstable();
    assert_eq!(got, [("a.rs", Severity::Major), ("z.rs", Severity::Minor)]);
    assert!(
        found
            .iter()
            .all(|finding| finding.confidence == Confidence::High),
        "world findings carry the rule's confidence"
    );
}

#[test]
fn overlapping_depth_collapses_to_one_identity_per_site() {
    let source = "fn reconcile_ledger() {}\n";
    let facts = FileFacts {
        lang: Lang::Rust,
        path: "src/ledger.rs",
        source,
        line_starts: line_starts(source),
        line_identities: std::collections::HashMap::new(),
        role: CodeRole::Library,
        regions: Vec::new(),
        line_count: 1,
        package: "ledger".to_string(),
        is_generated: false,
        functions: vec![Function {
            name: "reconcile_ledger",
            body_start_byte: 0,
            end_byte: u32::MAX,
            shadow_params: Vec::new(),
            pos: Pos { line: 1, byte: 3 },
            doc: vec![],
            doc_pos: None,
            visibility: Visibility::Exported,
            signature_forced: false,
            entry_point: false,
            in_test: false,
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            is_method: false,
            receiver: None,
            end_line: 1,
            has_value_return: false,
            params: vec![],
            return_type: None,
            untyped_throws: false,
            missing_annotations: vec![],
            cognitive: 100,
            max_depth: 20,
            deepest_line: 1,
            sole_call: None,
        }],
        calls: vec![],
        bindings: vec![],
        imports: vec![],
        types: vec![],
        impls: vec![],
        wildcard_arms: vec![],
        handlers: vec![],
        closure_scopes: Vec::new(),
        function_symbols: Default::default(),
        redundant_elses: Vec::new(),
        blocking_sleeps: Vec::new(),
        assertions: vec![],
        field_copies: vec![],
        field_copy_origins: std::collections::HashMap::new(),
        dynamic_symbols: vec![],
        ambient: vec![],
        comments: Vec::new(),
        body_comments: vec![],
        type_module: None,
        barrel: None,
        has_inline_tests: false,
    };
    let mut config = Config::default();
    config.project.strictness = Strictness::Strict;
    let rules = RuleSet::new(&config, &RuleFilter::default()).expect("the catalog rules resolve");
    let mut found = rules.check_file(&facts);
    assert_eq!(
        found
            .iter()
            .filter(|f| f.rule.as_ref() == "complexity/cognitive-depth")
            .count(),
        1,
        "the cached output keeps the cognitive finding"
    );
    assert_eq!(
        found
            .iter()
            .filter(|f| f.rule.as_ref() == "complexity/nesting-depth")
            .count(),
        1,
        "the cached output keeps the nesting identity beside it"
    );
    rules.collapse_overlapping_depth(&mut found);
    assert!(
        found
            .iter()
            .any(|f| f.rule.as_ref() == "complexity/cognitive-depth"),
        "the deep function still reports cognitive depth"
    );
    assert!(
        found
            .iter()
            .all(|f| f.rule.as_ref() != "complexity/nesting-depth"),
        "display keeps one identity for the flagged function"
    );
    let mut cousins = nesting_pair(1, 3, 20);
    rules.collapse_overlapping_depth(&mut cousins);
    assert_eq!(
        cousins.len(),
        2,
        "a nesting finding on the same line but another column is another function"
    );
    let filtered = RuleSet::new(
        &config,
        &RuleFilter(vec![crate::suppress::RulePattern::Exact(
            "complexity/nesting-depth".into(),
        )]),
    )
    .expect("the catalog rules resolve");
    let mut kept = rules.check_file(&facts);
    filtered.collapse_overlapping_depth(&mut kept);
    assert_eq!(
        kept.iter()
            .filter(|f| f.rule.as_ref() == "complexity/nesting-depth")
            .count(),
        1,
        "a run that does not select cognitive keeps nesting"
    );
}

fn depth_finding(rule: &str, severity: Severity, confidence: Confidence) -> Finding {
    let mut finding = Finding::at_file(
        "src/ledger.rs",
        rule,
        severity,
        "m".to_string(),
        "f".to_string(),
    );
    finding.line = 1;
    finding.column = 1;
    finding.confidence = confidence;
    finding.file_wide = false;
    finding
}

#[test]
fn overlapping_depth_keeps_the_strongest_and_prefers_cognitive_on_ties() {
    let rules = strict_rules();
    let remaining = |nesting_severity: Severity,
                     nesting_confidence: Confidence,
                     cognitive_severity: Severity,
                     cognitive_confidence: Confidence|
     -> Vec<String> {
        let mut found = vec![
            depth_finding(
                "complexity/nesting-depth",
                nesting_severity,
                nesting_confidence,
            ),
            depth_finding(
                "complexity/cognitive-depth",
                cognitive_severity,
                cognitive_confidence,
            ),
        ];
        rules.collapse_overlapping_depth(&mut found);
        found
            .iter()
            .map(|finding| finding.rule.to_string())
            .collect()
    };
    assert_eq!(
        remaining(
            Severity::Major,
            Confidence::Medium,
            Severity::Info,
            Confidence::High,
        ),
        vec!["complexity/nesting-depth".to_string()]
    );
    assert_eq!(
        remaining(
            Severity::Info,
            Confidence::High,
            Severity::Major,
            Confidence::Low,
        ),
        vec!["complexity/cognitive-depth".to_string()]
    );
    assert_eq!(
        remaining(
            Severity::Major,
            Confidence::High,
            Severity::Major,
            Confidence::Low,
        ),
        vec!["complexity/nesting-depth".to_string()]
    );
    assert_eq!(
        remaining(
            Severity::Major,
            Confidence::Medium,
            Severity::Major,
            Confidence::Medium,
        ),
        vec!["complexity/cognitive-depth".to_string()]
    );
}

fn nesting_pair(line: u32, cog_col: u32, nest_col: u32) -> Vec<Finding> {
    let mut cognitive = Finding::at_file(
        "src/ledger.rs",
        "complexity/cognitive-depth",
        Severity::Minor,
        "c".to_string(),
        "f".to_string(),
    );
    cognitive.line = line;
    cognitive.column = cog_col;
    cognitive.file_wide = false;
    let mut nesting = Finding::at_file(
        "src/ledger.rs",
        "complexity/nesting-depth",
        Severity::Minor,
        "n".to_string(),
        "f".to_string(),
    );
    nesting.line = line;
    nesting.column = nest_col;
    nesting.file_wide = false;
    vec![cognitive, nesting]
}

fn oversized_facts(source: &str, role: CodeRole, regions: Vec<RoleRegion>) -> FileFacts<'_> {
    FileFacts {
        lang: Lang::Rust,
        path: "src/ledger.rs",
        source,
        line_starts: line_starts(source),
        line_identities: std::collections::HashMap::new(),
        role,
        regions,
        line_count: u32::try_from(source.lines().count()).expect("lines fit u32"),
        package: "ledger".to_string(),
        is_generated: false,
        functions: vec![],
        calls: vec![],
        bindings: vec![],
        imports: vec![],
        types: vec![],
        impls: vec![],
        wildcard_arms: vec![],
        handlers: vec![],
        closure_scopes: Vec::new(),
        function_symbols: Default::default(),
        redundant_elses: Vec::new(),
        blocking_sleeps: Vec::new(),
        assertions: vec![],
        field_copies: vec![],
        field_copy_origins: std::collections::HashMap::new(),
        dynamic_symbols: vec![],
        ambient: vec![],
        comments: Vec::new(),
        body_comments: vec![],
        type_module: None,
        barrel: None,
        has_inline_tests: false,
    }
}

fn strict_rules() -> RuleSet {
    let mut config = Config::default();
    config.project.strictness = Strictness::Strict;
    RuleSet::new(&config, &RuleFilter::default()).expect("the catalog rules resolve")
}

fn budget_findings(rules: &RuleSet, facts: &FileFacts<'_>) -> Vec<Finding> {
    rules
        .check_file(facts)
        .into_iter()
        .filter(|finding| finding.rule.as_ref() == "agent/file-token-budget")
        .collect()
}

#[test]
fn file_budget_survives_a_leading_test_region() {
    let mut source = String::from("#[test]\nfn smoke() {}\n}\n");
    source.push_str(&"fn filler_line() {}\n".repeat(608));
    let leading_test = oversized_facts(
        &source,
        CodeRole::Library,
        vec![RoleRegion {
            start_line: 1,
            start_column: 1,
            end_line: 3,
            end_column: u32::MAX,
            role: CodeRole::Test,
        }],
    );
    let plain = oversized_facts(&source, CodeRole::Library, Vec::new());
    let rules = strict_rules();
    let reported = budget_findings(&rules, &leading_test);
    let normal = budget_findings(&rules, &plain);
    assert_eq!(
        reported.len(),
        1,
        "a test region at line 1 cannot hide the library budget"
    );
    assert_eq!(
        normal.len(),
        1,
        "the same source without the region keeps reporting"
    );
    assert_eq!(
        reported[0].severity, normal[0].severity,
        "the file-wide budget keeps the severity a library file earns"
    );
}

#[test]
fn file_budget_still_drops_for_whole_test_files() {
    let mut source = String::from("#[test]\nfn smoke() {}\n}\n");
    source.push_str(&"fn filler_line() {}\n".repeat(608));
    let facts = oversized_facts(&source, CodeRole::Test, Vec::new());
    let rules = strict_rules();
    assert!(
        budget_findings(&rules, &facts).is_empty(),
        "a file whose role is test keeps its budget silence"
    );
}

#[test]
fn barrel_finding_survives_a_leading_test_region() {
    let mut library = world_facts(CodeRole::Library);
    library.lang = Lang::TypeScript;
    library.regions = vec![RoleRegion {
        start_line: 1,
        start_column: 1,
        end_line: 3,
        end_column: u32::MAX,
        role: CodeRole::Test,
    }];
    library.barrel = Some(vec![vec!["src/prelude.ts".to_string()]]);
    let mut prelude = world_facts(CodeRole::Library);
    prelude.lang = Lang::TypeScript;
    prelude.barrel = Some(vec![vec!["src/leaf.ts".to_string()]]);
    let files = [
        WorldFile {
            parsed: true,
            path: "src/lib.ts",
            facts: &library,
        },
        WorldFile {
            parsed: true,
            path: "src/prelude.ts",
            facts: &prelude,
        },
    ];
    let rules = strict_rules();
    let mut found = rules.check_world(&files);
    found.retain(|finding| finding.rule.as_ref() == "slop/barrel-file");
    assert_eq!(
        found.len(),
        1,
        "a test region at line 1 cannot hide the chained-barrel finding"
    );
    assert_eq!(
        found[0].severity,
        Severity::Minor,
        "the library barrel keeps its minor severity"
    );
    assert!(
        found[0].file_wide,
        "whole-file findings keep their marker for partial-analysis filtering"
    );
}

fn fan_out_severity(role: CodeRole, regions: Vec<RoleRegion>) -> Option<Severity> {
    use crate::facts::{Import, ImportKind, ImportScope, Pos};
    let roots: Vec<String> = (0..25).map(|index| format!("dep{index}")).collect();
    let mut facts = oversized_facts("use dep0::item;\n", role, regions);
    facts.imports = roots
        .iter()
        .map(|root| Import {
            pos: Pos { line: 1, byte: 0 },
            module: std::borrow::Cow::Borrowed(root.as_str()),
            name: "item",
            alias: None,
            kind: ImportKind::Named,
            scope: ImportScope::Module,
            in_test: false,
            is_reexport: false,
            external_root: Some(root.as_str()),
        })
        .collect();
    strict_rules()
        .check_file(&facts)
        .into_iter()
        .find(|finding| finding.rule.as_ref() == "complexity/import-fan-out")
        .map(|finding| finding.severity)
}

#[test]
fn import_fan_out_is_graded_by_the_role_of_the_file() {
    let leading_test = vec![RoleRegion {
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: u32::MAX,
        role: CodeRole::Test,
    }];
    let plain = fan_out_severity(CodeRole::Library, Vec::new());
    assert!(plain.is_some(), "25 packages are reported in a library");
    assert_eq!(
        fan_out_severity(CodeRole::Library, leading_test),
        plain,
        "a test region around the first import cannot lower the file total"
    );
    assert_ne!(
        fan_out_severity(CodeRole::Test, Vec::new()),
        plain,
        "a file whose role is test is still graded as test code"
    );
}
