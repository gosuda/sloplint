# Sloplint stabilization review

[Reviewed revision 7e64618](https://github.com/gosuda/sloplint/commit/7e6461835d90a62b37b6890ade6237a013daa5b4) · 21 December 2026 · Linux x86-64 · Rust 1.100.0

**Protect existing files first.** A JSON report from `sloplint check` can pass the test for replacing a baseline. A broken configuration in a nested package can also send a baseline write to its parent project. Fix those two paths before changing the snapshot format. Next, keep gates consistent when users change rule selectors.

This review links 49 proposals to 41 issues. Related proposals share an issue when one implementation and its regression tests address both. The review changes no product behavior. The observations include documented limitations and proposed policy changes. The priority reflects the consequence of each scenario. Frequency in production is unknown.

[PR #191](https://github.com/gosuda/sloplint/pull/191) proposes the two baseline write fixes. Follow with [#192](https://github.com/gosuda/sloplint/issues/192) to keep incomplete analysis out of snapshots. [PR #201](https://github.com/gosuda/sloplint/pull/201) addresses C++ grammar rebuilds independently.

## Where to start

| Order | Change | Evidence on the reviewed revision | Acceptance |
|---|---|---|---|
| 1 | [B1 · Refuse unrelated JSON](02-ratchet.md) | `baseline` replaced a check report and returned 0. | Return 2 and preserve every byte. |
| 2 | [D3 · Stop at a broken package config](01-discovery.md) | An implicit run wrote two entries to the parent’s `outer.json`. | Name the package config, return 3 and leave the parent untouched. |
| 3 | [B2 · Preserve both depth results](02-ratchet.md) | Adding an Info rule changed a Major failure to a pass. A narrow ratchet then failed on unchanged code. | Both threshold checks fail. The unchanged ratchet passes. |
| 4 | [D5 · Normalize custom rule paths](01-discovery.md) | Prefixing a rule file or glob with `./` removed a Major finding. | All four spellings load the rule once. |
| 5 | [C1 · Preserve query caps](03-config.md) and [B3 · Track the owner](02-ratchet.md) | A selected query returned 1,024 of 1,025 hits and passed. A cap on one query could hide a cap on another. | The selected query retains its cap. A different capped query creates new debt. |
| 6 | [C2 and C3 · Validate compiled queries](03-config.md) | A misspelled predicate matched both calls. Two anchors put the message and location on different tokens. | Reject unsupported predicates and ambiguous locations at configuration time. |
| 7 | [REL-1 and REL-2 · Verify release state](06-release.md) | A local installer accepted the wrong version. A simulated publish included an unexpected asset. | Preserve the installation and keep the changed draft unpublished. |

## Full review

P1 covers wrong writes, incorrect gate results and release decisions. P2 covers bounded work, more precise analysis, reproducibility and explicit policy extensions. P3 covers contract clarity and test portability. Each detail file gives the source, a test case and a proposed change. IDs are local to this review.

| Area | P1 | P2 | P3 | What the remaining work addresses |
|---|---:|---:|---:|---|
| [Discovery and scope](01-discovery.md) | 3 | 3 | 1 | Direct symlinks, native filename bytes, nested comments, ignore errors and glob semantics. |
| [Baselines and cache](02-ratchet.md) | 4 | 3 | 0 | Incomplete analysis, self-inclusion, bounded snapshot construction and concurrent shard writers. |
| [Configuration and queries](03-config.md) | 3 | 3 | 1 | External rules, grammar variants, eligibility, effective settings and partial thresholds. |
| [Built-in rules](04-rules.md) | 3 | 4 | 0 | Test regions, Rust imports, Go copies, repeated blocks and PHP return expressions. |
| [Parsing and adapters](05-parsing.md) | 2 | 4 | 0 | Lean normalization and recovery, Rust binding scopes and destructuring, Python target order. |
| [Build, releases and CI](06-release.md) | 3 | 4 | 1 | Grammar rebuilds, package versions, archive contents, destination collisions, Rust targets and local socket fixtures. |
| [Reports and worker limits](07-output.md) | 1 | 6 | 0 | Clipped source identity, worsening grades, suppression audits, filenames, gate evidence, cache hashing and stale snippets. |
| **Total** | **19** | **27** | **3** | **49 proposals** |

## Implementation order

**Keep data intact.** Resolve the intended project before validating a destination. Run replacement checks before staging bytes. For B4, propagate incomplete analysis to the recording boundary even if the corresponding diagnostic is disabled. Keep ordinary check behavior separate.

**Separate identity from display.** Apply source suppressions before assigning identities. Match baseline entries and evaluate eligible results before compressing overlapping diagnostics for display. Share the owner information needed by B3 and C1. Review B2, B3 and O1 together so users need at most one snapshot migration. Preserve v1 reading and document any unavoidable refresh. O2 is a separate opt-in policy decision.

**Repair facts at their source.** Preserve spans through recovery and role assignment. Test Rust imports and writes at the adapter boundary before changing any cross-language rule. For defaults, keep the existing precision threshold. Each tightening needs a positive case and a near miss for every affected language.

**Run release checks independently.** Validate package versions before tagging. Compare packed executables against the builds before upload. Validate the complete draft again before publication. Test the installers against the resulting artifacts on runnable targets. No live release was used in this review.

## Reproduce the evidence

Use a Linux checkout of the reviewed revision with the review directory present, the pinned Rust toolchain, a C/C++ compiler, Bash 4.4 or later, Git, GNU core utilities and jq. From the repository root run the following commands.

```bash
cargo build --locked -p sloplint
binary="$PWD/target/debug/sloplint"
cd research/stabilization-2026-12-21
bash replay-discovery.sh "$binary"
sh replay-ratchet.sh "$binary"
bash replay-config.sh "$binary"
bash replay-rules.sh "$binary"
bash replay.sh "$binary"
bash measure-threads.sh "$binary"
```

The scripts create temporary projects. They never record a baseline in the repository. The discovery script also uses temporary Git indexes. The thread sampler uses Linux `/proc`. Counts vary with sampling. Set `JOBS=4` for a second discovery run.

The default runs describe existing behavior. The ratchet script checks observed statuses on the pinned revision and stops when they change. Run `bash replay-rules.sh "$binary" --verify` separately to check proposed rule behavior. It intentionally returns 1 on the reviewed revision. Port the cases to the normal Rust suites as each change lands.

**Evidence boundaries.** The CLI exercises 33 proposals, including behaviors that need a policy decision. S3 through S6 and O7 use focused Rust probes. REL-1 through REL-6 use local release fixtures and test doubles. REL-7 records a local fixture setup failure. B7 uses a controlled filesystem interleaving. B4 uses fault injection. B6 relies on source inspection. REL-8 combines a reduced fixture with full grammar builds. No timings or defect rates are extrapolated to other machines or corpora. Windows and macOS runtime behavior remains unverified here.

Keep the existing workspace tests and release checks as independent controls. On this host the socket fixtures described in REL-7 require a capable runner. The earlier [coverage study](../technical-sloplint-coverage-2026-12-13.md) explains why positive examples and near misses should be paired.
