//! Per-file analysis, world facts, and the merge that produces the run's findings.

mod dart;
mod go;
mod logos;
mod objc;
mod swift;
mod world;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::OnceLock;

use rayon::prelude::*;
use sloplint_syntax::{
    Analysis, CustomRules, FileInput, Parsers, ProjectAnalysis, analyze_project_file,
};

use sloplint_core::baseline::Baseline;
use sloplint_core::facts::{ManifestKind, package_scope};
use sloplint_core::finding::{SourceText, line_context, line_starts, site_identity};
use sloplint_core::lang::Lang;
use sloplint_core::rules::{CATALOG, RuleSet};
use sloplint_core::suppress::{self, RulePattern, Suppression};
use sloplint_core::{Config, Finding};

use crate::SourcePin;
use crate::cache::{self, Cache, FileOutput, Loaded};
use crate::discover::Entry;
use crate::error::{RunError, io_error};
use crate::fileio::{Capped, Links, read_capped};
use crate::roles::RoleSets;
use crate::scopes::Scopes;
use crate::store::read_source;

pub(crate) struct Pipeline<'a> {
    pub(crate) rules: &'a RuleSet,
    pub(crate) custom: &'a CustomRules,
    pub(crate) config: &'a Config,
    pub(crate) root: &'a Path,
    pub(crate) roles: &'a RoleSets,
    pub(crate) cache: &'a Loaded,
    pub(crate) manifests: &'a BTreeSet<(ManifestKind, String)>,
    pub(crate) shadowed: &'a HashSet<String>,
    pub(crate) active_rules: OnceLock<ActiveRules>,
}

impl Pipeline<'_> {
    fn active_rules(&self) -> &ActiveRules {
        self.active_rules
            .get_or_init(|| build_active_rules(self.rules, self.config))
    }

    fn is_operand_active(&self, pattern: &RulePattern) -> bool {
        let active = self.active_rules();
        match pattern {
            RulePattern::Exact(id) => active.operand_ids.contains(&**id),
            RulePattern::Family(family) => active.operand_families.contains(&**family),
        }
    }

    fn reports_unused(&self) -> bool {
        self.rules.is_active("meta/unused-suppression")
            && self.rules.selects("meta/unused-suppression")
    }
}

pub(crate) struct ActiveRules {
    /// Operands for the unused-suppression audit. An audit-only selector sees every
    /// enabled rule, because the directive's operand never runs under that filter.
    operand_ids: HashSet<String>,
    operand_families: HashSet<String>,
}

fn build_active_rules(rules: &RuleSet, config: &Config) -> ActiveRules {
    let audit_only = rules.selects("meta/unused-suppression")
        && !CATALOG
            .iter()
            .map(|info| info.id)
            .chain(config.custom_rules.iter().map(|spec| spec.id.as_str()))
            .any(|id| !id.starts_with("meta/") && rules.selects(id));
    let all = CATALOG
        .iter()
        .map(|info| info.id)
        .chain(config.custom_rules.iter().map(|spec| spec.id.as_str()));
    let mut operand_ids = HashSet::with_capacity(CATALOG.len() + config.custom_rules.len());
    let mut operand_families = HashSet::with_capacity(CATALOG.len() + config.custom_rules.len());
    for id in all {
        if !rules.is_active(id) || (!audit_only && !rules.selects(id)) {
            continue;
        }
        for (at, _) in id.match_indices('/') {
            operand_families.insert(id[..at].to_string());
        }
        operand_ids.insert(id.to_string());
    }
    ActiveRules {
        operand_ids,
        operand_families,
    }
}

enum Outcome {
    Skipped(String, &'static str),
    Analyzed(Box<Analyzed>),
}

pub(crate) struct Analyzed {
    rel: String,
    output: FileOutput,
    from_cache: bool,
    source: Option<String>,
}

struct Probe<'a> {
    text: &'a str,
    hash: [u8; 32],
}

pub(crate) type SkippedFile = (String, &'static str);

pub(crate) fn first_timeout(analyzed: &[Analyzed]) -> Option<&str> {
    analyzed
        .iter()
        .find(|file| file.output.timed_out)
        .map(|file| file.rel.as_str())
}

pub(crate) fn run(
    entries: &[Entry],
    pipe: &Pipeline<'_>,
    pool: &rayon::ThreadPool,
) -> Result<(Vec<Analyzed>, Vec<SkippedFile>), RunError> {
    Ok(split_outcomes(analyze_all(entries, pipe, pool)?))
}

fn analyze_all(
    entries: &[Entry],
    pipe: &Pipeline<'_>,
    pool: &rayon::ThreadPool,
) -> Result<Vec<Outcome>, RunError> {
    let results: Vec<Result<Outcome, RunError>> = pool.install(|| {
        entries
            .par_iter()
            .map_init(
                || Parsers::with_ocaml_interfaces(pipe.shadowed),
                |parsers, entry| process(parsers, entry, pipe),
            )
            .collect()
    });
    results.into_iter().collect()
}

fn process(
    parsers: &mut Parsers<'_>,
    entry: &Entry,
    pipe: &Pipeline<'_>,
) -> Result<Outcome, RunError> {
    let skipped = |reason: &'static str| Ok(Outcome::Skipped(entry.rel.clone(), reason));
    let bytes = match read_capped(
        &entry.abs,
        pipe.config.project.max_file_bytes,
        Links::NoFollow,
    ) {
        Err(source)
            if source.kind() == io::ErrorKind::NotFound
                || source.kind() == io::ErrorKind::IsADirectory =>
        {
            return skipped("vanished");
        }
        Err(source) => return Err(io_error(&entry.abs, source)),
        Ok(Capped::Bytes(bytes, _)) => bytes,
        Ok(Capped::TooLarge(_)) => return skipped("oversize"),
        Ok(Capped::NotRegular(_)) => return skipped("non-regular"),
    };
    let Ok(mut owned) = String::from_utf8(bytes) else {
        return skipped("non-utf8");
    };
    if sloplint_syntax::is_generated(owned.as_bytes(), entry.lang) {
        return skipped("generated");
    }
    if owned.starts_with('\u{feff}') {
        owned.drain(..'\u{feff}'.len_utf8());
    }
    // Qt translation files share TypeScript's .ts extension but are XML; a
    // TypeScript parse can only produce noise on them.
    if entry.lang == Lang::TypeScript && owned.trim_start().starts_with("<?xml") {
        return skipped("xml");
    }
    // Several vendored grammars end line-oriented rules (preprocessor
    // directives, comments) in a required `\n`, so a source missing its
    // final newline mis-parses at EOF. Compilers treat the newline as
    // optional; normalize once here (mirrored in `read_source`) so every
    // grammar sees it.
    if !owned.is_empty() && !owned.ends_with('\n') {
        owned.push('\n');
    }
    let hash = analyzed_hash(pipe.shadowed.contains(entry.rel.as_str()), owned.as_str());
    let (mut output, from_cache) = {
        let probe = Probe {
            text: owned.as_str(),
            hash,
        };
        match pipe.cache.take(entry.rel.as_str(), &probe.hash) {
            Some(output) => (output, true),
            None => (analyze_file(parsers, entry, &probe, pipe), false),
        }
    };
    let (package, from_manifest) = package_scope(entry.lang, entry.rel.as_str(), pipe.manifests);
    output.world.package = package;
    output.world.package_from_manifest = from_manifest;
    let source = (pipe.reports_unused() && !output.suppressions.is_empty()).then_some(owned);
    Ok(Outcome::Analyzed(Box::new(Analyzed {
        rel: entry.rel.clone(),
        output,
        from_cache,
        source,
    })))
}

fn analyzed_hash(interface: bool, text: &str) -> [u8; 32] {
    if interface {
        cache::interface_hash(text)
    } else {
        cache::source_hash(text)
    }
}

fn analyze_file(
    parsers: &mut Parsers<'_>,
    entry: &Entry,
    probe: &Probe<'_>,
    pipe: &Pipeline<'_>,
) -> FileOutput {
    let input = FileInput {
        lang: entry.lang,
        path: entry.rel.as_str(),
        source: probe.text,
        role: pipe.roles.role(entry.rel.as_str()),
    };
    let project = analyze_project_file(parsers, &input, pipe.custom);
    file_output(pipe, entry.rel.as_str(), probe, project)
}

fn file_output(
    pipe: &Pipeline<'_>,
    rel: &str,
    probe: &Probe<'_>,
    project: ProjectAnalysis<'_>,
) -> FileOutput {
    let ProjectAnalysis {
        ref analysis,
        mut world,
        swift_scopes,
        implementation,
    } = project;
    world::discard_partial_sites(analysis, &mut world);
    let text = SourceText {
        path: rel,
        source: probe.text,
        line_starts: &analysis.facts.line_starts,
    };
    let (suppressions, mut meta) =
        suppress::parse_suppressions(&text, &analysis.comments, &|id: &str| {
            pipe.rules.is_known(id)
        });
    // A rescued (partial) analysis still carries a parse_error: report it
    // alongside the findings the salvaged parse produced rather than either
    // or.
    let mut findings: Vec<Finding> = match analysis.parse_error {
        // Past the parse budget there is no tree to judge: the file keeps
        // one timeout finding, the same shape as an unparseable file.
        Some(pos) if analysis.timed_out => {
            pipe.rules.parse_timeout(&text, pos).into_iter().collect()
        }
        Some(pos) if !analysis.partial => pipe.rules.parse_error(&text, pos).into_iter().collect(),
        _ => {
            let mut found = rule_findings(pipe, analysis);
            if analysis.partial {
                // On a rescued parse, file-wide aggregates miscount and
                // findings inside excised constructs judge truncated code.
                // meta/ findings describe the linter run itself — e.g.
                // meta/custom-cap warns a custom query hit its limit — so
                // they stay even when their anchor is line 1.
                found.retain(|finding| {
                    finding.rule.starts_with("meta/")
                        || (!finding.file_wide && !analysis.tainted.contains(finding.line))
                });
            }
            if let Some(pos) = analysis.parse_error {
                found.extend(pipe.rules.parse_error(&text, pos));
            }
            found
        }
    };
    pipe.rules.cap_levels(&mut meta);
    meta.retain(|finding| pipe.rules.is_active(&finding.rule));
    findings.append(&mut meta);
    FileOutput {
        hash: probe.hash,
        parsed: analysis.parse_error.is_none(),
        timed_out: analysis.timed_out,
        findings,
        suppressions,
        world,
        swift_scopes,
        implementation,
    }
}

fn rule_findings(pipe: &Pipeline<'_>, analysis: &Analysis<'_>) -> Vec<Finding> {
    let mut found = pipe.rules.check_file(&analysis.facts);
    found.extend(
        pipe.rules
            .custom_findings(&analysis.facts, &analysis.custom_hits),
    );
    found.extend(
        pipe.rules
            .custom_caps(&analysis.facts, &analysis.custom_capped),
    );
    found
}

fn split_outcomes(outcomes: Vec<Outcome>) -> (Vec<Analyzed>, Vec<SkippedFile>) {
    let mut analyzed = Vec::with_capacity(outcomes.len());
    let mut skipped = Vec::new();
    for outcome in outcomes {
        match outcome {
            Outcome::Skipped(rel, reason) => skipped.push((rel, reason)),
            Outcome::Analyzed(file) => analyzed.push(*file),
        }
    }
    (analyzed, skipped)
}

pub(crate) fn count_in_scope(analyzed: &[Analyzed], scopes: &Scopes) -> u32 {
    crate::count(
        analyzed
            .iter()
            .filter(|file| scopes.contains(Path::new(&file.rel)))
            .count(),
    )
}

/// Digest and interface-shadow flag for every analyzed file, captured before
/// merge consumes the outputs. The human renderer re-reads sources after the
/// run; this pin proves the re-read still matches what was analyzed.
pub(crate) fn source_pins(
    pipe: &Pipeline<'_>,
    analyzed: &[Analyzed],
) -> BTreeMap<String, SourcePin> {
    analyzed
        .iter()
        .map(|file| {
            (
                file.rel.clone(),
                SourcePin {
                    hash: file.output.hash,
                    interface: pipe.shadowed.contains(file.rel.as_str()),
                },
            )
        })
        .collect()
}

/// A timed-out analysis reflects host load as much as the source: stored,
/// it would replay the timeout on every later run of the unchanged file,
/// so it stays in this run's report only and the next run parses again.
pub(crate) fn store_if_touched(cache: &Cache, analyzed: &[Analyzed], loaded: &Loaded) {
    let persisted = || analyzed.iter().filter(|file| !file.output.timed_out);
    let touched =
        persisted().count() != loaded.entry_count() || persisted().any(|file| !file.from_cache);
    if touched {
        let view: Vec<(&str, &FileOutput)> = persisted()
            .map(|file| (file.rel.as_str(), &file.output))
            .collect();
        cache.store(&view, loaded);
    }
}

pub(crate) fn merge<'a>(
    pipe: &Pipeline<'_>,
    mut analyzed: Vec<Analyzed>,
    pool: &rayon::ThreadPool,
    unexamined: impl Iterator<Item = &'a Path>,
) -> Result<Vec<Finding>, RunError> {
    if pipe.rules.is_active("slop/barrel-file") {
        dart::resolve_exports(pipe, &mut analyzed);
        swift::resolve_exports(pipe, &mut analyzed);
    }
    if pipe.rules.is_active("slop/single-impl-abstraction") {
        world::discard_incomplete_abstractions(pipe, &mut analyzed, unexamined);
        go::resolve_assertions(&mut analyzed);
        objc::resolve_protocols(&mut analyzed);
        swift::resolve_protocols(&mut analyzed);
        logos::resolve_properties(&mut analyzed);
    }
    let mut site = pool.install(|| world::findings(pipe, &analyzed));
    resolve_site_context(pipe, &analyzed, &mut site);
    let mut orphans = Vec::new();
    for finding in site {
        match analyzed.binary_search_by(|file| file.rel.as_str().cmp(&*finding.path)) {
            Ok(index) => {
                let output = &mut analyzed[index].output;
                if output.parsed || !finding.file_wide {
                    output.findings.push(finding);
                }
            }
            Err(_) => orphans.push(finding),
        }
    }
    let orphans = fingerprinted(orphans);
    let capacity: usize = analyzed
        .iter()
        .map(|file| file.output.findings.len() + file.output.suppressions.len())
        .sum::<usize>()
        + orphans.len();
    let finalized: Vec<Result<Vec<Finding>, RunError>> = pool.install(|| {
        analyzed
            .into_par_iter()
            .map(|file| finalize(pipe, file))
            .collect()
    });
    let mut all = Vec::with_capacity(capacity);
    for findings in finalized {
        all.extend(findings?);
    }
    all.extend(orphans);
    all.retain(|finding| pipe.rules.finding_selected(finding));
    pool.install(|| all.par_sort_by(report_order));
    Ok(all)
}

fn resolve_site_context(pipe: &Pipeline<'_>, analyzed: &[Analyzed], findings: &mut [Finding]) {
    findings.sort_by(|a, b| a.path.cmp(&b.path));
    let mut start = 0;
    while start < findings.len() {
        let end = start
            + findings[start..].partition_point(|finding| finding.path == findings[start].path);
        resolve_group_context(pipe, analyzed, &mut findings[start..end]);
        start = end;
    }
}

fn resolve_group_context(pipe: &Pipeline<'_>, analyzed: &[Analyzed], group: &mut [Finding]) {
    if !group.iter().any(|finding| finding.context_pending) {
        return;
    }
    let Ok(index) = analyzed.binary_search_by(|file| file.rel.as_str().cmp(&*group[0].path)) else {
        return;
    };
    let file = &analyzed[index];
    fill_site_context(
        pipe.root,
        pipe.config.project.max_file_bytes,
        pipe.shadowed.contains(&*group[0].path),
        file.output.hash,
        group,
    );
}

fn fill_site_context(
    root: &Path,
    max_bytes: u64,
    interface: bool,
    analyzed: [u8; 32],
    group: &mut [Finding],
) {
    let path = &*group[0].path;
    let Ok(text) = read_source(&root.join(path), max_bytes) else {
        return;
    };
    if analyzed_hash(interface, &text) != analyzed {
        return;
    }
    let starts = line_starts(&text);
    let mut identities: HashMap<u32, Box<str>> = HashMap::new();
    for finding in group.iter_mut().filter(|finding| finding.context_pending) {
        finding.context = line_context(&starts, &text, finding.line);
        if let Some(identity) = identities.get(&finding.line) {
            finding.identity = identity.clone();
        } else {
            let identity = site_identity(&starts, &text, finding.line, &finding.context);
            identities.insert(finding.line, identity.clone());
            finding.identity = identity;
        }
        finding.context_pending = false;
    }
}

fn report_order(a: &Finding, b: &Finding) -> std::cmp::Ordering {
    (&a.path, a.line, a.column, &a.rule, &a.message)
        .cmp(&(&b.path, b.line, b.column, &b.rule, &b.message))
}

fn fingerprinted(mut findings: Vec<Finding>) -> Vec<Finding> {
    findings.sort_by(report_order);
    Baseline::assign_fingerprints(&mut findings);
    findings
}

fn finalize(pipe: &Pipeline<'_>, file: Analyzed) -> Result<Vec<Finding>, RunError> {
    let FileOutput {
        mut findings,
        mut suppressions,
        parsed,
        ..
    } = file.output;
    suppress::apply(&mut findings, &mut suppressions);
    if parsed && pipe.reports_unused() {
        findings.extend(unused_findings(
            pipe,
            &file.rel,
            &suppressions,
            file.source.as_deref(),
        )?);
    }
    Ok(fingerprinted(findings))
}

fn unused_findings(
    pipe: &Pipeline<'_>,
    rel: &str,
    suppressions: &[Suppression],
    source: Option<&str>,
) -> Result<Vec<Finding>, RunError> {
    let candidates: Vec<(&Suppression, Vec<&RulePattern>)> = suppressions
        .iter()
        .filter_map(|suppression| {
            let unused_active: Vec<&RulePattern> = suppression
                .rules
                .iter()
                .zip(&suppression.used)
                .filter(|(pattern, used)| !**used && pipe.is_operand_active(pattern))
                .map(|(pattern, _)| pattern)
                .collect();
            (!unused_active.is_empty()).then_some((suppression, unused_active))
        })
        .collect();
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let fallback;
    let text = match source {
        Some(text) => text,
        None => {
            fallback = read_source(&pipe.root.join(rel), pipe.config.project.max_file_bytes)?;
            &fallback
        }
    };
    let file = SourceText {
        path: rel,
        source: text,
        line_starts: &line_starts(text),
    };
    Ok(candidates
        .into_iter()
        .filter_map(|(suppression, unused_patterns)| {
            let patterns = describe(&unused_patterns);
            pipe.rules
                .unused_suppression(&file, suppression.start_line, &patterns)
        })
        .collect())
}

fn describe(patterns: &[&RulePattern]) -> String {
    patterns
        .iter()
        .map(|pattern| match pattern {
            RulePattern::Exact(id) => id.to_string(),
            RulePattern::Family(family) => format!("{family}/*"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::fill_site_context;
    use sloplint_core::Severity;
    use sloplint_core::finding::Finding;

    const SOURCE: &str = "pub fn render() {}\n";

    fn site_finding() -> Finding {
        Finding::at_site(
            "sample.rs",
            &sloplint_core::facts::NamedSite {
                name: "render".into(),
                line: 1,
                column: 8,
            },
            "grep/homonym-definitions",
            Severity::Minor,
            "message".to_string(),
            "fix".to_string(),
        )
    }

    fn root_for(body: Option<&str>) -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let root =
            std::fs::canonicalize(tmp.path()).unwrap_or_else(|e| panic!("canonicalize: {e}"));
        if let Some(body) = body {
            std::fs::write(root.join("sample.rs"), body).unwrap_or_else(|e| panic!("write: {e}"));
        }
        (tmp, root)
    }

    #[test]
    fn site_context_fills_from_a_source_that_still_hashes_the_same() {
        let (_tmp, root) = root_for(Some(SOURCE));
        let mut group = vec![site_finding()];
        fill_site_context(
            &root,
            u64::MAX,
            false,
            crate::cache::source_hash(SOURCE),
            &mut group,
        );
        assert_eq!(group[0].context.as_ref(), "pub fn render() {}");
        assert!(
            !group[0].context_pending,
            "a filled site finding must clear its pending flag"
        );
    }

    #[test]
    fn a_pending_site_on_a_clipped_line_receives_its_full_line_identity() {
        use sloplint_core::baseline::Baseline;

        let zeros = "0".repeat(170);
        let handle = format!("/*{zeros}*/ pub fn handle() {{}}\n");
        let process = format!("/*{zeros}*/ pub fn process() {{}}\n");
        let fingerprints = |body: &str| {
            let (_tmp, root) = root_for(Some(body));
            let mut group = vec![site_finding()];
            group[0].path = "sample.rs".into();
            fill_site_context(
                &root,
                u64::MAX,
                false,
                crate::cache::source_hash(body),
                &mut group,
            );
            assert!(
                !group[0].identity.is_empty(),
                "a clipped site must carry an identity: {group:?}"
            );
            Baseline::assign_fingerprints(&mut group);
            group[0].fingerprint.to_string()
        };
        assert_ne!(
            fingerprints(&handle),
            fingerprints(&process),
            "a rename past the preview must change a site finding's fingerprint"
        );
    }

    #[test]
    fn site_context_stays_empty_when_the_source_no_longer_hashes_the_same() {
        let (_tmp, root) = root_for(Some("pub fn renamed() {}\n"));
        let mut group = vec![site_finding()];
        fill_site_context(
            &root,
            u64::MAX,
            false,
            crate::cache::source_hash(SOURCE),
            &mut group,
        );
        assert_eq!(group[0].context.as_ref(), "");
    }

    #[test]
    fn site_context_stays_empty_when_the_source_cannot_be_read() {
        let (_tmp, root) = root_for(None);
        let mut group = vec![site_finding()];
        fill_site_context(
            &root,
            u64::MAX,
            false,
            crate::cache::source_hash(SOURCE),
            &mut group,
        );
        assert_eq!(group[0].context.as_ref(), "");
    }

    #[test]
    fn site_context_stays_empty_when_the_read_is_bounded_away() {
        let (_tmp, root) = root_for(Some(SOURCE));
        let mut group = vec![site_finding()];
        fill_site_context(
            &root,
            4,
            false,
            crate::cache::source_hash(SOURCE),
            &mut group,
        );
        assert_eq!(group[0].context.as_ref(), "");
    }
}

#[cfg(test)]
mod timeout_tests;
