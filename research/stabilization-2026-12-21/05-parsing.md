# Parsing, recovery and language adapters

The examples target [7e64618](https://github.com/gosuda/sloplint/tree/7e6461835d90a62b37b6890ade6237a013daa5b4). All six have measured evidence. S1 and S2 used the CLI. S3 used an instrumented helper and the vendored grammar. For S4 through S6, a Rust probe called `sloplint_syntax::analyze` with `CodeRole::Library` and no custom rules, checked that parsing succeeded and inspected `analysis.facts.bindings`. The two Rust examples compiled with Rust 1.100.0, edition 2024. Both Python examples ran successfully. The proposed fixes and additional controls still need implementation.

## S1 · P1 · Keep synthetic Lean identifiers out of custom queries · [#187](https://github.com/gosuda/sloplint/issues/187)

The [Lean normalizer](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/lean/normalize.rs#L53-L69) makes an anonymous binding parseable by replacing the original colon with a temporary identifier. [Built-in lowering](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/lean/items.rs#L38-L50) recognizes this convention. [Analysis](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lib.rs#L494-L504) passes the rewritten tree with the original text into [custom capture extraction](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/custom.rs#L141-L161). An identifier capture can therefore report punctuation as the name of a local variable.

**Observed.** Run `sloplint check --no-cache --rule custom/lean-name` in a temporary project with the rule below. Compare `def pick : Nat := let := 4; this` with `def pick : Nat := let x := 4; x`. Both runs exited 1 with a major finding at line 1, column 23. The first printed `name :` and the second printed `name x`. The anonymous binding must produce no named-binding hit. The explicit binding must keep its hit. Preserve the existing [implicit binding tests](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/tests/grammar_gaps/lean.rs#L1137-L1168).

```toml
[[custom_rules]]
id = "custom/lean-name"
language = "lean"
severity = "major"
message = "name {match}"
why = "Record the original spelling"
fix = "Inspect this local name"
query = '(let name: (identifier) @match)'
```

**Change.** Record synthetic leaf spans when the retry succeeds. Reject a match that captures a synthetic leaf before it consumes a hit slot. Keep real identifiers, including names adjacent to a rewrite, and real enclosing declarations. Test an anonymous typed `let`, a `letI`, a second named local on the same line and a query that captures the parent with a synthetic child. Prefer direct grammar support when the vendored grammar next changes.

## S2 · P1 · Keep a healthy Lean declaration beside a stray token · [#187](https://github.com/gosuda/sloplint/issues/187)

The [existing test](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/tests/lean_recovery.rs#L403-L433) shows that the declaration survives, the first line stays tainted and the second line can produce a hit. [Byte blanking](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lean_recovery.rs#L249-L268) records only the touched rows. [File filtering](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline.rs#L258-L270) and [project filtering](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/src/pipeline/world.rs#L12-L24) then drop every site beginning on that row. This loses healthy declarations and body-independent queries.

**Observed.** In the preceding rule, use `query = '(declaration) @match'` and a constant message. Compare `; def after : True := by\n  sorry\n` with `;\ndef after : True := by\n  sorry\n`. The syntax API captured the declaration at byte 2 for both. The CLI reported the major finding only for the second form. With the custom rule selected, the first exited 0 and the second exited 1. With all rules active, both also reported the original parse error. Preserve that error and keep both healthy declarations. Retain the test that rejects an [artificially empty catch](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint/tests/analysis_boundaries/parse_rescue.rs#L53-L82).

**Change.** Keep full-construct exclusion when a recovery truncates a construct. For an independently removed stray token, distinguish its source bytes from its healthy sibling. Apply that decision consistently to local hits and exported sites before caching. Check the same files twice and compare the cached result with `--no-cache`.

## S3 · P2 · Bound repeated scans during Lean recovery · [#204](https://github.com/gosuda/sloplint/issues/204)

[The range lookup](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lean_recovery/boundaries.rs#L14-L27) scans every opaque interval when the queried token is outside them. [Stray detection](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lean_recovery.rs#L137-L162) calls it once for each candidate and separately scans the siblings for a healthy command. [The recovery loop](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lean_recovery.rs#L90-L134) scans the stray list again per child and compares every bad span against every command group. A limit on rounds cannot bound the work inside one round.

**Measured.** In a temporary copy of the Rust module, insert an iterator counter with `.inspect(...)` immediately before `.any(...)` in `is_top_level_range`. Build rows `; def sample{i} : String := "ok"\n`, call `scan` once and query each semicolon's one-byte range once. A Rust 1.100.0 probe counted 4,096, 16,384 and 65,536 opaque-interval visits for 64, 128 and 256 rows respectively. A second probe linked to the built tree-sitter 0.27.2 runtime and the pinned Lean grammar confirmed one top-level semicolon error and one healthy declaration per row at all three sizes. These are helper operation counts. They do not measure wall time.

**Change.** Use the existing ordered range index. Find the first interval ending after the query starts with `partition_point`, then compare its start with the query end. Index healthy command rows once and track stray children by index. Merge ordered bad spans against command groups. Check the shared deadline between recovery stages. Preserve the current byte positions, quoted text and [late declarations](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/tests/analyze_facts/parse_budget.rs#L93-L125). Test equality with the current linear lookup on boundary cases and require at most ten comparisons per query for the 256-row case.

## S4 · P2 · Scope Rust conditional binders to successful matches · [#202](https://github.com/gosuda/sloplint/issues/202)

[The walker](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/walk.rs#L239-L250) installs flow targets on entry. [Rust scope selection](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/rust/params.rs#L190-L219) gives a mutable `if let` binder the depth of the whole `if` expression. It therefore shadows the outer binding during evaluation of the initializer and in the `else` branch. The [current scope test](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/tests/analyze_facts/rust_scopes.rs#L46-L76) covers the successful branch and a later write.

```rust
pub fn choose(input: Option<i32>) -> i32 {
    let mut count = 10;
    if let Some(mut count) = input {
        count += 1;
        return count;
    } else {
        count += 5;
    }
    count += 1;
    count
}
```

**Observed.** The outer binding had one write at line 9. The inner binding had two writes, on lines 4 and 7. Setting the mutable-span cut points to 1, 2, 3 and 4 with a major ceiling made the CLI recommend extracting the two mutually exclusive writes as one operation. Replacing the initializer with `{ count += 1; input }` also put that write on the inner binding. A separate `for mut count in { count += 1; [count] }` probe misattributed the iterator write in the same way.

**Change and test.** Delay publication until the pattern has matched. Keep the binding available to later conditions in a let chain and to the success block. Pop it before visiting the alternative. Assert that the outer binding records lines 7 and 9 and the inner binding records line 4 only. Add a write inside the initializer, where the outer name must resolve. Test the corresponding iterator expression of `for mut count in ...`.

## S5 · P2 · Read Rust assignment fields through their list node · [#202](https://github.com/gosuda/sloplint/issues/202)

[The vendored grammar](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/vendor/tree-sitter-rust/grammar.js#L1207-L1237) places field initializers under a `field_initializer_list` in the `body` field. [The adapter](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/rust/ambient.rs#L119-L169) looks for individual initializers directly under the struct expression. It pushes the list as a terminal target and the root resolver rejects it. [Existing tests](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/tests/analyze_facts/rust_scopes.rs#L163-L191) cover tuple and array assignments.

```rust
pub struct Pair { pub x: u8, pub y: u8 }
pub fn unpack(pair: Pair) -> (u8, u8) {
    let mut x = 0;
    let mut result = 0;
    std::hint::black_box((x, result));
    Pair { x, y: result } = pair;
    (x, result)
}
```

**Observed.** The probe found bindings for `x` and `result`. Both had zero recorded writes.

**Change and test.** Enter the `body` field and visit only shorthand identifiers and explicit value targets in source order. Reuse the iterative target walker for nested tuples or structs. Expect one write at line 6 each for `x` and `result`. Neither `y` nor the type name is a target. A struct used as a value on the right side must contribute zero writes.

## S6 · P2 · Preserve Python unpacking targets and write order · [#203](https://github.com/gosuda/sloplint/issues/203)

[Python permits attribute and subscript targets inside patterns](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/vendor/tree-sitter-python/grammar.js#L698-L717). [The assignment hook](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/python/scope.rs#L188-L205) extracts a container root only when the entire left side is an attribute or subscript. [The pattern walker](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/lang/python.rs#L253-L270) skips those nested targets. It also pushes child names in forward order onto a stack, so the last target is visited first. [Write accounting](https://github.com/gosuda/sloplint/blob/7e6461835d90a62b37b6890ade6237a013daa5b4/crates/sloplint-syntax/src/binds.rs#L198-L208) assumes the positions arrive in source order.

```python
def track(pair: tuple[int, int]) -> list[int]:
    items = [0, 0]
    items[0], items[1] = pair
    items[0] = 5
    return items
```

**Observed.** The probe reported one write, on line 4. A second probe initialized a local `count` and unpacked `(count, count) = pair` with the two `count` targets on lines 4 and 5. Only line 5 counted.

**Change and test.** Give each target one classification in source order. A bare name can declare a local. A subscript or attribute writes through its existing root. Apply the current global and nonlocal checks at each leaf. The example must record writes on lines 3 and 4 for `items`, counting the two same-line targets once. For the repeated `count` targets the first and last write positions must be 4 and 5. Include an attribute, a nested list and an index that reads another local without writing to it.
