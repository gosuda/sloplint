SLOPLINT NOTES FOR VENDORED tree-sitter-rust
=============================================

Upstream repo: https://github.com/tree-sitter/tree-sitter-rust
Published crate commit: e2bee853694a1d3e0f6ef308fe3674542fec95d7.
Upstream tag: v0.24.2 points to 77a3747266f4d621d0757825e6b11edcbf991ca5.
Published crate: tree-sitter-rust 0.24.2 (name and version unchanged).
Regenerated: 2026-12-13 with tree-sitter-cli 0.27.1.

Regenerate from the patched crate sources with tree-sitter-cli 0.27.1:

  tree-sitter generate --abi 15 --js-runtime native

Regenerated files: src/parser.c, src/grammar.json, src/node-types.json,
src/tree_sitter/array.h. The array.h change is the CLI 0.27.1 bundled
runtime header (C++ decltype cast fix); scanner.c is byte-identical to
upstream. The full grammar.js diff against the published crate is saved in
sloplint-grammar.patch. Guard cases live in
test/corpus/sloplint_cases.txt (27 cases, upstream corpus format).

Why vendored: several valid Rust constructs fail to parse with 0.24.2
and make sloplint skip whole files with meta/parse-error. Each fix below
was validated against rustc (editions 2015, 2021, 2024): a construct was
only accepted when rustc parses it too.

Grammar.js changes, one bullet per construct fixed:

- Row 1: `associated_type` takes an optional `visibility_modifier`, so
  `pub type Foo;` parses inside `extern` blocks. The node kind stays
  `associated_type` with the same fields.
- Row 2: `macro_invocation` and `generic_function` heads accept a
  primitive name (`str![""]`, `u16!(..)`, `f32::<T>`) aliased to
  `identifier`. `generic_type_with_turbofish` accepts a primitive head
  (`u8::<T>::new()`).
- Row 3: `macro_invocation` head accepts `try` (`try!(foo())`), aliased
  to `identifier`.
- Row 4: `where_predicate` left side accepts `unit_type`
  (`where (): Trait<T>`), `function_type`, and `macro_invocation`.
- Row 5: `~` added to TOKEN_TREE_NON_SPECIAL_PUNCTUATION (`foo![~]`).
- Row 6: a lone `$` (lower precedence than repetition `$()`) is allowed
  in token trees and token tree patterns (`[$]`, `$ crate::Foo`).
- Row 7: attributes allowed before non-first tuple expression elements,
  struct pattern fields, and closure parameters.
- Row 8: `struct_item` accepts a where clause before a bare `;`
  (`struct S<T> where T: Send;`).
- Row 9: function parameters accept repeated attributes.
- Row 10: `type_arguments` accepts `negative_literal` (`R<-5, 5>`).
- Row 11: `\u{...}` escapes accept underscore separators (`\u{0__}`).
- Row 13: `const_item` and `static_item` names accept
  `_reserved_identifier` (`pub const default: u8`). The `const default`
  ambiguity with function modifiers is a declared conflict; the wrong
  GLR branch always dies on the next token.
- Row 14: `generic_function` head accepts `_reserved_identifier`
  (`union::<H>()`, `raw::<H>()`).
- Row 15: `_type` accepts a bare `_reserved_identifier` aliased to
  `type_identifier` (`fn f(x: raw)`); `captured_pattern`,
  `generic_pattern`, and `tuple_struct_pattern` accept reserved heads
  (`raw @ _`, `let raw::<u8> = 1;`).
- Row 16: the `<=` operator is a higher-precedence token so it wins over
  the type-argument `<` after a scoped type in an `as` cast
  (`x as libc::c_int <= 3`). `<<` still lexes as two `<` (rustc rejects
  `x as T << 3` too, so the grammar agrees).
- Row 17: `dynamic_type` accepts a leading lifetime
  (`Box<dyn 'a + Send>`). `impl 'a + Send` already parsed via
  `bounded_type` and is unchanged.
- Row 18: `range_expression` accepts a prefix `..=` (`..=5`,
  `|end| ..=end`). Without it `..=5` silently misparsed as an
  assignment of `5` to the range `..`, and `..=end` failed outright.
- Row 18 (cont.): In `0..[1, 2, 5][i]`, the index belongs to the
  range endpoint. This also applies to `..=` and to ranges with no
  lower bound. An incomplete index and `0..1..3` remain syntax
  errors. See `indexed_array_range_half_open_endpoint_parses` in
  `crates/sloplint-syntax/tests/grammar_gaps/rust.rs`. With
  tree-sitter-cli 0.27.1 and ABI 15, all 27 local cases passed.
- Row 19: a where predicate may end in a bare colon with empty bounds
  (`where C: {}`). This is a declared conflict; the empty branch only
  applies before `,` or a block and never before a bound.
- Row 20: `function_modifiers` accepts `safe`; `static_item` accepts
  `safe` and `unsafe` (`safe fn foo();` in `unsafe extern` blocks).
  `safe` was added to `_reserved_identifier` so existing uses of `safe`
  as a variable, field, parameter, or type name keep parsing.
- Row 21: `struct_pattern` accepts a turbofish type
  (`let R::<u8> { s, e } = r;`).
- Row 21 (cont.): `field_pattern` accepts a decimal tuple index as a field name in the colon form (`let S { 0: a, 10: b, .. } = s;`, nushell `TypeMismatch { 0: expected, 1: found, .. }`). Only `0` and `[1-9][0-9]*` are accepted; hex, suffixed, underscored, leading-zero, negative, float and shorthand indices stay errors, as rustc rejects them. The `ref`/`mut` prefix moves to the shorthand form only, so `ref 0: a`, `mut 0: a` and `ref a: b` are errors, as in rustc.
- Function pointer and callable trait casts accept inferred reference
  targets, as in Deno's `Box<dyn Fn(&_, &_) -> _>` and Wasmtime's
  `fn(&_)`. Function types use parameter names or `_` before a colon,
  not destructuring patterns. This keeps `_` inside `&_` in type
  position, including in tuples and slices. Definitions still parse
  `&_: &u8` as a reference pattern and reject `fn missing(&_) {}`.
  This local patch preserves the `parameters`, `parameter` and
  `variadic_parameter` nodes and their fields. The reproductions come
  from the public Rust corpus. No upstream patch was used.

- Closure parameters accept a trailing comma after the last parameter. A comma without a parameter, doubled separators and a missing closing bar remain errors.
- Type paths accept an explicit `::` before generic arguments. This
  includes nested applications such as `Vec::<Option::<u8>>::new()`,
  argument and result types, and trait bounds. These paths keep the
  `generic_type` node. The Rust grammar gap tests reject incomplete
  type arguments. The syntax controls use rustc 1.100.0, edition 2024.

The original regression cases are in
test/corpus/sloplint_cases.txt.

Constructs known still failing (deliberately, rustc rejects them too):

- Attributes in tuple patterns: `let (a, #[cfg(x)] b) = t;`.
- Bare `<` after `as` on a scoped type: `x as libc::c_int < 3`.
- `<<` after `as`: `x as T << 3`.

No change needed:

- Row 12 (cargo-script frontmatter) and row 22 (nightly-only syntax):
  out of scope, unchanged.

Adapter stability: node kinds and fields used by
crates/sloplint-syntax/src/lang/rust.rs are unchanged. Trees of
previously valid code are byte-identical to the stock grammar except
`try!(...)`, which changed from an ERROR recovery to a clean
`macro_invocation`. Empty where bounds produce a `where_predicate`
without a `bounds` field; the adapter never reads that field.

Corpus results with tree-sitter-cli 0.27.1 `tree-sitter test`:

- Before (pristine v0.24.2 checkout): 151/151 pass.
- Before the numeric tuple-field change: 151/151 upstream and 22/22 local cases passed.
- With inferred function parameters: 27/27 local cases passed. The two
  new positive cases also compile with rustc 1.100.1 in editions 2015,
  2021 and 2024. This vendored copy contains only the local cases.
- One interim regression during development (`impl 'a + Clone` tree
  shape) was caught by the corpus and reverted before vendoring.
