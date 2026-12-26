use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use sloplint_core::finding::{Confidence, FailOn};
use sloplint_core::{Mode, RulePattern, Strictness};

/// Agent-first code quality linter for thirty-one languages.
#[derive(Debug, Parser)]
#[command(name = "sloplint", version, args_conflicts_with_subcommands = true)]
pub struct Cli {
    /// Subcommand to run; without one, `check` runs with these arguments.
    #[command(subcommand)]
    pub command: Option<Command>,
    /// Arguments for the default `check` command.
    #[command(flatten)]
    pub check: CheckArgs,
}

/// Subcommands of the `sloplint` binary.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Lint the project and report findings (the default).
    ///
    /// `check` writes nothing to the project tree: findings go to stdout and
    /// the per-user cache lives outside the checkout. In the default `agent`
    /// format every finding carries a `fix:` line describing the change a
    /// human or agent should make (the `json` format carries the same text in
    /// its `fix` field, and the `human` format shows it as a help
    /// annotation); applying it is always opt-in and never done by `check`.
    Check(CheckArgs),
    /// Record the current findings as the ratchet baseline.
    ///
    /// Writes exactly one file in the project tree, the file named by
    /// `project.baseline`, and refuses an existing file that is not a
    /// sloplint baseline. The per-user cache outside the checkout is still
    /// read and written unless `--no-cache` is passed, even when the baseline
    /// file is refused. The file is replaced atomically, never rewritten in
    /// place.
    Baseline(BaselineArgs),
    /// Show the effective rule settings.
    Rules(RulesArgs),
    /// Write a default sloplint.toml in the current directory.
    ///
    /// Refuses when the name already exists and leaves no temporary file
    /// behind.
    Init,
    /// Replace this binary with the latest GitHub release for its platform.
    ///
    /// Resolves the latest release, downloads its archive with the system
    /// `curl`, checks its build provenance attestation with `gh attestation
    /// verify` (`gh` must be on `PATH` and logged in), extracts the binary
    /// with the system `tar`, and renames it over the running executable. Does
    /// nothing when this binary is already at or past the latest release.
    Update,
}

/// Arguments of `check`. `check` applies nothing itself: it reports findings
/// and leaves every file in the project tree byte-identical.
#[derive(Debug, Args)]
pub struct CheckArgs {
    /// Paths whose findings are reported; every run analyzes the whole project root, but with no PATHS only findings under the current directory are reported (the whole root when the current directory is outside it).
    #[arg(value_name = "PATHS")]
    pub paths: Vec<PathBuf>,
    /// Output format.
    #[arg(short = 'f', long, value_enum, default_value = "agent")]
    pub format: Format,
    /// JSON document version for `--format json`; version 2 adds the lint decision record.
    #[arg(long = "json-version", value_name = "N", value_parser = parse_json_version)]
    pub json_version: Option<u32>,
    /// Gate mode, overriding `project.mode`.
    #[arg(long, value_enum)]
    pub mode: Option<ModeArg>,
    /// Lowest rung that fails the run, overriding `project.fail_on`.
    #[arg(long = "fail-on", value_enum)]
    pub fail_on: Option<FailOnArg>,
    /// Lowest confidence counted toward the gate, overriding `project.min_confidence`.
    #[arg(long = "min-confidence", value_enum)]
    pub min_confidence: Option<ConfidenceArg>,
    /// Fail when skipped files would otherwise hide findings: any skip in threshold mode, newly skipped paths in either ratchet mode.
    #[arg(long = "fail-on-skipped")]
    pub fail_on_skipped: bool,
    #[arg(long = "rule", value_name = "ID", value_parser = parse_rule)]
    pub rules: Vec<RulePattern>,
    /// Shared selection and cache options.
    #[command(flatten)]
    pub run: RunArgs,
}

/// Arguments of `baseline`. Recording is opt-in: only `baseline` writes the
/// baseline file, and only `init` writes the configuration.
#[derive(Debug, Args)]
pub struct BaselineArgs {
    /// Shared selection and cache options.
    #[command(flatten)]
    pub run: RunArgs,
}

/// Arguments of `rules`.
#[derive(Debug, Args)]
pub struct RulesArgs {
    /// Show one rule with its rationale and every strictness preset.
    #[arg(value_name = "ID")]
    pub id: Option<String>,
    /// Output format; `human` prints the agent text.
    #[arg(short = 'f', long, value_enum, default_value = "agent")]
    pub format: Format,
    /// Configuration selection.
    #[command(flatten)]
    pub select: SelectArgs,
}

/// Configuration selection shared by every command.
#[derive(Debug, Args)]
pub struct SelectArgs {
    /// Project root; without it, the config directory or the nearest ancestor holding sloplint.toml or .git becomes the root.
    #[arg(long = "root", value_name = "DIR")]
    pub root: Option<PathBuf>,
    /// Configuration file; without `--root` its directory becomes the project root, without `--config` the root's `sloplint.toml` applies.
    #[arg(short = 'c', long = "config", value_name = "FILE")]
    pub config: Option<PathBuf>,
    /// Strictness profile, overriding `project.strictness`.
    #[arg(long, value_enum)]
    pub strictness: Option<StrictnessArg>,
}

/// Configuration selection plus cache and parallelism controls.
#[derive(Debug, Args)]
pub struct RunArgs {
    /// Configuration selection.
    #[command(flatten)]
    pub select: SelectArgs,
    /// Analyze every file without reading or writing the cache.
    #[arg(long = "no-cache")]
    pub no_cache: bool,
    /// Worker threads, from 1 to 512; defaults to the available parallelism.
    #[arg(short = 'j', long, value_name = "N", value_parser = parse_jobs)]
    pub jobs: Option<usize>,
}

/// Output rendering selected by `--format`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// Compiler-style lines for agents and editors.
    #[default]
    Agent,
    /// Annotated snippets for people.
    Human,
    /// One JSON document.
    Json,
}

/// Strictness profile names accepted on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StrictnessArg {
    /// Reports only syntax, query cap, suppression, and custom rule findings.
    Minimal,
    /// Adds missing type annotations on exported functions.
    Basic,
    /// Adds naming, import, and small structure checks.
    Standard,
    /// Runs every rule with strict thresholds.
    Strict,
}

/// Gate mode names accepted on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ModeArg {
    /// Fail on findings at or above `fail_on`.
    Threshold,
    /// Fail only on findings absent from the baseline.
    Ratchet,
    /// Like ratchet, but also report a recorded finding whose severity rose.
    RatchetSeverity,
}

/// Fail-on rungs accepted on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FailOnArg {
    /// Findings at or above info fail the run.
    Info,
    /// Findings at or above minor fail the run.
    Minor,
    /// Findings at or above major fail the run.
    Major,
    /// Findings at or above critical fail the run.
    Critical,
    /// Only blocker findings fail the run.
    Blocker,
    /// Findings never fail the run.
    Never,
}

/// Confidence levels accepted on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ConfidenceArg {
    /// Every finding counts toward the gate.
    Low,
    /// Medium and high confidence findings count toward the gate.
    Medium,
    /// Only high confidence findings count toward the gate.
    High,
}

impl From<StrictnessArg> for Strictness {
    fn from(arg: StrictnessArg) -> Self {
        match arg {
            StrictnessArg::Minimal => Strictness::Minimal,
            StrictnessArg::Basic => Strictness::Basic,
            StrictnessArg::Standard => Strictness::Standard,
            StrictnessArg::Strict => Strictness::Strict,
        }
    }
}

impl From<ModeArg> for Mode {
    fn from(arg: ModeArg) -> Self {
        match arg {
            ModeArg::Threshold => Mode::Threshold,
            ModeArg::Ratchet => Mode::Ratchet,
            ModeArg::RatchetSeverity => Mode::RatchetSeverity,
        }
    }
}

impl From<FailOnArg> for FailOn {
    fn from(arg: FailOnArg) -> Self {
        match arg {
            FailOnArg::Info => FailOn::At(sloplint_core::finding::Severity::Info),
            FailOnArg::Minor => FailOn::At(sloplint_core::finding::Severity::Minor),
            FailOnArg::Major => FailOn::At(sloplint_core::finding::Severity::Major),
            FailOnArg::Critical => FailOn::At(sloplint_core::finding::Severity::Critical),
            FailOnArg::Blocker => FailOn::At(sloplint_core::finding::Severity::Blocker),
            FailOnArg::Never => FailOn::Never,
        }
    }
}

impl From<ConfidenceArg> for Confidence {
    fn from(arg: ConfidenceArg) -> Self {
        match arg {
            ConfidenceArg::Low => Confidence::Low,
            ConfidenceArg::Medium => Confidence::Medium,
            ConfidenceArg::High => Confidence::High,
        }
    }
}

fn parse_jobs(text: &str) -> Result<usize, String> {
    match text.parse::<usize>() {
        Ok(count) if (1..=512).contains(&count) => Ok(count),
        _ => Err(format!("`{text}` is not a job count from 1 to 512")),
    }
}

fn parse_json_version(text: &str) -> Result<u32, String> {
    match text {
        "1" => Ok(1),
        "2" => Ok(2),
        _ => Err(format!("`{text}` is not a JSON document version 1 or 2")),
    }
}

fn parse_rule(text: &str) -> Result<RulePattern, String> {
    RulePattern::parse(text)
}
