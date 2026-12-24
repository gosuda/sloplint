//! `agent/typed-error-boundary` reads Swift's `throws` clause and Rust's resolved
//! error channel from their `untyped_throws` fact, Zig's error set from its return
//! type, and quotes the return type only when it applies.

use sloplint_core::lang::Lang;
use sloplint_core::suppress::RulePattern;
use sloplint_core::{Config, FileFacts, Finding, RuleFilter, RuleSet, Strictness};

use super::support::{facts_for, function, pos_of};

const SWIFT: &str = "\
public func load() throws {}
public func fetch() throws -> Int { 1 }
public func typed() throws(LoadError) -> Int { 1 }
";

const RUST: &str = "\
pub fn run() -> Result<(), Box<dyn std::error::Error>> {}
pub fn payload() -> Result<Vec<Box<dyn std::error::Error>>, ApplyError> {}
";

fn boundary_findings(facts: &FileFacts<'_>) -> Vec<Finding> {
    let exact = RulePattern::Exact("agent/typed-error-boundary".into());
    let filter = RuleFilter(vec![exact]);
    let mut config = Config::default();
    config.project.strictness = Strictness::Strict;
    let rules = RuleSet::new(&config, &filter).expect("the catalog rule resolves");
    rules.check_file(facts)
}

#[test]
fn swift_flags_plain_throws_whatever_the_return_type() {
    let mut facts = facts_for(Lang::Swift, "Sources/Load.swift", SWIFT);
    let mut load = function("load", pos_of(SWIFT, "load"));
    load.untyped_throws = true;
    let mut fetch = function("fetch", pos_of(SWIFT, "fetch"));
    fetch.untyped_throws = true;
    fetch.return_type = Some("Int");
    let mut typed = function("typed", pos_of(SWIFT, "typed"));
    typed.return_type = Some("Int");
    facts.functions = vec![load, fetch, typed];
    let found = boundary_findings(&facts);
    let mut lines = Vec::new();
    for finding in &found {
        lines.push((finding.line, finding.message.as_str()));
    }
    assert_eq!(
        lines,
        [
            (1, "public `load` throws an untyped error"),
            (2, "public `fetch` throws an untyped error"),
        ],
        "only the plain throws clauses are flagged, and no return type is quoted"
    );
    assert_eq!(
        found[0].fix, "throw a typed error enum and declare it in the throws clause",
        "the Swift fix names the typed throws clause"
    );
}

#[test]
fn rust_flags_the_resolved_untyped_channel_and_quotes_its_return() {
    let mut facts = facts_for(Lang::Rust, "src/api.rs", RUST);
    let mut run = function("run", pos_of(RUST, "run"));
    run.untyped_throws = true;
    run.return_type = Some("Result<(), Box<dyn std::error::Error>>");
    let mut payload = function("payload", pos_of(RUST, "payload"));
    payload.return_type = Some("Result<Vec<Box<dyn std::error::Error>>, ApplyError>");
    facts.functions = vec![run, payload];
    let found = boundary_findings(&facts);
    let messages: Vec<&str> = found.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        ["public `run` returns an untyped error (`Result<(), Box<dyn std::error::Error>>`)"],
        "only the resolved untyped channel is flagged; the payload text alone triggers nothing"
    );
}
