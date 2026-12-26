# Contributing to sloplint

This guide covers building, testing, and extending `sloplint`.

## Prerequisites

Install `rustup`. The workspace pins Rust `1.100.0` with `clippy` and `rustfmt` in `rust-toolchain.toml`, which `cargo` selects automatically; `rust-version = "1.99.1"` in `Cargo.toml` is the minimum supported version, not the selected toolchain.

## Workspace layout

- `crates/sloplint-core`: facts, configuration, suppressions, baselines, and the rule catalog (`FileRule` and `WorldRule`). No tree-sitter or I/O dependencies.
- `crates/sloplint-syntax`: one iterative `TreeCursor` walk and 31 language adapters (`crates/sloplint-syntax/src/lang/`, a mix of `*.rs` files and per-language subdirectories) that lower tree-sitter parse trees into `FileFacts`, plus `[[custom_rules]]` query execution.
- `crates/sloplint`: CLI entry point, project discovery, per-user cache (never in the checkout; `--no-cache` does no cache work; see Ratchet mode in README.md), and `agent`, `human`, and `json` renderers.

Rules read only `FileFacts` and `WorldFacts`. Keeping `sloplint-core` free of `tree-sitter` enforces that boundary in the dependency graph.

## Build, test, and lint

Build the workspace:

```bash
cargo build --locked
```

Run the unit, property, fixture, and invariant test suites:

```bash
cargo test --workspace --locked
```

Run the formatter and linter checks required by CI:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Routine PR and merge-queue CI runs Clippy and the complete debug-profile suite
on Depot Linux x64 and ARM64, followed by a release build and Linux self-lint.
Weekly, manual and release-tag runs also execute the complete suites on macOS
ARM64, macOS x64 through Rosetta, and Windows x64. Windows ARM64 receives
cross-Clippy and a release cross-build; Depot has no native Windows ARM64 host,
so that target has no runtime-test or release self-lint guarantee.

CI disables incremental compilation and retains line-table backtraces.
Debug assertions and overflow checks remain enabled; local and release
profiles are unchanged.

Test CI caches registry and vendored grammar dependencies, excluding
first-party builds. The cache key omits the git ref and partitions by target,
toolchain, compiler settings, manifests, root lockfile, and vendored source
content so pull requests can restore the default-branch cache, while `save-if`
saves only on `main` schedule and manual-dispatch runs. The `crates -> ../target`
workspace setting keeps `vendor/` outside the cache action's first-party cleanup
scope. Explicit vendor and root-lockfile hashes remain in the restore prefix
even when vendor timestamps are normalized. All build and test commands still
run on cache hits.

Release packaging deliberately restores no CI Rust cache because Depot's
repository cache lacks GitHub's branch isolation. Tagged releases reuse CI
with `skip-release-build: true`; the release matrix builds every artifact
and self-lints the runnable targets. Publishing requires both CI and builds.
Mac x64 execution uses Rosetta, and Windows ARM64 remains cross-build-only.

CI runs `sloplint check crates --format agent --strictness standard --mode threshold --fail-on minor` (using the root `sloplint.toml`, which excludes test fixtures). Minor and higher findings fail CI. Lower rungs are reported without failing, so treat them as defects unless a reviewer accepts them. The self-lint gate is a contributor check, not a protected boundary. A pull request can change `sloplint.toml` (`exclude`, rule levels, custom rules) and the workflow itself. Reviewers must read changes to `sloplint.toml` and `.github/`:

```bash
sloplint check crates --format agent --strictness standard --mode threshold --fail-on minor
# or, without installing the binary in PATH:
cargo run --locked -p sloplint -- check crates --format agent --strictness standard --mode threshold --fail-on minor
```

Every file in `crates/` must pass `sloplint` under the default `standard` profile. The root `sloplint.toml` sets `[rules."agent/file-token-budget"]` to `level = "minor"` with cut points 600/1000/1500/2000, so a library or entry file with 600 or more lines outside inline test regions fails the `--fail-on minor` gate. The rule does not gate files in test or support paths, and bench and example files only reach `info`. Keep those under 600 lines too; the file-size check in the verifier covers them.

## Adding a rule

1. Create `crates/sloplint-core/src/rules/<family>/<rule_name>.rs`, where `<family>` is `complexity`, `grep`, `slop`, or `agent`. Keep one rule per file.
2. Define an `Options` struct with `#[derive(Serialize, Deserialize)]` and `#[serde(deny_unknown_fields)]`, a `preset(Strictness) -> Preset` function covering all four profiles (`Minimal`, `Basic`, `Standard`, `Strict`), and a `FileRule` or `WorldRule` implementation.
3. Keep presets monotone from `minimal` to `strict`: rule levels must not decrease and metric thresholds (`Thresholds` cut points `minor_at`, `major_at`, `critical_at`, `blocker_at`) must not loosen as strictness increases.
4. Export `pub(crate) const INFO: RuleInfo` from the rule module, declare the module in `crates/sloplint-core/src/rules/<family>/mod.rs`, and insert `INFO` into `CATALOG` in `crates/sloplint-core/src/rules/mod.rs` in sorted order by rule id.
5. Hold the precision bar for any new or changed rule.
6. Predicates read structural facts only. Rule files carry no per-language name lists.
7. Each tightening ships a positive and a near-miss fixture per language touched. A test exemption is a role shift.

When adopting an engineering practice, separate its rationale from what syntax can
establish. Test valid counterexamples, including scope, shadowed names, resource
lifetimes, and runtime-specific exceptions. A new rule without measured corpus
precision starts off through `standard` and at `info` with `low` confidence in
`strict`. Preserve existing rule coverage instead of adding overlapping checks.
See [Practices adopted from JustGoodPractices](docs/just-good-practices.md) for the
selection rationale and current limits.

## Adding fixtures

Every rule has a fixture directory at `crates/sloplint/tests/fixtures/<family>/<rule>/`:

- Source files in each language where the rule can fire, covering both positive findings and near-miss cases that must stay clean.
- An optional `sloplint.toml` when a fixture needs to override a single threshold or option on top of the `strict` preset.
- `expected.txt` listing every expected finding, one per line, sorted by `<rel-path>:<line> <severity> <rule-id>` (`#` starts a comment; an empty file expects zero findings).

Repeat a line when two findings share the same path, line, severity and rule.
For an intentional skip, add `# skip <reason> <relative-path>` and include a
live source that exercises the rule. Use `__<language>` to identify which
language a mixed fixture tests. A positive must report its own rule in that
language. An unsuffixed mixed-language near-miss checks silence but does not
count as a language-specific control.

Expectations live in `expected.txt` rather than inline comments so test markers never alter line counts, comments, or syntax trees in the analyzed source.

Fixture paths decide file roles through the `test_globs`, `bench_globs`, `example_globs`, `support_globs`, `entry_globs`, and `data_globs` project lists (full defaults in README.md). `support_globs` covers test helpers such as `conftest.py`, `tests/common/`, `tests/support/`, and `__mocks__/`. Role shifts apply by path alone; content never changes the file role.
For `agent/colocated-tests`, add the manifest that defines each package. The rule reads the nearest `package.json`, `pyproject.toml`, or `setup.py` of its own ecosystem. Without a manifest a Rust file under `crates/` keys as `crates/<name>`, any other Rust file keys as the empty package, a Go file keys as its parent directory, and other files key as the top-level directory.

## Adapter notes

Go and Dart count imports of their own module as one external root. Ruby records no import facts. In C++, an out-of-line definition whose class is declared in another file counts as an exported free function.

Nim ignores case and underscores after the first character of an identifier, but the adapter compares names as written. Only imports under `pkg/` count toward third-party fan-out. Both `import x as y` and `from x as y import a` rename the module and can trigger `grep/no-rename-import`. The adapter marks `runnableExamples` blocks as inline examples but leaves `when isMainModule:` unmarked because it can be the program entry point.

- A loop over a named table, or over `sorted(...)`, `.keys()` or `Object.keys(...)` of one, is reported; only an inline literal in the loop header is recognised.
- A lookup after the loop ends, or after the loop variable is reassigned, is reported.
- A Java anonymous class field write can land on an enclosing method local of the same name.
- R `<<-` records no write.
- In function-scoped languages a loop target is the function variable.
- A reassigned JS or TS `for (let ...)` loop variable records no write.
- A Swift `if var` or Rust `if let Some(mut x)` binder also receives a write to an outer variable of the same name in the `else` branch.
- A Rust `let x` without `mut` that shadows a `let mut x` of the same block does not hide it: a field write through the new `x` is recorded on the old one.
- A literal name passed to `dlsym`, `GetProcAddress` or `NSSelectorFromString` is not a dynamic lookup; a variable or a built string is.
- In JS and TS a write before the `var` declaration of the same name records nothing.
- A Ruby name first assigned inside one block shares a binding with the same name first assigned inside a sibling block.
- A Python assignment in a class body inside a function records no binding.
- In agent/colocated-tests a test import covers every module with the same path suffix, also in another package; JavaScript, TypeScript and TSX share one coverage scope, and when a manifest defines both files' packages, coverage stays inside that package.

## Commit and pull request conventions

- Fork the repository and create a topic branch from `main`.
- Keep one logical concern per commit. Write a capitalized, imperative subject line of roughly 50 characters (for example, `Add builtin rule catalog`).
- Update or add fixtures in `crates/sloplint/tests/fixtures/<family>/<rule>/` for any rule or language adapter you change.
- All CI jobs in `.github/workflows/ci.yml` must pass.
