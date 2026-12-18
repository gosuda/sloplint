# tree-sitter-odin (vendored by sloplint)

## Origin

- The crates.io source is `tree-sitter-odin` 1.3.0, from [upstream tag `v1.3.0`](https://github.com/tree-sitter-grammars/tree-sitter-odin/tree/v1.3.0) (commit `e8adc739`).
- The vendored [Cargo.toml](Cargo.toml) packages the grammar as `sloplint-grammar-odin` 0.1.5. Compared with the crate's normalized manifest, it changes `name`, `version`, `description` and `repository`, adds `LICENSE` to `include`, and adds an empty `[workspace]` after `[lib]` so `cargo fmt --all` does not treat it as part of the parent workspace.
- The crate supplies `README.md`, `bindings/`, `grammar.js` (patched), `queries/`, `src/` (parser regenerated) and `tree-sitter.json`. The vendored copy omits `Cargo.toml.orig`, `.cargo_vcs_info.json` and Cargo's `.cargo-ok` marker.
- The MIT `LICENSE` and `test/corpus/declarations.txt` come verbatim from the tag, not the crate. `tree-sitter test` runs the two upstream cases alongside `test/corpus/sloplint_*.txt`.

## Why

The published grammar reports parse errors on valid Odin. On an error, sloplint [tries to recover partial analysis](../../crates/sloplint-syntax/src/lib.rs#L211-L309) by blanking error regions and parsing again. If it recovers a clean, nonempty tree, sloplint analyzes it and still reports the original error. If recovery fails, the file can lose all rule coverage. In a comparison across about 14,400 Odin files, the published grammar reported errors in about 78 files and the patched grammar in about 56. These are parse-error counts, not skipped-file counts.

## Regeneration

`src/` is regenerated with tree-sitter-cli 0.27.1 (`tree-sitter generate`, ABI 15). `grammar.js` is the only patched input; `src/grammar.json`, `src/node-types.json`, and `src/parser.c` are regenerated artifacts and are not part of `sloplint-grammar.patch`. The move from CLI 0.24.7 (ABI 14) to 0.27.1 changes no parse result: the sloplint corpus, the `grammar_gaps` repros, and 2,076 corpus `.odin` files give the same ERROR/MISSING counts on both builds.

## Changes (`grammar.js`, see `sloplint-grammar.patch`)

A bit set type or literal can declare an anonymous enum, with or without a storage type. Empty enums are valid. A comma alone is not a member.

The patch changes both the syntax the parser accepts and the trees it builds for syntax that v1.3.0 already accepts.

1. **Statement separators after `do`.** A `;` stays in the statement list unless an `else` clause follows, so `if a do g(); h()` and `when true do g(); h()` keep `h()` as a sibling. The continuation rules distinguish an open conditional from one that already has a final `else`. In `if a do if b do return; else do return; else do return`, the first `else` belongs to the inner `if` and the second to the outer `if`. A newline can replace the first semicolon. The corpus also covers labeled conditionals and nested `for` and `defer` bodies. A semicolon before `else` after a nested block stays an error in `if a do if b {g()}; else do h()`.
2. **For-loop `init; names in expr`.** `for it := iter_make(&x); vo, _ in iterate(&it)` iterates with an initializer. This alternative requires at least two expressions before `in`. Without an initializer, `for a in b {}` has `a` and `b` as direct children of `for_statement`, not an `in_expression` condition.
3. **Anonymous container literal in call args.** `struct { a: int }{1}`, `union{..}{..}`, `enum{..}`, and `bit_field{..}` in expression position now head a `struct` literal via the type-prefix choice.
4. **`#soa` collection types.** `soa_type` covers `#soa[]T`, `#soa[N]T` in type position; matching conflicts keep `#soa` literals working.
5. **Struct member defaults.** `struct { retries: int = 3 }`: `struct_member` accepts `= expression`; `field` accepts `= expression` too so `Cfg :: struct { retries: int = 3 }` in declaration position parses.
6. **Trailing comma in `@(...)` attribute lists.** `@(private, objc_implement, name = value,)`.
7. **`label: #partial switch`.** `label_statement` accepts `partial_switch_statement` as the labeled body. A label cannot precede `when`.
8. **`auto_cast`/`no_alias`/`no_broadcast` on defaulted parameters.** `proc(auto_cast first_vertex := 0)`.
9. **`#force_inline call` operand.** `tagged_call_expression` lets a directive lead a call in expression position, e.g. `loc := #force_inline gl.GetAttribLocation(p, n)`.
10. **Matrix literal keyed elements.** The local key grammar accepts numbers, names, runes, calls, member access, unary and binary arithmetic, and `when` alternatives. Parentheses use the same key grammar. Shifts bind like multiplication, so `(1 << 1 + 1)` means `((1 << 1) + 1)`. The `..<` and `..=` ranges bind less tightly than arithmetic: `{0 ..< 1 + 2 = 7}` ends its range at 3. A bare `..` range stays an error.
11. **`shebang`.** `#!/usr/bin/env -S odin-run` on line 1 of scripts parses as a `shebang` token.
12. **`tag_call` at declaration scope.** `#assert(expr)`/`#config(name, default)` file-scope directives parse as calls on a tag rather than erroring.
13. **`field` vs `struct_member` prefix.** `struct { a, b: T }` shares a prefix with member lists; a declared conflict resolves it.
14. **Literal directive tokens.** `alias('#partial', $.tag)` etc. accepted any `#word` token, so `#force_inline gl.g()` was swallowed by the `#partial` struct-literal prefix. All `alias('#X', $.tag)` sites are literal `'#X'` tokens now.
15. **`union` members take `named_type`.** `union { a: int, b: f32 }{a = 1}`: members are `choice($.named_type, $.type)`.
16. **Directive tags in expressions.** Value directives such as `#procedure`, `#line`, and `#file` are operands. In `trace(#procedure + " text", name)`, the sum is one argument. Prefix directives such as `#force_inline` keep their separate call syntax.
17. **`union` tag operands.** Both grammars parse `U :: union #align(16) { u64, f64, }`. In v1.3.0, `#align(16)` is one opaque `tag`. The vendored `union_declaration` accepts repeated tags with optional operands and parses `(16)` separately as a `parenthesized_expression`.
18. **Inferred declarations.** Only the typed branch allows a directive before the type, so `x: #type = 1` stays an error. The spaced `: =` branch checks the syntax of names and initializers. It rejects `r.x: = 3` and `a, switch: = 1, 2` but allows `true`, `false` and `nil` as names. With multiple names, it accepts a list of two or more expressions or certain single expressions, such as a call, lookup, parenthesized expression or `**v` expansion. The corpus covers `pair() or_break`, `pair() or_continue`, `triple() or_else pair()` and `auto_cast pair()`. It rejects `a, b: = 1` and `x: = ?`. It does not check that the number of values matches the number of names.
19. **Trailing comma in typed `bit_set` literals.** `bit_set` accepts one optional comma after a nonempty element list, on the same line or across lines: `bit_set[Mode]{.A,}`, `bit_set[Mode; u8]{Mode.A,}`. Empty `bit_set[Mode]{}` stays valid. Comma-only and double-comma forms such as `bit_set[Mode]{,}`, `bit_set[Mode]{.A,, .B}`, and `bit_set[Mode]{.A,,}` stay errors. Elements remain `expression`s, so calls in elements stay ordinary call expressions.
20. **Typed variadic `..` in procedure fields.** `variadic_type` is `..` followed by a type, so `proc(xs: ..int)` parses. Bare untyped `..` stays an error in `proc(..)`, `proc(x: int, ..)`, and a procedure-typed struct field result such as `cb: proc() -> (int, ..)`.
21. **Bare `bit_set` type with explicit storage as a call argument.** `call_expression` arguments include `bit_set_type`, so `size_of(bit_set[Mode; u8])` takes the bare type (no `{...}`) as one argument and `measure(bit_set[Mode; u8], 2)` keeps `2` as a second argument. The storage after `;` is a `type`: `size_of(bit_set[Mode;])` stays an error. `_matrix_call`, the call form used for matrix keys, lists `bit_set_type` among its arguments too; a bare `bit_set` type is not itself a `_matrix_operand`.

## Upstream status

- Upstream master is one commit past v1.3.0: `d2ca8efb4487e156a60d5bd6db2598b872629403` (PR #24, merged, unreleased) lets `named_type` start with a list of identifiers. It is not taken because it is a regression. `type` and `named_type` are both `prec.right` at precedence 0, so after an identifier with `,` as lookahead the generator silently shifts into the `named_type` name list. Unnamed result tuples (`f :: proc() -> (int, bool)`) and procedure-typed struct fields with a bare return type (`cb: proc(x: int) -> int,`) then fail. With a following field, the field is read into the return type instead. Over 2,076 corpus `.odin` files, 159 files that are clean on plain v1.3.0 fail on plain master. With this patch on top of master, 244 files that are clean on the vendored grammar fail. In both cases no file is fixed. On upstream master plus this patch, the `union` member hunk (change 15) shares its state with `union_declaration` through the declared `[union_declaration, union_type]` conflict, so `U :: union #align(16) { u64, f64, }` fails too.
- Open PR #37 (head `54535cad`) is byte-identical to the unary `**` operator line. Open PR #34 (head `704d6067`) adds an optional initializer to `_for_in_expression`, a more general form of change 2. Open PR #38 (head `8c8bec92`) allows a tag after `do`, next to the tag-statement hunks. None is merged, so the patch keeps these lines.
- Withdrawn upstream PR #41 allowed optional semicolons on clauses and so took separators from following statements. The local continuation takes a `;` only before an `else` clause.
- The inferred declaration split from upstream PR #43 (`22bb063b639a50b6e31549d7d38ae46b4f5a63ed`) applies only to spaced `: =`. Compact `:=`, procedure expressions and SIMD types follow sloplint `main`, which differs from upstream v1.3.0:
  - Sloplint `main` and this grammar reject `proc := 2` and `a, proc := 1, 2`, as Odin does. Upstream v1.3.0 accepts both.
  - Both vendored grammars treat procedure literals as general expressions, including immediate calls such as `proc() {}()`. They parse `p := proc() {} if a else proc() {}` and `x := proc() -> int { return 1 }() + 1`. Upstream v1.3.0 reports errors on both.
  - Both vendored grammars accept `transmute(#simd[4]u32)v`. For `v: #simd[4]f32`, they produce a `simd_type` node where upstream v1.3.0 produces a `tag` and an `array_type`.
- Upstream PR #45 was withdrawn: its shared expression key grouped `0 ..< 1 + 2` as `(0 ..< 1) + 2` and accepted `..`. The local key grammar applies only inside matrix literals.

## Known remaining gaps

After a continuation the parser accepts a line break between `else` and `do` (`else` followed by a newline and `do h()`), which Odin rejects. The ordinary conditional rules can still accept a bare block after `else do` in `if a {g()} else do {g()}`. An initializer such as `else if x: = b; x do g()` can still fail. In the general expression grammar, the `if` form of the procedure ternary above labels its first operand as the condition instead of the consequence.

Other reported gaps include `"""` multiline strings (upstream PR #39), nested call-style polymorphic types such as `Maybe(MessageHandler(Box))` (upstream issue #30).

The simple forms `map[K]V{x = 1}`, `C :: #soa^Particle` and `f :: proc() -> T where true ---` parse on both sloplint `main` and this grammar. They do not demonstrate gaps in keyed map literals, `#soa` pointers or procedure declarations with `where`.
