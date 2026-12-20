use sloplint::{RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::rules::RuleFilter;
use sloplint_core::suppress::RulePattern;

const NOISE: &str = "slop/comment-noise";
const ECHO: &str = "slop/echo-comment";
const STEP: &str = "slop/step-comment";
const UNUSED: &str = "meta/unused-suppression";

#[track_caller]
fn assert_findings(strictness: Strictness, files: &[(&str, &str)], expected: &[(&str, u32, &str)]) {
    let tmp = tempfile::tempdir().unwrap();
    for (path, source) in files {
        let file = tmp.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, source).unwrap();
    }
    let patterns = [NOISE, ECHO, STEP, UNUSED, "meta/parse-error"]
        .into_iter()
        .map(|id| RulePattern::parse(id).unwrap())
        .collect();
    let report = run(&RunOptions {
        cwd: tmp.path().to_path_buf(),
        root: Some(tmp.path().to_path_buf()),
        strictness: Some(strictness),
        mode: Some(Mode::Threshold),
        rule_filter: RuleFilter(patterns),
        use_cache: false,
        fail_on_skipped: true,
        jobs: 1,
        ..RunOptions::default()
    })
    .unwrap();
    assert_eq!(report.summary.files, u32::try_from(files.len()).unwrap());
    assert_eq!(report.summary.skipped, 0);
    let mut actual: Vec<_> = report
        .findings
        .iter()
        .map(|f| (&*f.path, f.line, &*f.rule))
        .collect();
    actual.sort_unstable();
    assert_eq!(actual, expected, "{strictness:?}");
}

#[test]
fn strict_adds_body_echoes_and_steps_without_reclassifying_docs_or_tests() {
    let order = "/// Process the order.\npub fn process_order() {}";
    let config = "export function boot() {
  // Load the config
  loadConfig();
  // Step 1: Read settings
  readSettings();
  // Step 2: Apply settings
  applySettings();
}";
    let files = [
        ("order.rs", order),
        ("config.ts", config),
        ("tests/config.test.ts", config),
    ];
    assert_findings(Strictness::Standard, &files, &[("order.rs", 1, ECHO)]);
    assert_findings(
        Strictness::Strict,
        &files,
        &[
            ("config.ts", 2, NOISE),
            ("config.ts", 4, STEP),
            ("order.rs", 1, ECHO),
        ],
    );
}

#[test]
fn placeholder_declaration_is_an_echo_only() {
    let source = "/// Placeholder\npub fn placeholder() {}";
    assert_findings(
        Strictness::Strict,
        &[("placeholder.rs", source)],
        &[("placeholder.rs", 1, ECHO)],
    );
}

#[test]
fn narration_matches_binding_names_and_headers_but_not_types_or_changed_signs() {
    let source = "export function reconcile(balance: number, ready: boolean, records: string[]) {
  // Initialize number
  const counter: number = 42;
  // Initialize retries
  const retries: number = 3;
  // Check if ready
  if (ready) load();
  // Loop over records
  for (const record of records) copy(record);
  // Return -balance
  return balance;
}";
    assert_findings(
        Strictness::Strict,
        &[("ledger.ts", source)],
        &[
            ("ledger.ts", 4, NOISE),
            ("ledger.ts", 6, NOISE),
            ("ledger.ts", 8, NOISE),
        ],
    );
}

#[test]
fn go_narration_names_the_binding_not_its_trailing_type() {
    let source = "package ledger
func reconcile() {
  // Initialize retries
  var retries int = 3
  // Initialize int
  var limit int = 4
  // Initialize delay
  const delay int = 5
  // Initialize count
  var count = 0
}
func queue() {
  // Initialize retries
  var retries []int = nil
}
func reset() {
  // Initialize int
  var retries []int = nil
}";
    assert_findings(
        Strictness::Strict,
        &[("ledger.go", source)],
        &[
            ("ledger.go", 3, NOISE),
            ("ledger.go", 7, NOISE),
            ("ledger.go", 9, NOISE),
            ("ledger.go", 13, NOISE),
        ],
    );
}

#[test]
fn narration_distinguishes_continuations_from_independent_statements() {
    let source = "export function read() {
  // Return token
  return token()
    .length;
  // Return token
  return token()

    + size;
  // Return token
  return token()
    [0];
  // Return token
  return token()
    ();
  // Return token
  return token();
  [0].map(read);
  // Return token
  return token()
  read();
  // Return token
  return token()
    // cached result
    .length;
  // Return token
  return token()
    /* cached result */
    // size in bytes
    .length;
  // Return token
  return token()
  // cached result
  /* separate read */
  read();
  // Return token
  return token()
  /* cached result */
  ;[0].map(read);
  // Return token
  return token() // cached
  read();
  // Return token
  return token() // cached
    .length;
}";
    assert_findings(
        Strictness::Strict,
        &[("read.ts", source)],
        &[
            ("read.ts", 15, NOISE),
            ("read.ts", 18, NOISE),
            ("read.ts", 30, NOISE),
            ("read.ts", 35, NOISE),
            ("read.ts", 39, NOISE),
        ],
    );
}

#[test]
fn narration_requires_the_whole_python_condition_not_just_a_parenthesized_prefix() {
    let source = "def classify(ready, enabled):
    # If ready
    if (ready) is False:
        return 0
    # If ready
    if (ready) and enabled:
        return 1
    # If ready
    if (ready):
        return 2

def active(ready):
    # If ready
    if ready:
        return True
    return False";
    assert_findings(
        Strictness::Strict,
        &[("state.py", source)],
        &[("state.py", 8, NOISE), ("state.py", 13, NOISE)],
    );
}

#[test]
fn narration_requires_the_whole_return_even_when_the_operator_starts_a_later_line() {
    let rust = "fn identity(token: &str) -> &str {
    // Return the token
    return token;
}
fn length(token: &str) -> usize {
    // Return the token
    return token
        .len();
}
fn total(token: fn() -> usize, size: usize) -> usize {
    if size == 0 {
        // Return token
        return token();
    }
    // Return token
    return token()
        + size;
}";
    let java = "abstract class Counter {
    abstract int token();
    int total(int size) {
        if (size == 0) {
            // Return token
            return token();
        }
        // Return token
        return token()
            + size;
    }
    int padded(int size) {
        // Return token
        return token()
            // Include the frame header.
            + size;
    }
}";
    assert_findings(
        Strictness::Strict,
        &[("counter.rs", rust), ("Counter.java", java)],
        &[
            ("Counter.java", 5, NOISE),
            ("counter.rs", 2, NOISE),
            ("counter.rs", 12, NOISE),
        ],
    );
}

#[test]
fn narration_matches_the_whole_call_not_a_prefix_of_the_return_value() {
    let source = r#"export function read() {
  // Return token
  return token();
  // Return token
  return token(readKey());
  // Return token
  return token().length;
  // Return token
  return token() + size;
  // Return token
  return token()();
  // Return token
  return service.token();
  // Return token
  return token("(");
  // Load the config
  service.loadConfig();
  // Load the config
  service.loadConfig().apply();
}"#;
    assert_findings(
        Strictness::Strict,
        &[("read.ts", source)],
        &[
            ("read.ts", 2, NOISE),
            ("read.ts", 4, NOISE),
            ("read.ts", 16, NOISE),
        ],
    );
}

#[test]
fn suppression_targets_the_comment_not_the_operation_or_a_later_line() {
    let allow = "// sloplint-allow(slop/comment-noise): matches the operator checklist";
    let body = "// Load the config\r\n  loadConfig();";
    let early = format!("function boot() {{\r\n  {allow}\r\n  {body}\r\n}}");
    let late = format!("function boot() {{\r\n  {body}\r\n  {allow}\r\n}}");
    assert_findings(
        Strictness::Strict,
        &[("early.ts", &early), ("late.ts", &late)],
        &[("late.ts", 2, NOISE), ("late.ts", 4, UNUSED)],
    );
}

#[test]
fn notice_and_diagram_protection_stops_before_a_separate_banner_or_placeholder() {
    let source = "// ====================
// Copyright 2026 Example Corp.
// SPDX-License-Identifier: Apache-2.0
// ====================

// ====================
// Configuration
// ====================
export function boot() {
  // +--------+     +-------+
  // | reader | --> | cache |
  // +--------+     +-------+
  // prettier-ignore
  // TODO
  loadConfig();
}";
    assert_findings(
        Strictness::Strict,
        &[("boot.ts", source)],
        &[("boot.ts", 6, NOISE), ("boot.ts", 14, NOISE)],
    );
}

#[test]
fn narration_requires_a_real_comment_and_operation_without_an_added_reason() {
    let source = r#"export function boot() {
  const example = `
  // Load the config
  loadConfig();
  `;
  // Load the config
  log("loadConfig()");
  // Load the config because retries are unsafe
  loadConfig();
  // Load the config
  loadConfig();
}"#;
    assert_findings(
        Strictness::Strict,
        &[("boot.ts", source)],
        &[("boot.ts", 10, NOISE)],
    );
}
