<div align="center">
  <h1>sloplint</h1>
  <p><strong>An agent-first code quality linter for thirty-one languages.</strong></p>

  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg?style=flat" alt="License"></a>
  <a href="https://github.com/gosuda/sloplint/actions/workflows/ci.yml"><img src="https://github.com/gosuda/sloplint/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>

[![Built with Depot](https://depot.dev/badges/built-with-depot.svg)](https://depot.dev?utm_source=gosuda)
</div>

## What is this?

sloplint finds code patterns that make changes harder to review and apply: deep nesting, names hidden from search, redundant wrappers, and repeated blocks that make edits ambiguous. For each finding it reports a source location, an explanation, and a suggested fix.

It is written for developers and for coding agents. The default `agent` output format is stable, machine-parseable text, so an agent can consume findings directly and apply the `fix:` line attached to each one.

- **31 languages**: Rust, TypeScript/TSX, JavaScript/JSX, Python, Go, LoGOs, Java, Kotlin, C#, C, C++, Objective-C, PHP, Ruby, Bash, PowerShell, Swift, R, Scala, Dart, Zig, OCaml, Odin, Starlark, Lean 4, Quint, TLA+, Alloy, Dafny, Racket, Nim.
- **39 builtin rules** in four families (`complexity/`, `grep/`, `slop/`, `agent/`), plus custom tree-sitter queries from `[[custom_rules]]` configuration.
- **4 strictness profiles** (`minimal`, `basic`, `standard`, `strict`), each monotone in coverage and thresholds. A rule stays on at `standard` only when at least 80 percent of sampled findings were judged true after tightening; new rules without measured precision start as strict-only advisories (see [Precision](#precision)).
- **Ratchet mode** freezes today's findings into a baseline, so only new debt fails the build.

sloplint works from syntax alone: tree-sitter parses each file and per-language heuristics lower the tree into facts, so results are approximate by design. It is not a typechecker or a security analyzer, and it applies no patches itself; in the default `agent` format every finding carries a `fix:` line describing the change a human or agent should make. In C#, property accessors, operators, conversion operators, and destructors count as functions.

## Quick start

Requires the `sloplint` binary (see [Install](#install)). Then, in a new empty directory:

```console
$ sloplint init
$ mkdir src && printf 'pub fn handle(flag: bool) {}\n' > src/lib.rs
$ sloplint check --strictness standard
src/lib.rs:1:8: minor/low: `handle` is a generic name shared by unrelated code [grep/generic-name]
  context: pub fn handle(flag: bool) {}
  fix: name the item after what it holds or does

rules:
  grep/generic-name: Generic names match unrelated code in every search.
summary: strictness=standard files=1 findings=1 blocker=0 critical=0 major=0 minor=1 info=0 baselined=0 stale=0 skipped=0
```

In an existing project, run `sloplint init` once to write the default configuration, then run `sloplint check`.

Exit code `0` means the gate passed: the run can still list below-`fail_on` findings (default `major`). `1` means at least one reported finding is at or above `fail_on` and at or above `min_confidence`, or the `--fail-on-skipped` gate tripped; `2` means usage or config error; `3` means an I/O error stopped the run.

## Install

Install the latest release on Linux or macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/gosuda/sloplint/main/install.sh | bash
```

Or on Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/gosuda/sloplint/main/install.ps1 | iex
```

The script picks the archive for your platform, checks it against the release's `.sha256` file, and puts `sloplint` in `~/.local/bin` (`%USERPROFILE%\.local\bin` on Windows). On Linux and macOS, it prints the `PATH` line to add when that directory is not on your `PATH`. On Windows, it adds the directory to your user `PATH`; set `SLOPLINT_NO_MODIFY_PATH=1` to skip that. Set `SLOPLINT_VERSION` to pin a release and `SLOPLINT_INSTALL_DIR` to choose the directory:

```sh
curl -fsSL https://raw.githubusercontent.com/gosuda/sloplint/main/install.sh | SLOPLINT_VERSION=v0.3.0 bash
```

```powershell
$env:SLOPLINT_VERSION = 'v0.3.0'; irm https://raw.githubusercontent.com/gosuda/sloplint/main/install.ps1 | iex
```

The Linux archives link against glibc, so musl systems such as Alpine need `cargo install` instead. The `.sha256` file comes from the same release as the archive, so it detects a damaged download but not a tampered release. To check provenance, run `gh attestation verify` on the archive, as described below.

Or download a prebuilt archive from [GitHub Releases](https://github.com/gosuda/sloplint/releases) for x86_64 or aarch64 on Linux, macOS, or Windows. Each archive has a `.sha256` file, a CycloneDX SBOM, and a build provenance attestation (`gh attestation verify <archive> --repo gosuda/sloplint`). Windows ARM64 is cross-compiled without native runtime verification. See [CI and release guarantees](docs/ci.md).

`sloplint update` replaces a running release binary with the latest release. It downloads the archive with the system `curl`, checks the archive's build provenance attestation with the GitHub CLI (`gh attestation verify`), extracts the binary with the system `tar`, runs it, and renames it over the running executable. It needs `gh` on `PATH` and logged in. It does nothing when the binary is already at or past the latest release. A binary installed with `cargo install` is replaced the same way.

To build from crates.io or from source instead, you need [rustup](https://rustup.rs/) and a C/C++ toolchain for the target platform (the tree-sitter parsers and scanners compile native sources). The vendored grammars are published as `sloplint-grammar-*` crates.

```bash
cargo install sloplint --locked
cargo install --git https://github.com/gosuda/sloplint --locked
```

Either command places the `sloplint` binary in `~/.cargo/bin`; make sure that directory is on your `PATH`.

### Agent skill

[`skills/sloplint/SKILL.md`](skills/sloplint/SKILL.md) teaches a coding agent to run sloplint, read its exit status and findings, and repair findings without weakening the gate. Install it with `gh skill install gosuda/sloplint sloplint`, or copy the directory into your agent's skills folder. That command installs from the latest release tag, so it finds the skill only in releases after 0.1.2; until then, pass `--pin <commit>` with a `main` commit that contains the file. The skill expects the `sloplint` binary on `PATH`.

## Usage

### Commands

| Command | What it does |
|---|---|
| `sloplint check [PATHS]` | Lint files (bare `sloplint` is the same) |
| `sloplint baseline` | Freeze current findings into the baseline file |
| `sloplint rules [ID]` | Show effective rule settings for the active profile |
| `sloplint init` | Write a starter `sloplint.toml`; use `sloplint rules` for effective rule settings |
| `sloplint update` | Replace this binary with the latest GitHub release for its platform |

`check` flags: `--format agent|human|json`, `--strictness`, `--mode threshold|ratchet|ratchet-severity`, `--fail-on info|minor|major|critical|blocker|never`, `--min-confidence low|medium|high`, `--fail-on-skipped`, `--rule ID` (repeatable, `family/*` allowed), `--root DIR`, `--config FILE`, `--no-cache`, `--jobs N`, `--json-version 1|2`.

Unknown `--rule` selectors fail with exit 2 listing the valid rule ids. `--root DIR` pins the project root for every command; the baseline file and custom rule files still resolve under that root. Without `--root`, the config directory becomes the root when `--config` names a file, else the nearest ancestor holding `sloplint.toml` or `.git` (or the current directory) does. CI should pass `--root` with a trusted `--config` so a checkout cannot redirect the lint at another tree; without the pin, a `check` from a checkout that carries its own `sloplint.toml` lints that checkout under its own rules.

Every run analyzes the project root. With no `PATHS`, only findings under the current directory are reported and gated; when the current directory is outside the root, the whole root is reported. With `PATHS`, only findings under those paths are reported and gated. Hidden files are skipped. `.gitignore` applies up to the enclosing repository; `.ignore` applies from every ancestor directory.

### Rules

- **complexity/**: nesting-weighted cognitive depth, nesting depth, function length, mutable-statement spans, boolean params, parameter counts, import fan-out.
- **grep/**: generic names, homonym definitions across files, renamed and wildcard imports, runtime-built symbols, non-literal log messages, multiline arguments.
- **slop/**: pass-through wrappers, redundant else blocks, declaration echoes, ordered step headings, redundant narration, filler and decorative dividers, deferral and hedging comments, commented-out code, not-implemented stubs, debug leftovers, swallowed or double-reported errors, single-implementation abstractions, barrel files, field-copy literals.
- **agent/**: file size budgets, stringly-typed APIs, missing boundary annotations, untyped error returns, catch-all matches, ambient global state, message-less assertions, ambiguous patch anchors, missing colocated tests, wall-clock sleeps in tests, suppressions without a reason, tests switched off without a reason.
- **custom/**: tree-sitter queries in `sloplint.toml` or separate files, with captures interpolated into messages, per-rule severity, optional `grammar` qualifiers, and path globs. Each rule is bounded per file at 16,384 in-progress matches and 1,024 reported hits: a query that exceeds either cap reports `meta/custom-cap` for rules that are enabled and whose globs match the file, instead of returning partial results silently.

`slop/step-comment` and `slop/comment-noise` use parser-recognized comments on their own lines, not strings or trailing comments. They match syntax and wording, not intent. For example, `// Load the config` immediately before `loadConfig()` repeats the call. `// Load the config because retries are unsafe` adds a reason. Keep explanations, actionable notes, directives and required notices. For a framed caption, remove only the decoration.

Steps require a body, such as a Racket function body or a TLA+ operator expression. File comments can be noise but cannot be steps. `Phase 1: Read` and `phase 3: Write` can form a pair despite the gap. Compact headings such as `第1步` qualify. Without an alphabetic prefix, a suffix needs at least two uncased letters and a delimiter before the title, as in `1단계: 읽기`. The rule filters out common versions, times, years, HTTP status codes and quantities such as `4 GiB`, but quantities with the same syntax as headings can still trigger false positives.

To fail on these two advisories without changing the default `major` gate for other runs, use:

```sh
sloplint check --strictness strict --fail-on info --rule slop/step-comment --rule slop/comment-noise
```

`meta/parse-error` is Minor in every profile, so a default `major` gate does not fail on it. Set the rule to a higher rung or pass `--fail-on minor`. `meta/custom-cap` is Major in every profile: a capped query's results are partial, so a default `major` gate fails until the query is anchored; the cap uses the same eligibility as the rule's own findings, so turning a rule off or excluding the file silences its cap too. An empty `project.languages` list analyzes nothing.

Parsing has a shared ten-second budget per file, checked cooperatively across
the primary grammar, fallback grammars, and recovery attempts. A timeout reports
one `meta/parse-error` finding and contributes no syntax facts. Timed-out files
are not cached, so a later run retries them. The budget limits parsing work; it
is not a hard memory limit or a deadline for the complete project scan.

Recovery can retain healthy constructs after removing unsupported syntax while
still reporting the original parse error. Findings in affected constructs are
discarded, and source byte positions remain unchanged. Lean recovery also
handles complete commands and parser fragments without discarding neighboring
healthy commands.

The full rule table, with per-profile levels, role shifts, and predicates, is under [Rule reference](#rule-reference) below; `sloplint rules` prints the effective settings and short summaries for the active profile.

`slop/redundant-else` and `agent/no-sleep-in-tests` adopt selected practices from JustGoodPractices. They are strict-only advisories with explicit language and runtime limits. See [Adopted practices](docs/just-good-practices.md) for examples, exclusions, and the rationale for leaving semantic judgments to review.

### Severity and confidence

Findings use five rungs, ordered `info < minor < major < critical < blocker`. Each graded rule sets four cut points (`minor_at`, `major_at`, `critical_at`, `blocker_at`); the highest cut point at or below the measured value wins. Each single-severity rule reports its level rung. `project.fail_on` names the lowest failing rung (`info|minor|major|critical|blocker|never`, default `major`). `[rules."<id>"] level` is `off` or a rung; for graded rules the level is a ceiling.

Each finding carries `low < medium < high`. `project.min_confidence` (default `low`) sets the lowest confidence counted toward the gate; `--min-confidence low|medium|high` overrides it. Low confidence findings still print, they only stop failing the run.

### Configuration

`--config FILE` names a file that must exist. Without `--config`, the root's `sloplint.toml` applies when present and defaults apply otherwise. An unusable `sloplint.toml` still stops the search for a project root. For example, a directory or dangling symlink at that path makes the command exit 3 and leaves any parent baseline untouched.

Configuration and custom rule files are capped at 1 MiB per file (16 MiB total for custom rules). Baselines are capped at 512 MiB and 1,000,000 entries total across findings and skipped paths.

Rule option names and values are validated even when a rule is disabled or filtered out. An invalid threshold or unknown option fails with exit `2`; changing strictness cannot hide the error. Rule cut points merge over the selected profile's defaults, so an override that breaks the order is rejected with the profile named in the message; invalid types, unknown keys and a zero cut point are rejected under every profile, including runs filtered to another rule.

Project keys: `strictness`, `languages`, `mode`, `baseline`, `fail_on` (rung or `never`), `min_confidence` (`low|medium|high`), `fail_on_skipped` (default `false`), `exclude`, `extend_exclude`, `test_globs`, `bench_globs`, `example_globs`, `support_globs`, `entry_globs`, `data_globs`, `max_file_bytes`, `custom_rule_files`. Rule tables accept `level = "off"` or a rung, graded cut points `minor_at`, `major_at`, `critical_at`, `blocker_at` (each at least 1, non-decreasing in rung order), and every other option key of that rule's preset. For example, `[rules."grep/generic-name"]` accepts `names` to replace the built-in denylist. Custom rules accept `severity` as a rung, optional `confidence` (default `medium`), and optional `grammar` (for example `grammar = "tsx"` under `language = "typescript"`).

Keep `max_file_bytes` at or below 16777216. The default is 2097152. A larger value fails with exit `2` and names the ceiling.

```toml
[project]
strictness = "standard"
fail_on = "major"
min_confidence = "low"

[rules."complexity/cognitive-depth"]
major_at = 18                          # minor_at still comes from the preset

[rules."agent/colocated-tests"]
level = "minor"                       # enables a rule the standard profile leaves off
```

 A `[languages.<key>]` table sets `log_callees`, the call names the language treats as log calls. `grep/contiguous-log-literal` and `slop/zombie-catch` read it. `sloplint init` writes one such table per language with the default names. `grep/contiguous-log-literal` does not run on Lean or TLA+, including with configured log callees: Lean elaborator diagnostics and `#do` test scaffolding do not provide a reliable syntactic signal for this rule, and TLA+ `Print` and `PrintT` calls can serve as test oracles in test models, so flagging them is noise.

### Ratchet mode

```bash
sloplint baseline               # writes sloplint-baseline.json
sloplint check --mode ratchet   # reports only findings absent from the baseline
sloplint check --mode ratchet-severity   # also reports a recorded finding whose severity rose
```

`ratchet` matches identity only. `ratchet-severity`, also settable as `project.mode`, reports a recorded finding again when its current severity exceeds the recorded one, and `fail_on` and `min_confidence` apply to it as to a new finding. `sloplint baseline` writes the v2 format, which records each severity. A v1 baseline records none, so `ratchet-severity` exits 2 until `sloplint baseline` is rerun; `ratchet` still reads it.

`project.baseline` is relative to the project root. Paths that resolve outside the root are rejected. A baseline written before the skipped set existed records no skipped paths, so enabling `fail_on_skipped` with such a baseline reports every skipped file as newly skipped until `sloplint baseline` is rerun. The recorded skipped set is a snapshot like the findings: a path stays known until the baseline is rewritten, even if the file was analyzed in between.

`complexity/nesting-depth` and `complexity/cognitive-depth` report the same site as two separate baseline entries. A snapshot written before both identities were recorded can miss one; rerun `sloplint baseline` to record both. A missing identity is reported as new debt and is never inferred from the recorded one.

`sloplint baseline` replaces an existing regular file only if it matches the v1 or v2 baseline schema. A JSON check report or a baseline with extra fields causes exit 2 and leaves the file untouched. Choose a different `project.baseline` path to keep that file. Ratchet checks can still read baselines with extra fields.

A finding on a line longer than the 160-character preview is identified by the whole line, not the preview, so a rename past the preview counts as new debt. Baselines recorded before this rule can hold one ambiguous entry for two different names; rerun `sloplint baseline` to replace it. Entries for lines that fit the preview keep their fingerprints, so an unaffected baseline stays valid.

The format has no producer identifier. A file with exactly the same structure as a baseline, including `{"version":1,"findings":[]}`, qualifies for replacement regardless of its origin.

### What sloplint writes

`check` writes nothing to the project tree: findings go to stdout, and the
per-user cache lives outside the checkout. In the default `agent` format every
finding carries a `fix:` line describing the change a human or agent should
make (the `json` format carries the same text in its `fix` field, and the
`human` format shows it as a help annotation); applying it is always opt-in
and never done by `check`. Repeated runs on a clean tree print
byte-identical output and change nothing.

`baseline` writes exactly one file in the project tree: the path named by
`project.baseline`, relative to the project root. The per-user cache outside
the checkout is still read and written unless `--no-cache` is passed, even on
runs that refuse the baseline file. Recording is opt-in: only `baseline`
writes the baseline file, and only `init` writes the configuration. The file
is replaced atomically, never rewritten in place: a linked reader keeps
seeing the complete previous baseline bytes, but the replacement breaks the
replaced file's hard-link group, so a hard-linked sibling keeps the old bytes
with one fewer link. Recording twice without changes writes byte-identical
content, and ratchet runs against the same tree report byte-identical
results. `check` never touches sources, so their link counts hold.

`sloplint init` writes exactly `sloplint.toml` in the current directory. It
refuses when the name already exists and leaves no temporary file behind.

The cache is per-user and never stored in the checkout. It lives in `sloplint/<hash of the project root>/cache-v2/` under `$XDG_CACHE_HOME` when that is absolute, else under `~/.cache`, `~/Library/Caches`, or `%LOCALAPPDATA%`. The key includes a hash of the running executable. `--no-cache` skips it. A damaged or mismatched cache falls back to a fresh analysis.

sloplint warns and runs without the cache when the cache directory is a symlink, is not a directory, is writable by group or others, or sits inside the project root, when no home directory is set, or when the running executable cannot be read.

Older releases left a `cache-v1.bin` file in the per-user cache directory, and the oldest kept a `.sloplint` directory in the checkout. sloplint never reads or removes either; delete them by hand to reclaim the space.

### Custom rules

```toml
[[custom_rules]]
id = "custom/no-unwrap-in-lib"
language = "rust"
severity = "major"
confidence = "medium"
message = "`{method}()` in library code"
why = "unwrap panics on the error path and hides the failure from callers"
fix = "propagate with ? and return a typed error"
query = '''
(call_expression
  function: (field_expression field: (field_identifier) @method)
  (#eq? @method "unwrap")) @match
'''
```

The optional `grammar` field names the tree-sitter grammar variant the `query` is compiled for and run against. Some `language` values cover more than one grammar: `typescript` covers the `typescript` and `tsx` grammars, and `ocaml` covers `ocaml` and `ocaml-interface`. Without `grammar`, the query must compile for every grammar of the language. With `grammar`, only that variant is used, so a query that needs TSX-only nodes such as `jsx_element` can be written as `language = "typescript"`, `grammar = "tsx"`; the rule then runs only on files whose grammar is `tsx` (the `.tsx` spelling), while `include` and `exclude` keep filtering paths as before. An unknown grammar name, or one that is not a variant of `language`, is a configuration error (exit 2).

Files named by `project.custom_rule_files` load even when hidden or gitignored. `project.exclude` and `project.extend_exclude` do not apply to custom rule files, and files under `.git/` are never loaded. An unreadable directory inside the selection fails the run. An absolute pattern, a pattern containing `..`, or a symlinked rule file is a configuration error.

### Suppressions

Suppress inline only where you cannot fix the code yet. A reason is required. A directive that suppresses nothing is itself a `meta/unused-suppression` finding, reported for each named active rule that matched nothing.

```rust
// sloplint-allow(complexity/cognitive-depth): state machine is one place by design
```

A directive covers its own comment and the next line. `sloplint-allow-file(rule): reason` covers the whole file. Selecting only the audit (`--rule meta/unused-suppression` or `--rule meta/*`) inspects every enabled rule, so a directive naming an enabled rule this run did not check is reported and an existing audit command can begin failing; a selector that also names an ordinary rule keeps the filtered behaviour.

When `complexity/cognitive-depth` and `complexity/nesting-depth` report the same function, only the cognitive-depth finding is kept. Suppressing one of the two rules leaves the other in place.

### Output formats

`--format agent` (default, stable machine-parseable text), `--format human` (annotated snippets with color), `--format json` (one document: findings, rules fired, summary; version 2 adds the lint decision record).

Agent lines read `path:line:col: <rung>/<confidence>: message [rule]`, followed by `context:` and `fix:` lines. The summary reads `summary: strictness=S files=N findings=N blocker=N critical=N major=N minor=N info=N baselined=N stale=N skipped=N`. JSON findings carry `"severity"`, `"confidence"`, and `"fix"`; the JSON summary carries one count per rung. With `--json-version 2` the document is `"version":2` and gains a `"decision"` member recording the gate mode, `fail_on` threshold, `min_confidence`, skip policy, qualifying finding count, gating skip count, and the `failed` verdict that the exit code reports; version 1 output is unchanged. Agent paths escape terminal and bidi controls as `\xNN` or `\u{...}` and write a literal backslash as `\\`, so a name spelling `\x0a` never reads as a line feed; until a tool decodes this form, open files from the JSON path, which stays raw. Human output uses one color per rung. `sloplint rules` shows `level`, `confidence`, `roles=entry:..,test:..,support:..,bench:..,example:..`, and cut points for graded rules. A custom rule also shows its `language` and any `grammar`, `include`, and `exclude` patterns: its query runs only on files of that language that match an `include` pattern (when there is one) and no `exclude` pattern, and never when its level is `off`.

### Skipped files

An unreadable source file or source directory stops the run with exit `3` and reports its path and cause. The run skips oversized files, non-UTF-8 files, vanished files, symlinks, non-regular files, files with non-UTF-8 names, generated files, and enabled source files matched by `project.data_globs` (by default `**/testdata/**`, `**/test-data/**`, `**/__fixtures__/**`, and `**/__snapshots__/**`). Unsupported data files and files in disabled languages are ignored. Each unreadable data directory contributes one `data` skip; readable data directories are traversed and their enabled source files are counted individually. Data globs match `*` across `/` and also match a directory by prefix, so `src/*.rs` covers `src/deep/lib.rs`; the role globs below keep `*` inside one path component. The summary reports `skipped=N`; skips do not change the exit status unless the skip gate is enabled.

A file counts as generated when a marker phrase appears in a comment of its header, which is the leading run of blank and comment lines in the first 2048 bytes. Code that follows the end of a block comment is not read. A comment uses only its own language's syntax: `//` and `/* */` in Rust, TypeScript, JavaScript, Go, LoGOs, Java, Kotlin, C#, C, C++, Objective-C, Swift, Scala, Dart, Odin, PHP, Quint, and Dafny; `//` alone in Zig; `#` in Python, Ruby, Bash, PowerShell, R, Starlark, and PHP, except a PHP `#[` attribute line; `<# #>` in PowerShell; `(* *)` in OCaml; `\*` lines and `(* *)` blocks in TLA+; `--` lines with `/-` to `-/` blocks in Lean; `//` and `--` lines with `/* */` blocks in Alloy; `;` lines with `#|` to `|#` blocks in Racket; `#` and `##` lines with nested `#[ ]#` and `##[ ]##` blocks in Nim; and a `"""` or `'''` docstring in Python and Starlark. An interpreter line that starts with `#!/` or `#! ` is a header line in every language. The marker phrases are `@generated`, `automatically generated`, `auto generated`, `auto-generated`, `autogenerated`, `do not edit`, and `do not modify by hand`. Pass `--fail-on-skipped` (or set `project.fail_on_skipped = true`) to fail with exit `1` instead: threshold mode fails on any skipped file, ratchet mode fails only on files newly skipped since the baseline, and the run names each gating file after the summary.

## Code roles

Files are `library`, `entry`, `test`, `support`, `bench`, or `example`; `data` paths are excluded from analysis. The file role comes from path globs alone, resolved with precedence `bench > example > support > test > entry > library`; `data` paths never reach role assignment because discovery already excluded them. Language adapters additionally mark inline `test` and `bench` regions inside a file (test functions, `cfg(test)` modules, bench functions), and Go `Example*` functions as `example` regions; a file with at least one inline test region reports `has_inline_tests`. Defaults:

- `bench`: `**/benches/**,**/bench/**,**/benchmarks/**,**/benchmark/**,**/fuzz/**,**/fuzz_targets/**,**/*_bench.rs,**/*.bench.ts,**/*.bench.tsx,**/*.bench.js,**/*.bench.mjs,**/*_bench.py,**/bench_*.py,**/*_benchmark.cc,**/*_benchmark.cpp,**/*_bench.cc,**/*_bench.cpp,**/*_fuzzer.cc,**/*_fuzzer.cpp,**/src/jmh/**`
- `example`: `**/examples/**,**/example/**,**/_examples/**`
- `support`: `**/conftest.py,**/testutil/**,**/testutils/**,**/test_util/**,**/test_utils/**,**/test_helpers/**,**/test_support/**,**/testing/**,**/tests/common/**,**/tests/support/**,**/tests/shared/**,**/tests/helpers/**,**/test/common/**,**/test/support/**,**/test/shared/**,**/test/helpers/**,**/spec/support/**,**/__mocks__/**`
- `entry`: `**/src/main.rs,**/src/bin/**,**/build.rs,**/main.go,**/main.lgo,**/cmd/**,**/__main__.py,**/manage.py,**/scripts/**`
- `test`: `**/tests/**,**/test/**,**/__tests__/**,**/*_test.go,**/*_test.lgo,**/test_*.py,**/*_test.py,**/*.test.ts,**/*.test.tsx,**/*.spec.ts,**/*.spec.tsx,**/*_test.c,**/test_*.c,**/*_test.cc,**/*_test.cpp,**/*_test.cxx,**/*_unittest.cc,**/test_*.cc,**/test_*.cpp,**/*Tests.m,**/*Tests.cs,**/*Test.cs,**/*.Tests/**,**/*_test.dart,**/*Spec.scala,**/*Test.scala,**/*Suite.scala,**/*.test.js,**/*.test.jsx,**/*.test.mjs,**/*.test.cjs,**/*.spec.js,**/*.spec.jsx,**/*.spec.mjs,**/*.spec.cjs,**/*Test.java,**/*Tests.java,**/*Test.kt,**/*Tests.kt,**/Tests/**,**/*Tests.swift,**/*Test.php,**/*_spec.rb,**/*_test.rb,**/spec/**,**/*.bats,**/test_*.sh,**/*_test.sh,**/tests/**/*.sh,**/*.Tests.ps1,**/*.tests.ps1,**/tests/**/*.ps1,**/test.rkt,**/tests.rkt,**/test.rktl,**/tests.rktl,**/test.rktd,**/tests.rktd`

Sloplint also treats Kotlin files in standard Gradle test source sets such as `src/commonTest/kotlin`, `src/iosArm64Test/kotlin` and `src/androidTest/kotlin` as tests. Android and JVM test source sets also include Kotlin and Java files under `java/`. For a custom source set, set `project.test_globs` to the full list of patterns you want.

Role shifts lower findings by role (K = keep, L1 = lower one rung, L2 = lower two rungs, O = off); see the [rule reference](#rule-reference) table.

## Packages

A file belongs to the nearest ancestor directory holding a manifest of its own ecosystem: `package.json` names JavaScript and TypeScript packages, `pyproject.toml` and `setup.py` name Python packages, and `pubspec.yaml` names Dart packages. Files of other languages ignore manifests. Without such an ancestor a Rust file under `crates/` groups by `crates/<name>` while any other Rust file forms the empty package; a Go file groups by its parent directory; files in other languages group by the top-level directory; a root-level file forms the empty package. Only manifests at or below the project root count, so the same file can key differently under a narrower `--root`. A manifest hidden by `project.exclude` or `project.data_globs` does not define a package. Non-source manifests do not count as skipped files. Manifest files stay in the lint set, so `setup.py` is still linted as Python, and a cached run re-stamps the key when a manifest appears or disappears.

For a Dart `package:` export, Sloplint checks the package name in the nearest `pubspec.yaml` on each scan. A conditional export only counts as a chain if every branch re-exports from a local barrel. Sloplint does not assume a target platform.

For Java, `slop/barrel-file` follows `module-info.java` files that contain only `requires transitive` directives, including `requires static transitive`. The module name must match exactly one directory in the path, as in `mods/app.api/src/main/java/module-info.java`. Sloplint replaces that directory name to find the next descriptor. It skips open modules and descriptors with other directives.

For Rust, `slop/barrel-file` follows named `pub use super::` re-exports through a unique parent module. It starts at `lib.rs` or `main.rs` and follows sibling source files or explicit, literal `#[path]` declarations. It does not infer a Cargo target or evaluate `cfg`.

For Swift, the rule follows a lone `@_exported import` through direct local dependencies in a literal SwiftPM 6 manifest. Each target must specify a path and one source file. Sloplint reads `Package.swift` without running it.

## Precision

A finding is true when a senior reviewer would ask for a change. The original 27 rules were measured on the same 15 corpora of real open-source code: a sample of their findings was counted as true, noise, or wrong. A rule stays on at `standard` only when at least 80 percent of its sampled findings are true after tightening. A rule below that bar is `Off` at minimal, basic, and standard and runs only at strict, at `info` with `low` confidence. `--min-confidence` and `--fail-on` decide what gates. Counts below are the pre-tightening samples from the per-rule reports.

`complexity/function-length`, `complexity/param-count`, `slop/comment-noise`, `slop/commented-out-code`, `slop/debug-leftover`, `slop/deferral-comment`, `slop/hedging-comment`, `slop/not-implemented-stub`, `slop/redundant-else`, `slop/step-comment`, `agent/disabled-test`, `agent/no-sleep-in-tests` and `agent/unexplained-suppression` have not yet been sampled on those corpora. All thirteen stay off through standard and report only `info` with `low` confidence at strict. Their regression fixtures establish behavior, not corpus precision.

| Rule | Sampled | True | Noise | Wrong |
|---|---|---|---|---|
| complexity/boolean-params | 43 | 7 | 28 | 8 |
| complexity/cognitive-depth | 43 | 12 | 29 | 2 |
| complexity/import-fan-out | 41 | 7 | 30 | 4 |
| complexity/mutable-span | 56 | 0 | 52 | 4 |
| complexity/nesting-depth | 45 | 6 | 37 | 2 |
| grep/contiguous-log-literal | 41 | 7 | 24 | 10 |
| grep/generic-name | 5 | 0 | 5 | 0 |
| grep/homonym-definitions | 8 | 0 | 5 | 3 |
| grep/multiline-argument | 42 | 1 | 39 | 2 |
| grep/no-dynamic-symbol | 42 | 4 | 38 | 0 |
| grep/no-rename-import | 128 | 0 | 55 | 73 |
| grep/no-wildcard-import | 43 | 1 | 39 | 3 |
| slop/barrel-file | 1 | 0 | 1 | 0 |
| slop/echo-comment | 45 | 6 | 38 | 1 |
| slop/field-copy | 2 | 0 | 1 | 1 |
| slop/passthrough-wrapper | 42 | 0 | 20 | 22 |
| slop/single-impl-abstraction | 32 | 0 | 31 | 1 |
| slop/zombie-catch | 51 | 1 | 50 | 0 |
| agent/ambient-global-state | 48 | 0 | 32 | 16 |
| agent/catch-all-match | 50 | 4 | 46 | 0 |
| agent/colocated-tests | 42 | 0 | 33 | 9 |
| agent/explicit-boundary-types | 2 | 0 | 2 | 0 |
| agent/file-token-budget | 42 | 10 | 32 | 0 |
| agent/informative-assertions | 44 | 2 | 39 | 3 |
| agent/stringly-api | 65 | 4 | 55 | 5 |
| agent/typed-error-boundary | 0 | 0 | 0 | 0 |
| agent/unique-patch-anchors | 42 | 1 | 41 | 0 |

`grep/no-rename-import` (0 of 128) and `agent/colocated-tests` (0 of 42) run only at strict, at `info` with `low` confidence. `slop/zombie-catch` (1 of 51) runs only at strict, at `info` with `low` confidence. Zero-true tightenings are redefined predicates and are re-sampled; a re-sample below 80 percent true flips the rule to `Off` or `info` without further review.

## Language applicability

Language applicability is separate from severity. The exclusions below apply in
all strictness profiles and remain in effect when a rule is explicitly enabled.
They avoid applying procedural conventions to proof statements, specification
models, or language idioms that the available syntax facts cannot judge reliably.
The rule reference also identifies predicates that apply only to certain languages.

| Language | Excluded rules |
|---|---|
| Alloy | `complexity/cognitive-depth`, `complexity/function-length`, `complexity/nesting-depth`, `grep/homonym-definitions`, `slop/passthrough-wrapper`, `agent/colocated-tests`, `agent/unique-patch-anchors` |
| Dafny | `complexity/mutable-span`, `grep/homonym-definitions`, `agent/colocated-tests`, `agent/stringly-api` |
| Go | `agent/catch-all-match` |
| Lean | `grep/contiguous-log-literal`, `grep/no-wildcard-import`, `agent/catch-all-match`, `agent/stringly-api` |
| LoGOs | `grep/homonym-definitions`, `slop/passthrough-wrapper`, `agent/ambient-global-state` |
| Nim | `grep/homonym-definitions`, `grep/no-wildcard-import` |
| Quint | `complexity/cognitive-depth`, `complexity/function-length`, `complexity/nesting-depth`, `grep/no-rename-import`, `grep/no-wildcard-import`, `agent/ambient-global-state`, `agent/unique-patch-anchors` |
| Racket | `slop/echo-comment`, `agent/file-token-budget` |
| TLA+ | `complexity/cognitive-depth`, `complexity/function-length`, `complexity/nesting-depth`, `grep/contiguous-log-literal`, `grep/generic-name`, `grep/homonym-definitions`, `slop/echo-comment`, `agent/colocated-tests`, `agent/unique-patch-anchors` |

For LoGOs, `agent/catch-all-match` checks type switches on a named parameter of a closed union declared in the same file. It skips open interfaces and switch expressions.

LoGOs also uses minimum mutable-span cut points of 30/45/60/90 lines and at
least five repetitions for `agent/unique-patch-anchors`, including when a lower
threshold is configured. Dafny `print` statements remain ordinary calls rather
than log-message evidence.

## Rule reference

Role shifts lower findings by role (K = keep, L1 = lower one rung, L2 = lower two rungs, O = off):

| Rule | minimal | basic | standard | strict | conf | entry | test | support | bench | example | Predicate |
|---|---|---|---|---|---|---|---|---|---|---|---|
| complexity/cognitive-depth | Off | Off | Off | info | low | K | L1 | K | L1 | K | Scores if/loop/catch with depth weight; flags iff score >= cut and max depth >= 2; JS and TS closures bound to a name score as their own function, and unbound callbacks score as unnamed functions |
| complexity/nesting-depth | Off | Off | Off | info | low | K | L1 | K | L1 | K | Flags control nesting depth >= cut; JS and TS closures bound to a name score as their own function, and unbound callbacks score as unnamed functions |
| complexity/function-length | Off | Off | Off | info | low | K | L1 | K | L1 | K | Counts the code lines of a function body, from the line where the body starts to the last line of the function; flags iff the count >= cut. Signature lines above the body, blank lines, own-line comments, a leading Python or Starlark docstring and the lines of nested functions that span more than one line do not count. The strict cuts are 80/120/200/300 |
| complexity/mutable-span | Off | Off | Off | info | low | K | L1 | K | O | L1 | Flags bindings written on 2+ lines spanning >= cut lines. Writes count on the innermost binding of a name. In Logos the cutoffs rise to at least 30/45/60/90 lines |
| complexity/boolean-params | Off | Off | Off | info | low | L1 | O | L1 | O | O | Flags exported functions with at least two boolean or boolean-defaulted parameters. Local Rust and TypeScript aliases count unless a nearer declaration shadows the name. Skips variadic and keyword-only parameters and overloads. |
| complexity/param-count | Off | Off | Off | info | low | K | L1 | K | L1 | K | Flags a named function that declares >= cut parameters. The receiver, keyword-only parameters and a `**kwargs` parameter do not count. Silent for overrides and other forced signatures, for overloads, for unnamed callbacks, and for a declaration without a body unless it is a trait or interface item. That covers Kotlin primary constructors and record headers. The names one Rust pattern binds count as one parameter. Required Rust trait methods and Go interface methods are not function facts, so they are not checked. The strict cuts are 8/10/13/18 |
| complexity/import-fan-out | Off | Off | minor | major | medium | L1 | L1 | K | L1 | L1 | Counts distinct third-party package roots of module-scope imports; barrel reexport-only files skipped |
| grep/contiguous-log-literal | Off | Off | Off | info | low | K | O | L1 | O | O | Flags message-bearing log calls with missing, dynamic, or short static messages; a literal, template, interpolation, or concatenation passes only when its longest static run reaches 8 chars. In Bash, option words such as `-n` are arguments like any other word |
| grep/generic-name | Off | Off | minor | minor | low | L1 | O | K | O | O | Flags exported fns named from the generic denylist |
| grep/homonym-definitions | Off | Off | Off | info | low | K | O | K | O | O | Flags free fn or type names defined in >= 8 files (5 strict) of one package; definition sites in test, bench or example code are not counted |
| grep/multiline-argument | Off | Off | Off | info | low | K | O | L1 | O | O | Strict-only: flags collection args spanning >= 15 lines outside tests, generated files, and binding initializers |
| grep/no-dynamic-symbol | Off | Off | Off | info | low | K | L1 | K | L1 | K | Flags runtime-built symbols except proxy forwarding and string module imports. In Python, JS, TS and Starlark a lookup inside a loop over an inline literal list of strings is exempt. A same-named local routine is not a runtime lookup. Rust `paste!` needs an identifier splice. |
| grep/no-rename-import | Off | Off | Off | info | low | K | L1 | K | L1 | K | Flags `import x as y` renames |
| grep/no-wildcard-import | Off | Off | Off | info | low | K | O | L1 | O | L1 | Flags imports that open names in non-test module scope, including unqualified Alloy `open`, anonymous TLA+ `INSTANCE` and `LOCAL INSTANCE`. Exempts same-file children and Rust globs from `self`, `prelude` or a `*_prelude` module |
| slop/barrel-file | Off | Off | minor | minor | low | K | O | K | O | O | Flags barrels re-exporting from another barrel with resolvable local candidates. This includes quoted local C header chains and Bash source chains anchored to the current script. |
| slop/comment-noise | Off | Off | Off | info | low | K | O | K | O | O | Matches unnumbered comments against recognizable patterns for the immediately following operation, comparing normalized words. Also flags bare placeholders such as TODO or FIXME, markers that stand in for omitted code such as `... rest of the code`, empty lead-ins and ornamental dividers. Reports a multiline banner once at its opening frame. Declaration echoes belong to slop/echo-comment |
| slop/commented-out-code | Off | Off | Off | info | low | K | O | K | O | O | Flags an own-line comment block in which every line reads as code and at least one line is a full statement: a call, an assignment, or a line that ends with `;` after a call or assignment. Brace and continuation lines may fill the rest. Silent for doc comments, for blocks with a prose or protected line such as `Example:`, and for lines with `...` or a URL |
| slop/debug-leftover | Off | Off | Off | info | low | K | K | K | K | O | Flags three kinds of call left from debugging, each matched by its exact name. A debugger call: Rust `dbg!`, Python `breakpoint()` and `pdb.set_trace()`, Ruby `binding.pry` and `binding.irb`, PHP `var_dump()` and `dd()`, Go `spew.Dump()` and `runtime.Breakpoint()`, C# `Debugger.Break()` and Dart `debugger()`. A Java, Kotlin or Scala `printStackTrace()` without arguments, only in library code and outside an entry point. A console print whose first string literal opens with a debug marker such as `DEBUG:`, `[DEBUG]` or `debug:`, in Rust, TypeScript, JavaScript, Python, Go, Java, Kotlin, Scala, C#, Ruby, Swift and Dart. Silent for a marked print inside a function named for logging such as `debug` or `writeLog`, and for logging calls such as Go `log.Printf`, where the marker is a hand-made log level. A JavaScript `debugger` statement is not a call and is not checked |
| slop/deferral-comment | Off | Off | Off | info | low | K | O | K | O | O | Flags an own-line comment that opens a sentence with `For now` or contains a fixed deferral phrase such as `in a real implementation`, `simplified version` or `replace this with`. Reports once per comment block. Silent when the block links an issue (`#123`, `ABC-123` or a URL) or when the line quotes text |
| slop/echo-comment | Off | Off | minor | minor | medium | K | L1 | K | L1 | K | Flags comments whose stemmed word set exactly equals the function name set |
| slop/field-copy | Off | Off | minor | minor | low | K | O | L1 | O | L1 | Flags constructions copying >= 6 fields (4 strict) from one source; method callees, kwargs bags, same-type rebuilds, and copies from the own receiver are excluded. In Java, a `new` expression counts when every argument is a field or a no-argument method of one variable |
| slop/hedging-comment | Off | Off | Off | info | low | K | O | K | O | O | Flags an own-line comment that contains a fixed phrase of doubt about the code, such as `this should work`, `hopefully this`, `seems to work` or `adjust as needed`. Reports once per comment block. Silent when the line quotes text. General reasoning such as `I think` or `in theory` is not matched |
| slop/not-implemented-stub | Off | Off | Off | info | low | K | O | O | O | O | Flags a function whose body is a single statement of at most three lines that only says the work is missing. The statement is a `throw` or `raise` whose error name or message says `not implemented`, `unimplemented` or `not supported yet`, or whose message starts with `TODO`. It can also be a call such as `todo!()`, `TODO()` or `unimplemented!()`, a call with such a message, `???`, or a `return` whose last value is a call that takes only such a message. Own-line comments and a leading docstring are not statements. Silent for trait and interface default methods, for a function named for the phrase, for a Python or Ruby method that raises the bare error class, and for a call that only constructs a value |
| slop/passthrough-wrapper | Off | Off | Off | info | low | K | O | K | O | L1 | Flags sole-call wrappers to simple-path callees outside the receiver, params, deprecated, trait, test, and referenced uses. The receiver includes `self`, `this`, `cls`, `super`, `base`, `parent`, `static`, and the Go named receiver |
| slop/redundant-else | Off | Off | Off | info | low | K | K | K | K | K | Flags a nonempty else after a direct terminal statement; skips decision chains, binding scopes, and control contexts that prevent safe dedenting. Rust requires discarded statements with a plain identifier condition and explicitly terminated alternative expressions; see [language limits](docs/just-good-practices.md) |
| slop/single-impl-abstraction | Off | Off | minor | minor | medium | K | O | K | O | O | Flags private traits or interfaces with exactly one concrete same-package implementation. In Objective-C, the protocol, adopter and implementation must belong to the same implementation file. A second adopter or an implemented subclass in the package rules out the finding. In Racket, the interface must be private to its module. For Lean type classes, Sloplint requires an explicit instance in the same file and a matching namespace. Additional instances, deriving clauses or subclasses can suppress the finding. In Dafny, a hidden trait needs one direct concrete class in the same module. A subtrait or another adopter prevents the finding. In LoGOs, a private property interface needs one explicit, non-generic struct with matching fields or accessors in the package. Embedded interfaces can suppress the finding. Ordinary Go method sets do not establish an explicit implementation. Go needs a blank-identifier assertion and a unique receiver for the private interface methods. A type alias, an embedded field or a build constraint makes that proof uncertain. OCaml needs a local module type and an explicit structure ascription in the same let scope. Skipped source files prevent a reliable count in the affected package |
| slop/step-comment | Off | Off | Off | info | low | K | O | K | O | O | Reports once per function at the earliest own-line heading that starts an increasing sequence of at least two headings separated by code. Markers must follow the same pattern, with matching labels (ignoring Unicode case) or none. Accepts one or two ASCII digits, A through Z, Roman I through XCIX and a fixed set of English markers: Zero through Ten, First through Tenth, Next, Then and Finally. Filters common decimals, bit widths, units and version fragments. Headings without intervening code form a list, even across blank lines. A suppression is not a list introduction |
| slop/zombie-catch | Off | Off | Off | info | low | K | L1 | K | L1 | K | Strict-only: flags empty handlers at Info; log-and-rethrow arms reported, bare rethrows dropped |
| agent/ambient-global-state | Off | Off | Off | info | low | O | O | L1 | O | O | Flags package mutables assigned in functions, environment writes, and environment reads in functions that also write globals; a write to a shadowing local or parameter is not reported. In R, `<<-` and `->>` in a function count as global writes, and `options()` does not count as an environment write. Starlark counts writes to a module container by functions called during module evaluation. |
| agent/catch-all-match | Off | Off | Off | info | low | K | L1 | K | L1 | L1 | Flags bare wildcards on Ident, Field, or Path scrutinees with no Some, None, Ok, or Err sibling. In Java and Kotlin, type patterns do not count as enum-like siblings |
| agent/colocated-tests | Off | Off | Off | info | low | O | O | O | O | O | Strict-only: stays silent when a language has no test evidence; flags library files with public functions when no same-language test in the package covers them and no same-language test import covers the file; package is the nearest manifest dir of its own ecosystem, else `crates/<name>` for Rust under `crates/`, the empty package for other Rust files, the parent directory for Go, or the top-level directory for other languages; import keys use the last 4 segments (2 or more, single segment only for a top-level module; Python `src/` roots map to the package); relative imports resolve against the importing file; `@/` and `~/` map to `src/`, `@scope/` stays scoped, Java wildcards and non-suffix Go module prefixes do not cover; `-`/`_` match. A Rust test import of `crate::Name`, or of `<name>::Name` for a crate under `crates/<name>`, that names no module covers the root file of that crate when the root defines `Name`, else the module the root re-exports `Name` from, else each module the root glob re-exports, else the root. A test in the same package that exercises a module without sharing its name or importing it does not count as coverage |
| agent/disabled-test | Off | Off | Off | info | low | O | K | K | O | O | Flags a test that is switched off with no reason, only in test or support roles. Covers `it.skip`, `test.skip`, `describe.skip` and `x`-prefixed calls such as `xit` in TypeScript and JavaScript, `x`-prefixed Kotest calls in Kotlin, `x`-prefixed RSpec calls in Ruby, `@Disabled` and `@Ignore` on a test in Java and Kotlin, and `#[ignore]` on a test in Rust. A reason argument, a skip condition, or a comment right above or after the switch counts as the reason |
| agent/explicit-boundary-types | Off | minor | minor | minor | medium | L1 | O | L1 | O | O | Checks exported functions in TypeScript, Python, Kotlin, Scala, Dart, PHP, Quint and Typed Racket for missing annotations. This also covers Objective-C method definitions, OCaml functions without a companion interface, and Ruby methods in strict or strong Sorbet scopes that extend `T::Sig`. Also checks default-inferred parameters in exported Nim routines and untyped parameters of exported PowerShell module functions. |
| agent/file-token-budget | Off | Off | Off | info | low | K | O | O | L1 | L1 | Strict-only: flags files with >= 600 lines outside inline test regions; generated files skipped |
| agent/informative-assertions | Off | Off | Off | info | low | K | K | K | O | L1 | Flags bare-name or top ==/!= asserts (Rust), Name or Attr (Python), and bool-literal True/False (Go) |
| agent/no-sleep-in-tests | Off | Off | Off | info | low | O | K | K | O | O | Flags [recognized sleep calls](docs/just-good-practices.md#wait-for-completion-in-tests) only in test or support roles; excludes known zero delays, ambiguous bindings, and recognized Go synctest callbacks. Duration and alias handling follow each runtime; see [language limits](docs/just-good-practices.md) |
| agent/stringly-api | Off | Off | Off | info | low | L1 | O | L1 | O | O | Flags runs of >= 3 same-kind stringly params (4 to deny); runs break on kind change or defaulted params. In JavaScript a complete set of explicit JSDoc parameter types can establish a run. |
| agent/typed-error-boundary | Off | Off | Off | info | low | O | O | O | O | O | Flags broad errors in public signatures. Checks Rust error types, Zig error sets, Swift throws, Java Exception or Throwable, Nim raises clauses, OCaml result error slots, and Scala Either left types. For TypeScript and TSX, a local union must place the broad Error argument in the error field of its unsuccessful branch. |
| agent/unexplained-suppression | Off | Off | Off | info | low | K | L1 | K | O | O | Flags an own-line comment that silences a linter or type checker and gives no reason. Recognizes `@ts-ignore`, `@ts-expect-error`, `@ts-nocheck`, `eslint-disable`, `eslint-disable-next-line`, `biome-ignore` with its `-all` and `-start` forms, `noinspection`, `nolint`, `nosec`, `noqa`, the clang-tidy `NOLINT` family, `rubocop:disable` and `rubocop:todo`, `swiftlint:disable`, `shellcheck disable`, `mypy: ignore-errors`, `pyright: ignore`, `pylint: disable`, `ruff: noqa`, `flake8: noqa`, `type: ignore` in Python, and `ignore:` and `ignore_for_file:` in Dart. A reason is text after the directive for TypeScript and clang-tidy, after the colon for Biome, and after `--`, `-`, `//` or `#` for the others. An ordinary comment line next to the directive also counts. Three letters in a row or one letter outside ASCII make a reason, so an error code or the `<explanation>` slot does not. One finding per run of adjacent comments. Trailing comments, comments inside a type declaration or a function signature, and attributes such as `@SuppressWarnings` or `#[allow]` are not checked |
| agent/unique-patch-anchors | Off | Off | Off | info | low | K | L1 | K | L1 | K | Flags 8-line (6 strict) blocks repeated >= 3 times inside function bodies. Each window needs 3 lines of at least 8 non-space characters; an explicit `window = 2` needs both of its lines, so it can now report two-line blocks where it used to report nothing. In Logos the minimum rises to 5 repeats |
| meta/parse-error | minor | minor | minor | minor | high | K | K | K | K | K | Syntax errors, partial parse recovery, and parse-budget timeouts |
| meta/custom-cap | major | major | major | major | high | K | K | K | K | K | Custom-query hits over the per-file work cap; results are partial |
| meta/invalid-suppression | major | major | major | major | high | K | K | K | K | K | Suppression directives that name unknown rules or lack a reason |
| meta/unused-suppression | minor | minor | minor | minor | high | K | K | K | K | K | Suppression directives that match nothing |
| custom/* | spec | spec | spec | spec | spec | K | K | K | K | K | Tree-sitter queries from configuration with per-rule severity |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for building, testing, adding rules, and commit conventions.

The repository lints itself: CI runs `sloplint check crates --format agent --strictness standard --mode threshold --fail-on minor` from the release binary. Run the same command locally before opening a pull request.

## License

Apache-2.0; see [LICENSE](LICENSE).

The Nim grammar under `vendor/tree-sitter-nim` is MPL-2.0 and is compiled into the binary. Its source ships in this repository at that path.
