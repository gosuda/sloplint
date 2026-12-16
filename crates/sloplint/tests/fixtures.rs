//! Per-rule fixture runner: every `tests/fixtures/<family>/<fixture>/` directory
//! is a mini project root whose `expected.txt` lists the findings the rule
//! must produce under the strict profile.
//!
//! A fixture is named `<rule>[-near-miss][__<language>]` inside its family
//! directory. An empty `expected.txt` is a valid negative case only when the
//! run proves the sources were analyzed, so each fixture also has to show that
//! its rule id exists, that every recognized source file in the directory was
//! analyzed or explicitly skipped for the expected reason, and that no parse error hid the rule. The directory name must
//! also match what `expected.txt` proves: a positive fixture expects a finding of its own rule
//! and a near-miss never does, so a fixture that only proves silence cannot sit in a positive
//! directory.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::DirEntry;
use std::path::{Path, PathBuf};

use sloplint::{RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::finding::Severity;
use sloplint_core::lang::{ALL_LANGS, Lang};
use sloplint_core::rules::{CATALOG, RuleFilter};
use sloplint_core::suppress::RulePattern;
use sloplint_core::text::normalize_rel_path;

type Key = (String, u32, String, String);
type Findings = BTreeMap<Key, usize>;

const PARSE_ERROR: &str = "meta/parse-error";
const UNUSED_SUPPRESSION: &str = "meta/unused-suppression";
const NEAR_MISS: &str = "-near-miss";
const METADATA: [&str; 2] = ["expected.txt", "sloplint.toml"];

/// The fixture tree root inside the crate.
fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn source_language(dir: &Path, path: &str) -> Lang {
    use sloplint_core::role::CodeRole;
    use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze};
    let lang = Lang::from_path(path).expect("recognized fixture extension");
    if lang.parse_fallbacks(path).is_empty() {
        return lang;
    }
    let source = std::fs::read_to_string(dir.join(path)).expect("read ambiguous fixture source");
    let input = FileInput {
        lang,
        path,
        source: &source,
        role: CodeRole::Library,
    };
    let rules = CustomRules::compile(&[]).expect("empty rule set");
    analyze(&mut Parsers::new(), &input, &rules).facts.lang
}

/// One fixture directory with everything its name and contents promise.
struct Fixture {
    /// `<family>/<directory>` with `/` separators, for messages.
    name: String,
    dir: PathBuf,
    /// The rule id the directory name selects.
    rule: String,
    near_miss: bool,
    language: Option<Lang>,
    /// Recognized source files, relative to `dir` with `/` separators.
    sources: BTreeMap<String, Lang>,
    skips: BTreeMap<String, String>,
}

/// Directory entries in name order; an unreadable directory or entry fails the run.
fn entries(dir: &Path) -> Vec<DirEntry> {
    let mut found: Vec<DirEntry> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap_or_else(|e| panic!("{}: {e}", dir.display())))
        .collect();
    found.sort_by_key(DirEntry::file_name);
    found
}

/// The directories inside `dir`; anything else there would be silently ignored, so it fails.
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    entries(dir)
        .into_iter()
        .map(|entry| {
            let path = entry.path();
            let kind = entry
                .file_type()
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(
                kind.is_dir(),
                "{}: only fixture directories belong here",
                path.display()
            );
            path
        })
        .collect()
}

/// Every recognized source file under `dir`; any other file would never be analyzed, so it fails.
fn collect_sources(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
    for entry in entries(dir) {
        let path = entry.path();
        let kind = entry
            .file_type()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if kind.is_dir() {
            collect_sources(root, &path, out);
            continue;
        }
        assert!(kind.is_file(), "{}: not a regular file", path.display());
        let Some(rel) = path.strip_prefix(root).ok().and_then(normalize_rel_path) else {
            panic!("{}: not a UTF-8 path under the fixture", path.display());
        };
        if dir == root && METADATA.contains(&rel.as_str()) {
            continue;
        }
        assert!(
            Lang::from_path(&rel).is_some(),
            "{}: `{rel}` is neither fixture metadata nor a recognized source file",
            root.display()
        );
        out.insert(rel);
    }
}

impl Fixture {
    fn load(family: &Path, dir: PathBuf) -> Fixture {
        let leaf = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_else(|| panic!("{}: not a UTF-8 name", dir.display()))
            .to_string();
        let family_name = family
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_else(|| panic!("{}: not a UTF-8 name", family.display()));
        let name = format!("{family_name}/{leaf}");
        assert!(
            dir.join("expected.txt").is_file(),
            "{name}: no expected.txt, so its sources would never run"
        );
        let (stem, language) = match leaf.split_once("__") {
            Some((stem, language)) => (stem, Some(language)),
            None => (leaf.as_str(), None),
        };
        let (rule_name, near_miss) = match stem.strip_suffix(NEAR_MISS) {
            Some(rule_name) => (rule_name, true),
            None => (stem, false),
        };
        let rule = format!("{family_name}/{rule_name}");
        assert!(
            CATALOG.iter().any(|info| info.id == rule),
            "{name}: `{rule}` is not a catalog rule"
        );
        let mut sources = BTreeSet::new();
        collect_sources(&dir, &dir, &mut sources);
        assert!(!sources.is_empty(), "{name}: no source file to analyze");
        let mut skips = BTreeMap::new();
        let expectations = std::fs::read_to_string(dir.join("expected.txt"))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        for line in expectations
            .lines()
            .filter_map(|line| line.strip_prefix("# skip "))
        {
            let (reason, path) = line
                .split_once(' ')
                .expect("expected # skip <reason> <path>");
            assert!(
                sources.remove(path),
                "{name}: unknown or repeated skip {path}"
            );
            skips.insert(path.to_owned(), reason.to_owned());
        }
        assert!(!sources.is_empty(), "{name}: no live control or witness");
        let sources: BTreeMap<_, _> = sources
            .into_iter()
            .map(|path| {
                let lang = source_language(&dir, &path);
                (path, lang)
            })
            .collect();
        let language = language.map(|suffix| {
            sources
                .values()
                .copied()
                .find(|lang| format!("{lang:?}").eq_ignore_ascii_case(suffix))
                .unwrap_or_else(|| panic!("{name}: no source for suffix {suffix}"))
        });
        Fixture {
            name,
            dir,
            rule,
            near_miss,
            language,
            sources,
            skips,
        }
    }
}

/// Every fixture under the tree; an unreadable or malformed tree fails instead of shrinking the corpus.
fn fixtures() -> Vec<Fixture> {
    subdirs(&fixtures_root())
        .into_iter()
        .flat_map(|family| {
            subdirs(&family)
                .into_iter()
                .map(move |dir| Fixture::load(&family, dir))
        })
        .collect()
}

/// `(path, line, severity, rule)` tuples parsed from an `expected.txt`.
fn expected(dir: &Path) -> Findings {
    let text = std::fs::read_to_string(dir.join("expected.txt"))
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut set = Findings::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (loc, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("{}:{}: missing space", dir.display(), i + 1));
        let (sev, rule) = rest
            .split_once(' ')
            .unwrap_or_else(|| panic!("{}:{}: missing rule", dir.display(), i + 1));
        let (path, lno) = loc
            .rsplit_once(':')
            .unwrap_or_else(|| panic!("{}:{}: missing line", dir.display(), i + 1));
        let lno: u32 = lno
            .parse()
            .unwrap_or_else(|e| panic!("{}:{}: {e}", dir.display(), i + 1));
        assert!(
            matches!(sev, "info" | "minor" | "major" | "critical" | "blocker"),
            "{}:{}: bad severity {sev}, expected a ladder rung",
            dir.display(),
            i + 1
        );
        *set.entry((path.to_string(), lno, sev.to_string(), rule.to_string()))
            .or_default() += 1;
    }
    set
}

/// Runs the fixture's rule, plus `meta/parse-error`, under `strict`.
///
/// The parse-error rule rides along so a syntax error cannot silently switch every other rule
/// off for its file: it then shows up as an unexpected finding unless `expected.txt` lists it.
fn run_fixture(fixture: &Fixture) -> sloplint::Report {
    let mut selectors = vec![fixture.rule.as_str()];
    if fixture.rule != PARSE_ERROR {
        selectors.push(PARSE_ERROR);
    }
    if fixture.rule == UNUSED_SUPPRESSION {
        selectors.push("grep/generic-name");
    }
    let patterns = selectors
        .into_iter()
        .map(|selector| RulePattern::parse(selector).unwrap_or_else(|e| panic!("{selector}: {e}")))
        .collect();
    run(&RunOptions {
        cwd: fixture.dir.clone(),
        root: Some(fixture.dir.clone()),
        strictness: Some(Strictness::Strict),
        mode: Some(Mode::Threshold),
        rule_filter: RuleFilter(patterns),
        use_cache: false,
        fail_on_skipped: true,
        jobs: 1,
        ..RunOptions::default()
    })
    .unwrap_or_else(|e| panic!("{}: {e}", fixture.name))
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "info",
        Severity::Minor => "minor",
        Severity::Major => "major",
        Severity::Critical => "critical",
        Severity::Blocker => "blocker",
    }
}

fn diff(a: &Findings, b: &Findings) -> Vec<String> {
    a.iter()
        .filter_map(|(key @ (path, line, severity, rule), count)| {
            let extra = count.saturating_sub(b.get(key).copied().unwrap_or_default());
            (extra != 0).then(|| format!("{extra} x {path}:{line} {severity} {rule}"))
        })
        .collect()
}

/// A positive fixture must expect a finding of its own rule and a near-miss must not: the
/// directory name is only a promise until `expected.txt` agrees with it.
fn kind_problem(fixture: &Fixture, want: &Findings) -> Option<String> {
    let lists_own_rule = want.keys().any(|(path, _, _, rule)| {
        *rule == fixture.rule
            && (fixture.near_miss
                || fixture
                    .language
                    .is_none_or(|lang| fixture.sources.get(path) == Some(&lang)))
    });
    match (fixture.near_miss, lists_own_rule) {
        (false, false) => Some(format!(
            "positive fixture lists no `{}` finding in expected.txt; a fixture that only proves silence belongs in a near-miss directory",
            fixture.rule
        )),
        (true, true) => Some(format!(
            "near-miss fixture lists a `{}` finding in expected.txt; a fixture that proves the rule fires belongs in a positive directory",
            fixture.rule
        )),
        _ => None,
    }
}

fn problems(fixture: &Fixture) -> Vec<String> {
    let report = run_fixture(fixture);
    let want = expected(&fixture.dir);
    let mut got = Findings::new();
    for finding in &report.findings {
        let key = (
            finding.path.to_string(),
            finding.line,
            severity_name(finding.severity).to_owned(),
            finding.rule.to_string(),
        );
        *got.entry(key).or_default() += 1;
    }
    let mut found: Vec<String> = diff(&want, &got)
        .into_iter()
        .map(|line| format!("missing   {line}"))
        .collect();
    found.extend(
        diff(&got, &want)
            .into_iter()
            .map(|line| format!("unexpected {line}")),
    );
    found.extend(kind_problem(fixture, &want));
    if fixture.rule != PARSE_ERROR
        && report
            .findings
            .iter()
            .any(|f| f.rule.as_ref() == PARSE_ERROR)
    {
        found.push("parse error in a rule fixture".to_owned());
    }
    let summary = &report.summary;
    if usize::try_from(summary.files).ok() != Some(fixture.sources.len()) {
        found.push(format!(
            "analyzed {} file(s), expected {:?}",
            summary.files, fixture.sources
        ));
    }
    if usize::try_from(summary.findings).ok() != Some(report.findings.len()) {
        found.push(format!(
            "reported {} findings, emitted {}",
            summary.findings,
            report.findings.len()
        ));
    }
    let skips_match = usize::try_from(summary.skipped).ok() == Some(fixture.skips.len())
        && report
            .skipped_gate
            .iter()
            .map(|skip| (skip.path.as_ref(), skip.reason.as_ref()))
            .eq(fixture
                .skips
                .iter()
                .map(|(path, reason)| (path.as_str(), reason.as_str())));
    if !skips_match {
        found.push(format!(
            "skipped {:?}, expected {:?}",
            report.skipped_gate, fixture.skips
        ));
    }
    found
}

fn fixture_failures(cases: &[Fixture]) -> Vec<String> {
    cases
        .iter()
        .filter_map(|fixture| {
            let found = problems(fixture);
            (!found.is_empty()).then(|| format!("{}:\n  {}", fixture.name, found.join("\n  ")))
        })
        .collect()
}

#[test]
fn fixtures_match_expected() {
    let fixtures = fixtures();
    assert!(!fixtures.is_empty(), "no fixture directory was found");
    let failures: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = fixtures
            .chunks(fixtures.len().div_ceil(8))
            .map(|cases| scope.spawn(move || fixture_failures(cases)))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("fixture worker failed"))
            .collect()
    });
    assert!(
        failures.is_empty(),
        "{} fixture(s) failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn every_catalog_rule_has_positive_and_near_miss_fixtures() {
    let fixtures = fixtures();
    let mut gaps = Vec::new();
    for info in CATALOG {
        let of_rule = || fixtures.iter().filter(|fixture| fixture.rule == info.id);
        if !of_rule().any(|fixture| !fixture.near_miss) {
            gaps.push(format!("{}: no positive fixture", info.id));
        }
        if !of_rule().any(|fixture| fixture.near_miss) {
            gaps.push(format!("{}: no near-miss fixture", info.id));
        }
    }
    assert!(
        gaps.is_empty(),
        "fixture corpus does not cover the catalog:\n{}",
        gaps.join("\n")
    );
}

#[test]
fn positive_cases_have_a_control_in_the_same_language() {
    let fixtures = fixtures();
    let mut controls = BTreeSet::new();
    for case in fixtures.iter().filter(|case| case.near_miss) {
        let mut languages = case.sources.values().copied();
        let first = languages.next().expect("fixture has a live source");
        if let Some(named) = case.language {
            controls.insert((case.rule.as_str(), named));
        } else if languages.all(|lang| lang == first) {
            controls.insert((case.rule.as_str(), first));
        }
    }
    let mut witnesses = BTreeSet::new();
    for case in fixtures.iter().filter(|case| !case.near_miss) {
        for (path, _, _, rule) in expected(&case.dir).into_keys() {
            if rule == case.rule
                && let Some(lang) = case.sources.get(&path).copied()
                && case.language.is_none_or(|named| named == lang)
            {
                witnesses.insert((case.rule.as_str(), lang));
            }
        }
    }
    let gaps: Vec<_> = witnesses.difference(&controls).collect();
    assert!(gaps.is_empty(), "missing language controls: {gaps:?}");

    for &lang in ALL_LANGS {
        for &rule in required_witnesses(lang) {
            assert!(
                witnesses.contains(&(rule, lang)),
                "{rule} has no positive witness for {lang:?}"
            );
        }
    }
}

fn required_witnesses(lang: Lang) -> &'static [&'static str] {
    use Lang::{
        Alloy, Bash, C, CSharp, Cpp, Dafny, Dart, Go, Java, JavaScript, Kotlin, Lean, Logos, Nim,
        ObjC, Ocaml, OcamlInterface, Odin, Php, PowerShell, Python, Quint, R, Racket, Ruby, Rust,
        Scala, Starlark, Swift, Tlaplus, Tsx, TypeScript, Zig,
    };
    const ELSE: &str = "slop/redundant-else";
    const SLEEP: &str = "agent/no-sleep-in-tests";
    match lang {
        Bash | C | CSharp | Cpp | Dart | Go | Java | JavaScript | Kotlin | Lean | Logos | Nim
        | ObjC | Ocaml | Odin | Php | PowerShell | Python | R | Racket | Ruby | Rust | Scala
        | Swift | Tsx | TypeScript | Zig => &[ELSE, SLEEP],
        Dafny | OcamlInterface | Starlark | Tlaplus => &[ELSE],
        Alloy | Quint => &[],
    }
}
