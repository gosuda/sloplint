# Baselines, ratchet gates and the per-user cache

I ran the debug CLI from commit `7e64618` on Linux in fresh temporary projects with `--no-cache --jobs 1`. B1, B2, B3 and B5 reproduced. B4 uses a separate instrumented build. B6 is a source review. B7 includes a separate Linux filesystem experiment. Run `sh replay-ratchet.sh /path/to/sloplint` from this directory to repeat the CLI cases.

## B1 · P1 · Refuse to overwrite reports that contain foreign fields · [#176](https://github.com/gosuda/sloplint/issues/176)

Sloplint can mistake its own JSON check report for a baseline. [main.rs L278–296](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/main.rs#L278-L296) writes `version` and `findings` plus detailed fields such as `rules` and `summary`. The [write contract](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/README.md#L180-L182) says that `baseline` preserves unrelated files. Yet [store.rs L107–129](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/store.rs#L107-L129) uses the ordinary read parser to authorize replacement. The derived document and entry decoders in [baseline.rs L22–35](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/baseline.rs#L22-L35) and [baseline.rs L55–62](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/baseline.rs#L55-L62) accept unknown fields. The writer in [baseline.rs L220–230](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/baseline.rs#L220-L230) discards them.

**Test.** In a fresh temporary project, set `project.baseline` to `report.json` and put `pub fn handle(flag: bool) {}` in `ledger.rs`. Run `sloplint check --format json > report.json` and then `sloplint baseline --no-cache`. The writer exited 0 and discarded the original summary, locations and remediation text. Require exit 2, the original bytes, and no temporary file. Extend the [plain-text refusal test](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/optin_writes.rs#L249-L287) with this case and with an extra field inside an otherwise valid entry. Keep positive cases for actual v1 snapshots, including a BOM and omitted `skipped`.

**Change.** Require a recognized schema before replacement. Keep [permissive read compatibility](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/io_and_cache/baseline.rs#L87-L110) for older snapshots. Reuse the capped decoder with a strict write mode that checks unknown keys at every level. Add a producer identifier when the format next changes. Exact lookalikes of a legacy empty snapshot remain indistinguishable, so document that limit.

## B2 · P1 · Preserve gate severity and baseline identities when depth rules overlap · [#178](https://github.com/gosuda/sloplint/issues/178)

Both depth rules use the same function position. [The documented preference](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/README.md#L243-L245) gives cognitive depth priority. [ruleset.rs L142–166](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/ruleset.rs#L142-L166) removes nesting before fingerprinting in [pipeline.rs L453–470](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline.rs#L453-L470). This also changes what reaches the baseline and gate in [lib.rs L197–205](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/lib.rs#L197-L205) and [lib.rs L225–237](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/lib.rs#L225-L237). The existing [test for a single selector](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/ruleset_tests.rs#L206-L241) deliberately restores nesting when cognitive depth is absent.

**Test.** Put `fn settle(n: u32) { if n > 1 { if n > 2 { if n > 3 { return; } } } }` in `src/ledger.rs`. Use these settings in `sloplint.toml`.

```toml
[project]
strictness = "strict"
fail_on = "major"
min_confidence = "low"

[rules."complexity/cognitive-depth"]
level = "info"
minor_at = 1
major_at = 2
critical_at = 20
blocker_at = 30

[rules."complexity/nesting-depth"]
level = "major"
minor_at = 1
major_at = 2
critical_at = 20
blocker_at = 30
```

Run these commands from the project root. The selectors isolate the two rules.

```sh
sloplint check --rule complexity/nesting-depth
sloplint check --rule complexity/nesting-depth --rule complexity/cognitive-depth
sloplint baseline
sloplint check --mode ratchet --rule complexity/nesting-depth
```

The commands returned `1, 0, 0, 1`. I measured a nesting depth of 3 and a cognitive score of 5. Adding the weaker finding hides the Major finding, and selecting nesting alone exposes unchanged debt. Require `1, 1, 0, 0`. After adding another qualifying function with a different name, require one new nesting finding. Repeat with either rule suppressed and with both findings at Info.

**Change.** Apply source suppressions first. Assign identities and record or match both surviving rule results before collapsing duplicates for display. Keep the stronger eligible finding. Prefer cognitive depth on a tie, and retain both if neither dominates in severity and confidence. Update the documented preference and define the summary counters for paired results. Existing snapshots that lack the second identity need a documented refresh. Do not infer a nesting match from an old cognitive finding alone.

## B3 · P1 · Identify the custom query that hit its cap · [#180](https://github.com/gosuda/sloplint/issues/180)

[ruleset.rs L241–266](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/ruleset.rs#L241-L266) gives every capped query the same `meta/custom-cap` rule and the same first-line anchor. Only the message names the query. The assignment in [baseline.rs L250–278](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/baseline.rs#L250-L278) groups by rule, path and normalized context, then numbers occurrences. A cap on one query can therefore absorb a new cap on a different query. This matters because [partial custom results normally fail the Major gate](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/README.md#L124).

**Observed query change.** I configured two Minor Rust rules `custom/a` and `custom/b` with queries `((line_comment) @match (#match? @match "^// mark-a"))` and the corresponding `mark-b` variant. I put `fn settle() {}` on line one of `ledger.rs`, followed by 1,025 lines of `// mark-a`. I ran `sloplint baseline` and then changed those comments to `// mark-b`. With the same configuration, `sloplint check --rule meta/custom-cap` reported a Major cap on B and exited 1. Adding `--mode ratchet` gave exit 0 with `baselined=1 stale=0`.

**Test.** Configure two eligible rules, `custom/a` and `custom/b`. Call `RuleSet::custom_caps` on identical file facts with `["custom/a"]`, then `["custom/b"]`. Fingerprint each batch separately. Build a baseline from the first and filter the second. Both batches currently start with occurrence zero on the same context. Require one new finding for B, zero matches and one stale entry for A. With both queries capped, swapping configuration order must keep identities stable.

**Change.** Carry the causal rule ID as a typed part of the finding's identity through cache serialization. Scope occurrence counts to it. Keep the public rule name and avoid depending on message text. Invalidate incompatible cache entries and document a one-time refresh for legacy cap records whose owner cannot be recovered. Leave unrelated fingerprints unchanged.

## B4 · P1 · Keep transient analysis failures out of saved snapshots · [#192](https://github.com/gosuda/sloplint/issues/192)

[pipeline.rs L325–338](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline.rs#L325-L338) already excludes timed-out analyses from the cache. The baseline path in [lib.rs L178–206](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/lib.rs#L178-L206) still records the merged findings, even after a timeout left a file without facts. A similar issue occurs when a world finding needs source context and the reread fails or returns a changed file. [pipeline.rs L421–440](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline.rs#L421-L440) leaves the context pending, then [pipeline.rs L447–470](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline.rs#L447-L470) assigns a fingerprint using empty text. Both paths can replace a complete snapshot with one that cannot be reproduced on the next successful run.

**Controlled reproduction.** I forced the existing timeout result for `slow.rs` in an isolated build. Recording replaced its `grep/generic-name` entry with `meta/parse-error`. Turning the diagnostic off produced an empty baseline. Both writes returned 0. In a separate five-file fixture I changed `a.rs` just before the context read. Recording again returned 0. Restoring the source caused the ratchet to report one new and one stale entry. Stable retries restored the original snapshot bytes in all three cases. [Issue #192](https://github.com/gosuda/sloplint/issues/192) describes the injection points and controls.

**Test.** Start with a known baseline. Reuse the [injected timeout](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline/timeout_tests.rs#L54-L85) and [changed-source fixture](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline.rs#L580-L606). Each recording attempt must name the affected path, exit nonzero and preserve the old bytes. Test the timeout with `meta/parse-error` disabled too. A stable retry must record normally. A genuine, reproducible syntax error and a file-wide finding with intentionally empty context remain valid.

**Change.** Check the timeout flag before merge consumes the file outputs. Check `context_pending` on surviving site findings before recording. Return a typed incomplete-analysis error for either condition. Preserve the existing diagnostic and retry behavior for ordinary `check`.

## B5 · P2 · Stop the baseline from changing its own input set · [#193](https://github.com/gosuda/sloplint/issues/193)

The [repeatability guarantee](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/README.md#L194-L204) breaks when the output path doubles as a source or package manifest. [discover.rs L91–129](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/discover.rs#L91-L129) collects both before the writer resolves its destination in [lib.rs L203–209](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/lib.rs#L203-L209). In particular, [discover.rs L174–189](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/discover.rs#L174-L189) and [globs.rs L77–78](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/config/globs.rs#L77-L78) classify Rust files under `testdata` as skipped.

**Test.** Create an empty `testdata/` directory and set `project.baseline = "testdata/ledger.rs"` in a fresh project. Run `sloplint baseline`, `sloplint check --mode ratchet --fail-on-skipped` and `sloplint baseline` again. The first snapshot had no skipped path. The check exited 1 and reported `testdata/ledger.rs (data)`. The second snapshot included the ledger in `skipped`, changing the output bytes. This requires no parser behavior.

**Change.** Before creating or replacing a snapshot, use the existing filename and manifest classifiers on the resolved destination. Refuse a source, a counted skip or a package marker with a configuration error that names the conflicting role. Keep unrelated legitimate sources visible to discovery. Require exit 2 and no write for the example and for a missing `package.json` destination. A neutral path such as `testdata/ledger.json` must still support two byte-identical writes and a clean skip gate.

## B6 · P2 · Enforce snapshot budgets during construction · [#209](https://github.com/gosuda/sloplint/issues/209)

[store.rs L57–76](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/store.rs#L57-L76) constructs both sorted sets and the complete pretty JSON string before checking the entry count and byte limit. The decoder in [baseline.rs L80–157](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/baseline.rs#L80-L157) gives each list a separate one-million-entry allowance and checks their sum only in [baseline.rs L159–193](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/baseline.rs#L159-L193). The limits protect the final file. They permit substantial temporary allocation on a rejected operation.

**Test.** Parameterize the internal test budget at two entries. Feed two findings and one skip in each JSON field order, then reverse the counts. Require rejection before retaining a third object. For a write, use repeated identities to confirm [existing deduplication](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/store.rs#L308-L334). Test an exact byte budget and one byte below it, counting the trailing newline and escaped path characters. A refused write must preserve the previous file and remove temporary output.

**Change.** Give the read visitors a shared remaining count. Count wire entries on input and distinct entries on output to retain current semantics. Reject excess distinct entries during insertion. Serialize through a byte-limited writer into the existing atomic replacement flow. Compare accepted bytes against v1 golden files before switching writers.

## B7 · P2 · Give concurrent cache writers separate temporary files · [#208](https://github.com/gosuda/sloplint/issues/208)

Two library calls in one process can write the same shard. Each invocation has its own state in [lib.rs L122–163](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/lib.rs#L122-L163), but [cache.rs L354–385](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/cache.rs#L354-L385) derives the staging name only from shard name and process ID. The second writer removes an existing regular staging file and creates a replacement. The first writer can then rename that replacement before the second writer finishes. The digest check in [cache.rs L238–250](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/cache.rs#L238-L250) can turn a partial read into a cache miss. This is a publication and reliability issue. I did not observe incorrect lint findings.

**Experiment.** I replayed the following file operations in a temporary directory on Linux using `uv run --no-project --offline python`. Writer A created the staging file with exclusive access. B received `EEXIST`, removed it and created a new file under the same name. A wrote and synced its still-open file, closed it and renamed the shared staging path. The destination held zero bytes immediately after A's rename. B wrote its payload, making it visible before B's rename. That rename returned `ENOENT`. This reproduces the filesystem mechanism independently of Rust scheduling.

**Change and test.** Use an exclusively created, unique sibling per write. Retry a name collision with a fresh suffix and remove only files owned by that invocation. Keep the final same-directory rename. The [existing concurrency test](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/analysis_boundaries.rs#L514-L545) launches [separate processes](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/analysis_boundaries.rs#L70-L95). In one process, pause both writers after creation with a barrier, commit A, then commit B. At each barrier the destination must decode as the old shard or a complete committed shard. Both writes must finish and leave no temporary files. Keep the existing damaged-cache fallback tests.
