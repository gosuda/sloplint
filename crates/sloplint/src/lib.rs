pub mod cli;
pub mod init;
pub mod rules_cmd;

mod cache;
mod discover;
mod error;
mod fileio;
mod globs;
mod pipeline;
mod project;
mod roles;
mod scopes;
pub mod settings;
mod skips;
mod store;
mod terminal;
pub mod update;
pub use error::RunError;
pub use store::read_source;
pub use terminal::{TerminalText, escape_path, next_control, unescape_path};

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::Serialize;
use sloplint_core::baseline::{Baseline, SkippedEntry};
use sloplint_core::finding::{Confidence, Severity};
use sloplint_core::rules::{RuleFilter, RuleSet};
use sloplint_core::text::normalize_rel_path;
use sloplint_core::{FailOn, Finding, Mode, Strictness};
use sloplint_syntax::{CustomRules, shadowed_sources};

use cache::Loaded;
use error::io_error;
use pipeline::Pipeline;
use project::Overrides;
use roles::RoleSets;
use scopes::{Scopes, scopes};
use store::{load_baseline, record_baseline};
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// Working directory used to resolve relative root, config, and input paths.
    pub cwd: PathBuf,
    pub root: Option<PathBuf>,
    pub config: Option<PathBuf>,
    /// Paths whose findings are reported; a baseline write (`write_baseline`) records the whole root regardless of paths, which are still validated.
    pub paths: Vec<PathBuf>,
    pub strictness: Option<Strictness>,
    pub mode: Option<Mode>,
    pub fail_on: Option<FailOn>,
    pub min_confidence: Option<Confidence>,
    pub fail_on_skipped: bool,
    pub rule_filter: RuleFilter,
    pub cache_root: Option<PathBuf>,
    /// The cache lives under the per-user cache home, never the checkout: a repository can ship a forged cache.
    pub use_cache: bool,
    pub jobs: usize,
    pub write_baseline: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub strictness: Strictness,
    pub files: u32,
    pub findings: u32,
    pub blocker: u32,
    pub critical: u32,
    pub major: u32,
    pub minor: u32,
    pub info: u32,
    pub baselined: u32,
    pub stale: u32,
    pub skipped: u32,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub rules_fired: BTreeMap<String, String>,
    pub summary: Summary,
    pub skipped_gate: Vec<SkippedEntry>,
}

#[derive(Debug, Clone)]
pub struct Execution {
    pub report: Report,
    pub root: PathBuf,
    pub baseline_written: Option<String>,
    pub failed: bool,
    pub max_file_bytes: u64,
    pool: Arc<rayon::ThreadPool>,
}

impl Execution {
    pub fn install<R: Send>(&self, op: impl FnOnce() -> R + Send) -> R {
        self.pool.install(op)
    }
}

pub fn run(opts: &RunOptions) -> Result<Report, RunError> {
    execute(opts).map(|execution| execution.report)
}

pub fn implicit_scope(
    cwd: &Path,
    root: Option<&Path>,
    config: Option<&Path>,
) -> Result<Vec<PathBuf>, RunError> {
    let root = project::locate(cwd, root, config)?.root;
    let here = fs::canonicalize(cwd).map_err(|source| io_error(cwd, source))?;
    Ok(if here != root && here.starts_with(&root) {
        vec![cwd.to_path_buf()]
    } else {
        Vec::new()
    })
}

pub fn execute(opts: &RunOptions) -> Result<Execution, RunError> {
    let location = project::locate(&opts.cwd, opts.root.as_deref(), opts.config.as_deref())?;
    let root = location.root.clone();
    let loaded = project::load(
        &location,
        Overrides {
            strictness: opts.strictness,
            mode: opts.mode,
            fail_on: opts.fail_on,
            min_confidence: opts.min_confidence,
        },
    )?;
    let config = loaded.config;
    let rules = RuleSet::new(&config, &opts.rule_filter)?;
    let custom = CustomRules::compile(&config.custom_rules)?;
    let scopes = scopes(&root, &opts.cwd, &opts.paths)?;
    let scopes = if opts.write_baseline {
        Scopes::default()
    } else {
        scopes
    };
    let workers = jobs(opts.jobs);
    let pool = Arc::new(
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .map_err(|error| io_error(&root, io::Error::other(error)))?,
    );
    let destination = normalize_rel_path(Path::new(&config.project.baseline));
    if opts.write_baseline {
        let resolved = project::resolve_within_root(&root, &config.project.baseline)?;
        let resolved_rel = resolved
            .strip_prefix(&root)
            .ok()
            .and_then(normalize_rel_path);
        let configured = destination.as_deref();
        let resolved_name = resolved_rel.as_deref();
        for rel in [configured]
            .into_iter()
            .chain((resolved_name != configured).then_some(resolved_name))
            .flatten()
        {
            if let Some(role) = discover::destination_role(&config, rel)? {
                return Err(RunError::BaselineIsInput {
                    path: resolved,
                    role,
                });
            }
        }
    }
    let discovery = discover::discover(&root, &config, workers, destination.as_deref())?;
    let cache = if opts.use_cache {
        cache::open(
            opts.cache_root.clone(),
            &root,
            &config,
            &loaded.custom_sources,
        )
    } else {
        None
    };
    let loaded = cache
        .as_ref()
        .map_or_else(Loaded::empty, |cache| pool.install(|| cache.load()));
    let roles = RoleSets::from_config(&config)?;
    let shadowed: HashSet<String> =
        shadowed_sources(discovery.entries.iter().map(|entry| entry.rel.as_str()));
    let pipe = Pipeline {
        rules: &rules,
        custom: &custom,
        config: &config,
        root: &root,
        roles: &roles,
        cache: &loaded,
        manifests: &discovery.manifests,
        shadowed: &shadowed,
        active_rules: OnceLock::new(),
    };
    let (analyzed, pipe_skipped) = pipeline::run(&discovery.entries, &pipe, &pool)?;
    if opts.write_baseline
        && let Some(path) = pipeline::first_timeout(&analyzed)
    {
        return Err(RunError::BaselineIncomplete {
            path: PathBuf::from(path),
            reason: "timed out while parsing",
        });
    }
    let files = pipeline::count_in_scope(&analyzed, &scopes);
    if let Some(cache) = &cache {
        pool.install(|| pipeline::store_if_touched(cache, &analyzed, &loaded));
    }
    let unexamined = pipe_skipped
        .iter()
        .filter(|(_, reason)| *reason != "xml")
        .map(|(rel, _)| Path::new(rel))
        .chain(
            discovery
                .skipped
                .iter()
                .filter(|(_, reason)| *reason != "data")
                .map(|(rel, _)| rel.as_path()),
        );
    let mut all = pipeline::merge(&pipe, analyzed, &pool, unexamined)?;
    let skipped_entries = skips::collect(pipe_skipped, &discovery.skipped, &scopes);
    let skipped = count(skipped_entries.len());
    all.retain(|finding| scopes.contains(Path::new(&*finding.path)));
    if opts.write_baseline
        && let Some(path) = first_pending(&all)
    {
        return Err(RunError::BaselineIncomplete {
            path: PathBuf::from(path),
            reason: "changed while its context was being resolved",
        });
    }
    let (mut reported, baselined, stale, baseline) = if opts.write_baseline {
        (all, 0, 0, Baseline::empty())
    } else {
        apply_gate(&pipe, &scopes, all)?
    };
    let baseline_written = if opts.write_baseline {
        let path = project::resolve_within_root(&root, &config.project.baseline)?;
        record_baseline(&path, &reported, &skipped_entries)?;
        Some(config.project.baseline.clone())
    } else {
        None
    };
    if !opts.write_baseline {
        pipe.rules.collapse_overlapping_depth(&mut reported);
    }
    let rung = |severity: Severity| {
        count(
            reported
                .iter()
                .filter(|finding| finding.severity == severity)
                .count(),
        )
    };
    let mut rules_fired: BTreeMap<String, String> = BTreeMap::new();
    for finding in &reported {
        if !rules_fired.contains_key(&*finding.rule) {
            let why = rules.why(&finding.rule).unwrap_or_default();
            rules_fired.insert(finding.rule.to_string(), why.to_string());
        }
    }
    let minimum = config.project.min_confidence;
    let gate_on = !opts.write_baseline && (config.project.fail_on_skipped || opts.fail_on_skipped);
    let skipped_gate: Vec<SkippedEntry> = if !gate_on {
        Vec::new()
    } else if pipe.config.project.mode != Mode::Ratchet {
        skipped_entries.clone()
    } else {
        baseline.newly_skipped(&skipped_entries)
    };
    let failed = !opts.write_baseline
        && (reported.iter().any(|finding| {
            config.project.fail_on.fails(finding.severity) && finding.confidence >= minimum
        }) || !skipped_gate.is_empty());
    let summary = Summary {
        strictness: config.project.strictness,
        files,
        findings: count(reported.len()),
        blocker: rung(Severity::Blocker),
        critical: rung(Severity::Critical),
        major: rung(Severity::Major),
        minor: rung(Severity::Minor),
        info: rung(Severity::Info),
        baselined,
        stale,
        skipped,
    };
    Ok(Execution {
        report: Report {
            findings: reported,
            rules_fired,
            summary,
            skipped_gate,
        },
        root,
        baseline_written,
        failed,
        max_file_bytes: config.project.max_file_bytes,
        pool,
    })
}

fn apply_gate(
    pipe: &Pipeline<'_>,
    scopes: &Scopes,
    all: Vec<Finding>,
) -> Result<(Vec<Finding>, u32, u32, Baseline), RunError> {
    if pipe.config.project.mode != Mode::Ratchet {
        return Ok((all, 0, 0, Baseline::empty()));
    }
    let mut baseline = load_baseline(pipe.root, &pipe.config.project.baseline)?;
    baseline.entries.retain(|entry| {
        pipe.rules.selects(&entry.rule)
            || entry
                .owner
                .as_deref()
                .is_some_and(|owner| pipe.rules.selects(owner))
    });
    let (kept, baselined, stale) =
        baseline.filter(all, &|path: &str| scopes.contains(Path::new(path)));
    Ok((kept, baselined, stale, baseline))
}

const MAX_JOBS: usize = 512;

fn jobs(requested: usize) -> usize {
    if requested == 0 {
        std::thread::available_parallelism()
            .map_or(1, NonZeroUsize::get)
            .min(MAX_JOBS)
    } else {
        requested.min(MAX_JOBS)
    }
}

fn first_pending(findings: &[Finding]) -> Option<&str> {
    findings
        .iter()
        .find(|finding| finding.context_pending)
        .map(|finding| &*finding.path)
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::{MAX_JOBS, first_pending, jobs};
    use sloplint_core::finding::{Confidence, Finding, Severity};

    fn finding(path: &str, context_pending: bool) -> Finding {
        Finding {
            rule: "grep/generic-name".into(),
            owner: None,
            severity: Severity::Minor,
            confidence: Confidence::High,
            path: path.into(),
            line: 1,
            column: 1,
            message: String::new(),
            fix: String::new(),
            context: "pub fn handle() {}".into(),
            fingerprint: "f".into(),
            context_pending,
            file_wide: false,
        }
    }

    #[test]
    fn a_settled_finding_does_not_block_a_baseline() {
        assert_eq!(first_pending(&[finding("a.rs", false)]), None);
    }

    #[test]
    fn a_finding_whose_context_stayed_pending_blocks_the_baseline() {
        let findings = [finding("a.rs", false), finding("b.rs", true)];
        assert_eq!(first_pending(&findings), Some("b.rs"));
    }

    #[test]
    fn absurd_job_requests_clamp_to_the_documented_ceiling() {
        assert_eq!(
            jobs(usize::MAX),
            MAX_JOBS,
            "a library request above the ceiling must clamp instead of asking rayon for that many threads"
        );
        assert_eq!(
            jobs(7),
            7,
            "an in-range request must pass through unchanged"
        );
    }
}
