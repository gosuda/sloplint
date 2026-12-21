# Report identity, gate decisions and worker limits

Run [replay.sh](replay.sh) with the path to the local binary. Each named case gets a new project. Each check captures the process status independently from the JSON. The observations below apply to Linux x86-64 and the debug build of `7e64618`.

## O1 · P1 · Keep display clipping out of finding identity

In `clipped`, the first line begins with a block comment containing 170 zeroes. The rest is `pub fn handle() {}`. Record a baseline. Rename only `handle` to `process`. Both names independently triggered `grep/generic-name` at column 183. Both had fingerprint `55981ca71324dabb6890f7c9756a1917`. Ratchet mode returned 0 with one match and zero stale entries.

[Context construction](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/finding.rs#L356-L403) shortens text before [identity assignment](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/baseline.rs#L250-L279). The baseline never sees the text that changed.

**Change.** Give a site finding a stable representation of the relevant source before presentation. For a clipped line, compute its normalized identity once per source line and share it across sites. Include the rule-specific subject where it distinguishes otherwise equal sites. Keep the 160-character display limit. Preserve the existing handling of duplicate occurrences and line moves. For older snapshots, document a one-time refresh of ambiguous clipped entries.

**Acceptance.** With `--mode ratchet --fail-on minor --rule grep/generic-name`, expect exit 1, one new finding for `process` and one stale entry. A blank line inserted above an unchanged declaration must still yield zero new findings. Test both ASCII and multibyte prefixes at 159, 160 and 161 characters. Keep the [suppressed duplicate invariant](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/invariants/suppression_usage.rs#L125-L164).

## O2 · P2 · Let ratchet users detect worsening grades

The `grade` case uses `agent/file-token-budget` with cut points 2, 3, 4 and 5 and a blocker ceiling. Record two lines at Minor, then add one line. Threshold mode reported Major and returned 1. Ratchet mode returned 0. [The rule](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/agent/file_token_budget.rs#L67-L90) emits a file-wide finding. Its [context is deliberately empty](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/finding.rs#L220-L249), and [the snapshot](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/baseline.rs#L233-L247) omits severity. This is a policy extension to today's identity-only contract.

**Change and acceptance.** Record effective severity alongside the identity in the next snapshot format. For teams enabling a stricter ratchet, treat an increase as reportable and apply the existing severity and confidence gates to the current result. Keep identity-only behavior by default. Test an unchanged grade, a decrease, an increase below threshold and a crossing of the threshold. A v1 entry has no known prior grade. Require an explicit refresh before enabling this policy. Preserve file-wide identity when a [blank line changes the count within one grade](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/invariants/ratchet_identity.rs#L96-L144).

## O3 · P2 · Make a suppression-only audit meaningful

The `selector` case puts `// sloplint-allow(grep/generic-name): historical name` above `pub fn settle() {}`. It suppresses nothing. [Active operands](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline.rs#L72-L89) must be selected and enabled. Selecting `meta/unused-suppression` alone selected none of the operands that it could inspect. The check returned 0. Adding `--rule grep/generic-name` exposed the unused suppression and returned 1.

**Change and acceptance.** When callers select the audit rule without any ordinary rule, inspect all enabled operands and print only the selected diagnostics. Keep the [explicit mixed-selector behavior](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/invariants/suppression_usage.rs#L61-L82). Test the single ID, `meta/*`, a mixed filter, a disabled operand and a used directive. The first two should report the same one unused operand as an unfiltered run and return 1 at `--fail-on minor`. Keep failed parses exempt. Document this selector change because an existing audit command can start failing.

## O4 · P2 · Preserve distinct filenames in agent output

The `paths` fixture creates two Unix names. One has a line feed between `a` and `b.rs`. The other has the four literal characters `\x0a` there. JSON preserved two paths. Both agent findings began with the same `a\x0ab.rs:1:8:`. A consumer cannot identify the correct file from that header.

[Agent headers](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/main.rs#L252-L273) use [terminal escaping](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/terminal.rs#L128-L149), which leaves literal backslashes alone. [Skip records](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/skips.rs#L33-L55) already distinguish literal escape prefixes. Changing every terminal string risks double escaping.

**Change and acceptance.** Specify a reversible path encoding for the next agent format revision. Escape literal backslashes before control escapes at one boundary. Preserve normal paths and keep JSON finding paths unchanged. Provide a decoder test that round-trips the pair, tabs, literal escape sequences and a colon followed by numbers. Keep skip encoding separate from an already encoded display value. Until a format revision, direct tools that open files to `--format json`.

## O5 · P2 · Explain the gate decision in structured output

With `--fail-on minor` the `gate` fixture produced byte-identical JSON for low and high minimum confidence. The process returned 1 and 0 respectively. [Execution](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/lib.rs#L225-L263) holds the decision outside the report, and [the JSON writer](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/main.rs#L278-L296) receives only the report. An archived report cannot explain the difference.

**Change and acceptance.** Construct the gate result once in the execution layer. Offer a versioned JSON representation with mode, effective threshold, minimum confidence, skip policy, count of findings that met both thresholds, number of gating skips and the resulting lint decision. Preserve the v1 serialization. Test the confidence pair, `--fail-on never` with gating skips, and known versus new ratchet skips. For completed writes the recorded decision must agree with exit 0 or 1. [Output errors](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/main.rs#L460-L469) can still produce exit 3 after linting.

## O6 · P2 · Run cache hashing on the requested worker pool

[Execution creates a local Rayon pool](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/lib.rs#L143-L163). Cache opening happens outside that pool. [The cache key](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/cache.rs#L464-L475) hashes the executable with `update_mmap_rayon`, which can activate another pool. Launching many one-job checks in parallel can oversubscribe a host.

**Measurement.** I ran `check --jobs 1 --rule grep/generic-name --format json` on 100 separate files containing `pub fn handle() {}`. With `RAYON_NUM_THREADS` at 1, 4 and 8, the highest sampled thread counts were 3, 6 and 10 with the cache enabled. With `--no-cache` the counts were 3, 2 and 2. On repetition the uncached counts were 3, 3 and 3. The cached counts stayed the same. All six JSON outputs were identical. The Linux measurements include the main thread and transient workers. These samples measure process thread counts. CPU usage remains unmeasured. Run [measure-threads.sh](measure-threads.sh) to repeat the sample.

**Change and acceptance.** Call `cache::open` from the existing pool. Preserve the cache key bytes. In a fresh subprocess use a test counter on the global pool's worker start callback. Keep the local pool at one worker and confirm that cache setup starts no global workers. Repeat with more jobs and compare cached and uncached output. Avoid exact operating system thread counts as a CI assertion.

## O7 · P2 · Render human snippets from the analyzed revision

**Reproduced with a Rust probe.** I analyzed a line with four leading spaces followed by `pub fn handle() {}`. With the same execution object, I changed the function name to `settle` and rendered the finding again. The title still named `handle` while the snippet showed `settle`. After deletion, the renderer showed the original name without indentation but still underlined from column 12.

The [world finding path](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline.rs#L421-L439) compares the digest on a reread. [Human rendering](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/main.rs#L363-L387) rereads the same path without checking it. Editing a file between analysis and rendering can display unrelated text at the old location. If the read fails, the fallback is a trimmed, clipped context. [Its column lookup](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/main.rs#L422-L433) still uses the original coordinates.

**Change and acceptance.** Reuse the normalized content comparison for human output and check once per file. When bytes change or disappear, print the original path, line, column and an explicit unavailable-source note. Show stored context only as a preview without a misleading underline. Use a local test that obtains an `Execution`, changes the file, then calls `write_human`. Repeat after deletion and after an edit beyond the visible prefix. An unchanged indented line with non-ASCII text must still underline the right character. Keep the [CRLF and last-line tests](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/cli_output/human_source_lines.rs#L94-L144).
