# tree-sitter-odin (vendored by sloplint)

## Origin

- Published crate: `tree-sitter-odin` 1.3.0 (crates.io). Name and version are unchanged.
- Upstream: https://github.com/amaanq/tree-sitter-odin, tag `v1.3.0` (commit `e8adc739`).
- License: MIT (`LICENSE` is the upstream v1.3.0 file, fetched verbatim).
- Not shipped in the crate: the upstream `test/corpus`. `test/corpus/declarations.txt` is copied verbatim from the tag, so `tree-sitter test` runs its two upstream cases next to `test/corpus/sloplint_*.txt`.
- Files kept from the crate: `Cargo.toml` (normalized by cargo), `README.md`, `bindings/`, `grammar.js` (patched), `queries/`, `src/` (regenerated), `tree-sitter.json`, `LICENSE`.
- `Cargo.toml` has one addition: an empty `[workspace]` table after `[lib]`. Without it `cargo fmt --all` reports the vendored package as belonging to the parent workspace and fails. No other manifest change.
- Files dropped: `Cargo.toml.orig`, `.cargo_vcs_info.json`, `.cargo-ok`.

## Why

The published grammar reports a parse error on valid Odin. sloplint skips a whole file on any error node, so each error hides the whole file. Against the Odin corpus (~14,400 files across the corpora repos) the published grammar errors on about 78 files; the patched grammar errors on about 56.

## Regeneration

`src/` is regenerated with tree-sitter-cli 0.27.1 (`tree-sitter generate`, ABI 15). `grammar.js` is the only patched input; `src/grammar.json`, `src/node-types.json`, and `src/parser.c` are regenerated artifacts and are not part of `sloplint-grammar.patch`. The move from CLI 0.24.7 (ABI 14) to 0.27.1 changes no parse result: the sloplint corpus, the `grammar_gaps` repros, and 2,076 corpus `.odin` files give the same ERROR/MISSING counts on both builds.

## Changes (`grammar.js`, see `sloplint-grammar.patch`)

Each change is an Odin construct the published grammar rejects.

1. **Statement separators after `do`.** A `;` stays in the statement list unless an `else` clause follows, so `if a do g(); h()` and `when true do g(); h()` keep `h()` as a sibling. A `do` body continues into `; else`, `; else if` or `; else when` when it leaves no conditional open: a call, assignment, declaration, import, `return`, `break`, `continue`, a `defer`, `for` or labeled `for` around such a body, or an inner `if`/`when` already closed by `else do`. The last `else` body may be any statement except a bare block, and an inner conditional left open there takes a later `else` itself. An `else` therefore binds to the nearest open conditional, also through `defer`, `for` and labels, and Odin's rejections stay errors: `else do {i()}`, `else do for b do {i()}`, `if a do if b {g()}; else do h()`.
2. **For-loop `init; names in expr`.** `for it := iter_make(&x); vo, _ in iterate(&it)` iterates with an initializer. The alternative requires at least two names before `in` so `for a in b` (an `in_expression` condition) stays unambiguous.
3. **Anonymous container literal in call args.** `struct { a: int }{1}`, `union{..}{..}`, `enum{..}`, and `bit_field{..}` in expression position now head a `struct` literal via the type-prefix choice.
4. **`#soa` collection types.** `soa_type` covers `#soa[]T`, `#soa[N]T` in type position; matching conflicts keep `#soa` literals working.
5. **Struct member defaults.** `struct { retries: int = 3 }` — `struct_member` accepts `= expression`; `field` accepts `= expression` too so `Cfg :: struct { retries: int = 3 }` in declaration position parses.
6. **Trailing comma in `@(...)` attribute lists.** `@(private, objc_implement, name = value,)`.
7. **`label: #partial switch`.** `label_statement` accepts `partial_switch_statement` as the labeled body. A label cannot precede `when`.
8. **`auto_cast`/`no_alias`/`no_broadcast` on defaulted parameters.** `proc(auto_cast first_vertex := 0)`.
9. **`#force_inline call` operand.** `tagged_call_expression` lets a directive lead a call in expression position, e.g. `loc := #force_inline gl.GetAttribLocation(p, n)`.
10. **Matrix literal keyed elements.** `matrix[4,4]int{4 ..< 8 = 1}`: a key is a number, a name, a parenthesized expression, arithmetic over those at Odin's operator levels (`* / % %% & &~ << >>` above `+ - | ~`), or a `..<`/`..=` range of such keys. The range binds weaker than the arithmetic, so `{0 ..< 1 + 2 = 7}` is the range 0 to 3. A bare `..` key stays an error, as in Odin.
11. **`shebang`.** `#!/usr/bin/env -S odin-run` on line 1 of scripts parses as a `shebang` token.
12. **`tag_call` at declaration scope.** `#assert(expr)`/`#config(name, default)` file-scope directives parse as calls on a tag rather than erroring.
13. **`field` vs `struct_member` prefix.** `struct { a, b: T }` shares a prefix with member lists; a declared conflict resolves it.
14. **Literal directive tokens.** `alias('#partial', $.tag)` etc. accepted any `#word` token, so `#force_inline gl.g()` was swallowed by the `#partial` struct-literal prefix. All `alias('#X', $.tag)` sites are literal `'#X'` tokens now.
15. **`union` members take `named_type`.** `union { a: int, b: f32 }{a = 1}` — members are `choice($.named_type, $.type)`.
16. **Directive tag as expression operand.** `x := #procedure + " expr"` — `tag` is an `_expression_no_tag` alternative so directive constants compose with operators. Declared conflicts cover the statement-tag prefix cases this creates.
17. **`union` tag operand.** `U :: union #align(16) {..}` — `union_declaration` repeats `seq($.tag, optional($._tag_operand))` so a tag may carry a parenthesized operand.
18. **Inferred declarations.** Only the typed branch takes a directive, so `x: #type = 1` stays an error. The spaced `: =` form requires names before the empty type slot: `r.x: = 3` and keywords such as `a, switch: = 1, 2` stay errors, while `true`, `false` and `nil` may be shadowed. Several names take as many values or one call, lookup or `or_return` value, so `a, b: = 1` and a bare `x: = ?` stay errors. Procedure literals remain general expressions (`proc() {}()`, `proc() -> int { return 1 }() + 1`, `p := proc() {} if a else proc() {}`), and `#simd[N]T` remains a type in every type position (`transmute(#simd[4]u32)v`, `x: #simd[4]f32`).

## Upstream status

- Upstream master is one commit past v1.3.0: `d2ca8efb4487e156a60d5bd6db2598b872629403` (PR #24, merged, unreleased) lets `named_type` start with a list of identifiers. It is not taken because it is a regression. `type` and `named_type` are both `prec.right` at precedence 0, so after an identifier with `,` as lookahead the generator silently shifts into the `named_type` name list. Unnamed result tuples (`f :: proc() -> (int, bool)`) and procedure-typed struct fields with a bare return type (`cb: proc(x: int) -> int,`) then fail. With a following field, the field is read into the return type instead. Over 2,076 corpus `.odin` files, 159 files that are clean on plain v1.3.0 fail on plain master. With this patch on top of master, 244 files that are clean on the vendored grammar fail. In both cases no file is fixed. With this patch, the `union` member hunk (change 15) shares its state with `union_declaration` through the declared `[union_declaration, union_type]` conflict, so `U :: union #align(16) { u64, f64, }` fails too.
- Open PR #37 (head `54535cad`) is byte-identical to the unary `**` operator line. Open PR #34 (head `704d6067`) adds an optional initializer to `_for_in_expression`, a more general form of change 2. Open PR #38 (head `8c8bec92`) allows a tag after `do`, next to the tag-statement hunks. None is merged, so the patch keeps these lines.
- Withdrawn upstream PR #41 allowed optional semicolons on clauses and so took separators from following statements. The local continuation takes a `;` only before an `else` clause.
- Adapted the inferred declaration split from upstream PR #43 (`22bb063b639a50b6e31549d7d38ae46b4f5a63ed`) inside the `: =` branch only; compact `:=` declarations and other expressions keep the pinned grammar.
- Upstream PR #45 was withdrawn: its shared expression key grouped `0 ..< 1 + 2` as `(0 ..< 1) + 2` and accepted `..`. The local key grammar applies only inside matrix literals.

## Known remaining gaps

Matrix keys with calls or member access keep the upstream parse error, even when Odin accepts them as constants (`{size_of(u8) = 7}`, `{a.b = 7}`); main parsed these. `proc := 2` and `a, proc := 1, 2` are parse errors, as Odin reports. After a continuation the parser accepts a line break between `else` and `do` (`else` followed by a newline and `do h()`), which Odin rejects. Corrections against upstream: an `else` after a nested `do` conditional is a clause of the inner conditional, where upstream read a struct literal named `else`.

About 55 corpus files still error. Known shapes: `"""` multiline strings (one repo; open upstream PR #39), nested call-style polymorphic types like `Maybe(MessageHandler(Box))` (open upstream issue #30), map literals `map[K]V{...}` with keyed elements, `tag` continuing into operators or member callees inside call arguments (`f(#procedure + s)`, `f(#force_inline gl.g())`; statement level works), `#soa^T`, `proc(...) -> T where ... ---`, and assorted single-file constructs. Fixing these is follow-up work.
