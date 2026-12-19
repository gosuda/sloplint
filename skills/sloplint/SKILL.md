---
name: sloplint
description: 'Use when running sloplint, interpreting its findings or exit status, configuring an explicitly requested scan, or fixing reported code-quality defects in any of its thirty-one languages. Not for other linters.'
license: Apache-2.0
---

# Run sloplint and repair findings

Use [sloplint](https://github.com/gosuda/sloplint) on a named project or path set. It analyzes syntax, not types or security guarantees. Its suggested fixes require review.

Keep a scan read-only unless the request authorizes repairs. Installation, policy changes, baseline creation, commits, and publication need separate authority.

## Establish the scan

1. Locate the project, requested paths, and existing CI or task-runner invocation. Reuse that invocation instead of inventing a new policy.
2. On first use or a version change, inspect `sloplint --version`, `sloplint --help`, and `sloplint check --help`. If the binary is missing, report the missing prerequisite. Do not install it automatically. `sloplint update` replaces the binary with the latest release; run it only when an update is requested.
3. Resolve the root. `--root DIR` pins it. Otherwise, `--config FILE` supplies its directory. Without either, the nearest ancestor containing `sloplint.toml` or `.git` supplies the root, then the current directory.
4. Read the selected config. Without `--config`, the root's `sloplint.toml` applies. Read the configured strictness, mode, failure severity, minimum confidence, skipped-file policy, exclusions, and baseline before choosing flags. Do not create a config merely because none exists.
5. Run `sloplint rules` to inspect effective rules. Use `sloplint rules ID` for a reported rule's rationale and presets. Preserve the check's root, config, and strictness flags in these queries.

## Run and interpret

From the resolved root, the normal structured scan is:

```bash
sloplint check --format json
```

Add requested paths after `check`. Use `--format agent` for compiler-style findings with context and fix guidance. Preserve the repository's approved flags when its invocation differs.

Every run analyzes the whole root. Paths restrict reported and gated findings, not analysis. Without paths, the current directory limits reported findings when it lies within the root. Run from the root for a whole-project report.

Capture stdout, stderr, and the actual exit status. Do not let a logging pipeline replace the scanner's status.

- `0`: the configured gate passed. Lower-severity findings can remain.
- `1`: the configured finding gate or skipped-file gate failed. Ratchet mode compares findings with its baseline.
- `2`: a usage or configuration error prevented a valid result. Read stderr and correct the actual cause.
- `3`: an I/O or output-write error interrupted the run. Report the affected operation.
- Any other status: report it unchanged. Never describe a failed or interrupted scan as clean.

Read findings, rule identifiers, severity, confidence, and the summary from the actual output. Report skipped files separately. In ratchet mode, the skipped-file gate concerns newly skipped paths.

A `meta/parse-error` means the affected file lacks normal analysis. A `meta/custom-cap` means custom-query results are partial. Neither proves the omitted code is clean. Invalid or unused suppression findings require correcting the directive, not hiding the diagnostic.

## Repair the owning boundary

Treat a repair batch as evidence about the contract that failed, never as a queue of independent line edits.

1. Open each cited location and its surrounding behavior. Query each rule once. Classify each finding as a real defect, a false positive, or unresolved from the surrounding behavior, never from the syntax heuristic alone. Report unresolved findings without editing or suppression. Send each confirmed false positive forward with the concrete evidence that makes the rule inapplicable to it, for handling under step 11.
2. For real defects, group findings by rule, data flow, and owning module. State the invariant or consumer contract each group violates, with the cited locations as evidence. When the cause is unknown or the same fault recurs, trace or reproduce one representative failure. Establish the cause from source or reproduction evidence at the owning boundary before editing. If neither source nor reproduction establishes the cause, report it as unresolved and do not edit.
3. Choose the deepest module or boundary whose implementation can make the violation unrepresentable. A finding local to an already correct owner gets the smallest repair there.
4. Default to structural replacement when findings repeat across callers, require the same guard in several places, or expose complexity leaking through a shallow interface. Derive the replacement from call sites, tests, and public signatures, never from the old implementation. Before deletion, walk the old implementation branch by branch. Classify every behavior as essential behavior folded into the replacement or residue cut for a stated reason. Form the migration and deletion plan, but do not apply a breaking migration or deletion yet.
5. Inventory every caller the plan affects. Migrate only callers inside the authorized scope. If another caller would still depend on the replaced path, do not delete that path. Report the scope boundary, or obtain approval to widen the repair before continuing.
6. Observable behavior is preserved by default. Public APIs, wire or on-disk formats, configuration, plugin points, stored data, and documented or user-visible behavior are boundaries. Present each affected boundary and require an explicit yes before removing or breaking it. Preserve it on no, silence, or uncertainty.
7. Preserve existing tests that protect a real consumer-visible invariant. Use an existing failing test or reported failure as the reproduction for a defect. Before applying the repair, snapshot every file the repair will touch and establish the before-state proof. For a behavior-affecting defect, a regression test must fail before the repair. For a behavior-preserving cleanup, the original diagnostic is the before-state evidence and relevant behavior tests must pass before the repair; never manufacture a failing behavior test for a cleanup. For existing behavior preserved by a replacement, a preservation test must pass before the replacement. Add a missing meaningful test for each behavior-affecting defect or preserved essential behavior that lacks coverage.
8. Apply the local repair or approved replacement. For a replacement, fold special cases into the general contract, migrate every in-scope caller in the same change, and delete the replaced path only when no affected caller still depends on it. Afterward, behavior-affecting regression tests and preservation tests must pass, relevant behavior tests for cleanups must still pass, and the repaired finding must no longer appear in the original check.
9. Never move complexity into wrappers, downstream catchers, input-specific conditionals, broader catches, shims, aliases, or compatibility branches. An explicitly required compatibility contract stays, but implement it without resurrecting the replaced structure.
10. Keep the gate unchanged during repair. Never weaken a test, strictness, mode, failure severity, minimum confidence, skipped-file policy, exclusions, rule levels, baselines, timeout, or suppression to make the scan pass. If a policy change is separately authorized, still verify the repair against the original effective gate and report the policy change separately. For an approved exception, run the original unexcepted gate once and report any remaining approved false positive accurately. Then run the final gate with the approved exception. Never describe the unexcepted result as passed when it fails.
11. A false positive requires a concrete explanation and an explicitly approved narrow exception. Never add a suppression because a real defect is inconvenient to fix. If suppression is approved, `sloplint-allow(RULE): reason` covers its comment and the next line, while `sloplint-allow-file(RULE): reason` covers the file. Prefer the smaller scope and state the invariant that makes the finding inapplicable.
12. Run `sloplint init` or `sloplint baseline` only when requested. A baseline records existing findings as accepted debt. Confirm before replacing existing configuration or baseline content.

## Verify and report

Rerun the exact original check with the same root, paths, config, and gate flags. A targeted `sloplint check PATH --rule ID` can diagnose a repair, but it does not replace the original check.

Run the narrow repository-native proof for changed behavior, then any required repository gate. Do not repeat an unchanged successful check merely to gather more receipts.

Report the command, version, scope, config, exit status, remaining findings, skipped coverage, and native proof. Separate a passed gate from zero findings. If findings or tooling failures remain, state them and do not claim completion.
