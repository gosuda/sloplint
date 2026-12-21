# Rule correctness across languages

I reproduced all seven findings with the Linux debug build of [7e64618](https://github.com/gosuda/sloplint/commit/7e6461835d90a62b37b6890ade6237a013daa5b4) using the locked dependencies. For each case, use a fresh root and select the indicated rule plus `--rule meta/parse-error`. Run `sloplint check --root . --mode threshold --no-cache --fail-on-skipped` with `--strictness standard --fail-on minor` or `--strictness strict --fail-on info` as indicated. I checked nine temporary projects. None had a skipped file or a parse finding. Rust 1.100.0 also accepted the Rust examples with `--edition 2024 --crate-type=lib --emit=metadata`.

Run `bash replay-rules.sh /path/to/sloplint` with Bash and jq to inspect the nine projects. Add `--verify` after the binary path to compare file, line, rule and exit code with the proposed behavior. On the reviewed commit the observer exited 0 and the stricter check exited 1, identifying all nine differences. Additional acceptance cases below are proposed tests.

## R1 · P1 · Keep inline test roles inside the actual item · [#184](https://github.com/gosuda/sloplint/issues/184)

**Observed.** In separate standard checks the single-line file passed with exit 0. The split file reported `handle` at line 2, column 8 and exited 1.

Compare two library files containing `#[test] fn ok() {} pub fn handle() {}`. Put a newline before `pub` in only one of them. The [Rust adapter](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/rust/items.rs#L263-L281) marks the first function as a test. [Region construction](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/emit.rs#L541-L561) discards the start and end columns. The [role lookup](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/role.rs#L76-L90) then assigns the entire line to the test. The [generic-name policy](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/grep/generic_name.rs#L30-L43) and [rule finalizer](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/ruleset.rs#L329-L344) suppress a diagnostic on the unrelated exported function.

Resolve roles by the source location of each declaration. Preserve half-open byte spans during lowering, including leading attributes. Store the resolved role or precise location for world facts. Keep line coverage separate for line budgets and specify how to count mixed lines. Invalidate affected persisted facts if their shape changes.

**Acceptance test.** Both files must report exactly one `grep/generic-name` at `handle` and fail a minor gate in isolation. Reverse the declaration order and repeat with a multibyte identifier. A function wholly inside a test region must remain exempt. Require identical decisions from a warm cache.

## R2 · P1 · Keep comments out of Rust import counts and visit every group · [#185](https://github.com/gosuda/sloplint/issues/185)

**Observed.** With the standard profile, the file containing 15 comments and only standard library imports reported 15 distinct external packages. The same imports without comments produced zero findings. In strict mode, a leading `::` also caused the wildcard finding in a grouped import to disappear.

[The Rust grammar](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/vendor/tree-sitter-rust/grammar.js#L659-L672) permits a scoped list without a path. [The visitor](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/rust/imports.rs#L265-L286) only visits that list when a path exists. Conversely, it sends every named child of a regular group through a default leaf arm. [A leaf](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/rust/imports.rs#L196-L218) can therefore produce an external package name from a comment. [The fan-out rule](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/complexity/import_fan_out.rs#L66-L84) correctly counts the roots it receives.

**Acceptance test.** Use `use { /* memory */ std::mem, };` and set `minor_at = 1` under `[rules."complexity/import-fan-out"]`. Require zero external roots. Parameterize line and block comments and nested groups. At the standard cutoff of 15, use one distinct line comment before each of 15 standard library imports. Removing comments must leave the outcome unchanged. In strict mode both `use ::{std::io::*, std::fmt::Display};` and the form without the leading `::` must produce one `grep/no-wildcard-import`.

Always descend into the list, even when the optional prefix is absent. Keep absolute qualification explicit. Skip extras before dispatch and lower only grammar-supported leaves. Extend [the Rust import fact tests](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/tests/rust_web_boundaries/rust_import_facts.rs#L94-L123) to compare semantic facts independently of source offsets.

## R3 · P1 · Distinguish Go rebuilds, conversions and captured receivers · [#186](https://github.com/gosuda/sloplint/issues/186)

**Observed.** The standard check reported the same-type rebuild at line 7 and the conversion at line 10. It missed the shadowing closure at line 17. Renaming only the closure parameter and references from `r` to `p` restored the finding at line 17. Both forms of the actual receiver copy stayed quiet.

The [documented exclusion](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/README.md#L372) covers same-type rebuilds and copies of the current receiver. [Go literal lowering](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/go/stmts.rs#L357-L414) keeps field count and source spelling. [The core predicate](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/slop/field_copy.rs#L68-L109) compares that spelling with every enclosing receiver. It cannot tell a same-type reconstruction from a conversion or detect that a nested parameter hides a receiver.

Use `type Row struct { A, B, C, D, E, F, Temp int }` and `type Copy struct { A, B, C, D, E, F int }`. In standard mode check `func trim(r Row) Row { return Row{A:r.A, B:r.B, C:r.C, D:r.D, E:r.E, F:r.F} }`. This deliberately leaves `Temp` at its zero value. Change only the result and literal type to `Copy` for the positive control. Inside a method on `(r Row)`, move the conversion to `func(r Row) Copy { ... }(other)` and compare it with `func() Copy { ... }()`.

**Acceptance test.** Only the different-type free function and the closure with its own parameter should report `slop/field-copy`. Renaming the parameter and its uses must preserve the decision. Direct and captured receiver copies stay quiet. Resolve the nearest binding during lowering. Reuse [Go’s existing lookup](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/go/dispatch.rs#L39-L81) for simple declared types, retaining the binding origin. Avoid equating distinct generic instantiations or qualified names by their last component. Keep language syntax in the adapter.

## R4 · P2 · Look up Rust child modules in the importing scope · [#185](https://github.com/gosuda/sloplint/issues/185)

**Observed.** The unqualified child import below produced a wildcard finding and one external root at line 3. Adding `self::` removed both.

[The module cache](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/rust/imports.rs#L46-L56) lists only root children. [Wildcard classification](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/rust/imports.rs#L123-L141) consults it even inside another module. In Rust 2024 the following import refers to the child declared in the same module.

```rust
mod outer {
    mod inner { pub fn ping() {} }
    use inner::*;
    fn dispatch() { ping(); }
}
```

**Acceptance test.** In strict mode set the fan-out minor cutoff to 1. Replacing `inner::*` with `self::inner::*` must yield the same zero findings for both `grep/no-wildcard-import` and `complexity/import-fan-out`. Test a sibling scope without that child and an explicitly external path. Cache the direct children by declaring scope. Resolve `crate` from the root and `self` from the current module. Share this lookup between named and wildcard imports.

## R5 · P2 · Keep valid repeated blocks when adjacent code leaves a function · [#198](https://github.com/gosuda/sloplint/issues/198)

**Observed.** Distinct top-level calls produced one finding spanning six lines in each body. Repeating the same top-level call removed that finding even though all three bodies were unchanged.

The [anchor rule](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/agent/unique_patch_anchors.rs#L198-L241) chooses its longest non-overlapping run before checking whether each occurrence fits in a function. If the chosen run crosses a function boundary, the shorter qualifying run is lost.

**Acceptance test.** In a Python file, define `alpha`, `beta` and `gamma`. Give each function six indented statements from `record_value(1)` through `record_value(6)`, one per line. Follow each body immediately with a dedented `notify_ready()`, without blank lines. In strict mode expect one `agent/unique-patch-anchors` finding listing lines 2, 10 and 18 with span 6. Replacing the three top-level calls with different names must preserve the result. Three copies entirely at module scope must stay silent.

Partition the source at function boundaries before grouping, or check each candidate’s allowed span before accepting it. Reuse the [existing shorter-span fallback](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/rule_boundaries/patch_anchor_windows.rs#L301-L318) for the case where a longer match loses eligible copies. Test nested bodies and the existing periodic-input fixture.

## R6 · P2 · Make every accepted anchor window capable of matching · [#198](https://github.com/gosuda/sloplint/issues/198)

**Observed.** With the configured two-line window the positive control from R5 passed with no findings and exit 0. The default strict window found a six-line match.

[Configuration tests](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/config_validation.rs#L44-L48) explicitly accept `window = 2`. Yet [the constant](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/agent/unique_patch_anchors.rs#L15-L16) and [the sliding count](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/agent/unique_patch_anchors.rs#L155-L176) require three strong lines. A two-line window can never satisfy that predicate, even if the file contains three identical hundred-line blocks.

Keep the accepted option and require `min(window, MIN_STRONG_LINES)` strong lines for each window. Preserve the substantive-line predicate. This changes only the explicitly configured two-line case. Document that the rule may now add findings for users of this setting.

**Acceptance test.** Use R5’s three bodies with different top-level calls. In strict mode, set `window = 2` under `[rules."agent/unique-patch-anchors"]`. Require the same single six-line match as the default window. Confirm that one strong line plus one weak line does not qualify, window 1 fails configuration validation and [the six-line precision controls](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/rule_boundaries/patch_anchor_windows.rs#L320-L341) stay green.

## R7 · P2 · Match PHP narration against the complete return expression · [#199](https://github.com/gosuda/sloplint/issues/199)

**Observed.** The rule flagged both the simple return and the wrapped addition below. Keeping `+ 1` on the same line as `token()` removed the addition’s diagnostic.

In [PR #174](https://github.com/gosuda/sloplint/pull/174), the new rule obtains [parsed bounds for specific predicates and arguments](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/emit/comments.rs#L53-L80). For other cases [the fallback](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/slop/comment_noise/narration.rs#L15-L26) examines the first physical line. [Continuation handling](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/slop/comment_noise/narration.rs#L154-L181) treats PHP as complete there, so [the return predicate](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-core/src/rules/slop/comment_noise/narration.rs#L110-L115) can compare against only a prefix.

```php
<?php
function read_extra() {
    // Return token
    return token()
        + 1;
}
```

**Acceptance test.** Select `slop/comment-noise` in strict mode. Both layouts of `return token() + 1;` must stay quiet. The same comment before `return token();` must still report. Cover a continuation after an intervening comment and a call followed by indexing. Extend the [existing return boundary tests](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/rule_boundaries/comment_noise.rs#L316-L363).

Have the syntax adapter provide the complete return value’s end byte for recognized statements. If the operation continues beyond the first line and the rule cannot match the complete expression, decline the match. Reserve language-specific token handling for the adapter. Keep the rule at strict-only, low confidence pending corpus sampling.
