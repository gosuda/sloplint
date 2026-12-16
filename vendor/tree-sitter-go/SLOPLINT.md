# tree-sitter-go, patched for sloplint

Date: 2026-10-20.

## Origin

- Upstream repo: https://github.com/tree-sitter/tree-sitter-go
- Upstream tag: v0.25.0 (commit 1547678a9da59885853f5f5cc8a99cc203fa2e2c)
- Published crate: tree-sitter-go 0.25.0. Name and version are unchanged.
- Upstream fixes, both open and unmerged, cherry-picked onto the tag in a
  scratch clone (upstream authorship preserved, both apply cleanly):
  PR #202 commit e97394289ad02c28ca4c60ad1ed2673b9cb90661 (Jake Howard,
  2026-11-11, "Accept an expression as the first argument of new (Go 1.26)",
  PR head e9739428) for G1, and PR #198 commit
  9c4b08267126b75137ae868c59f40230bb18dfb0 (YodaLee, 2026-08-18, "Add
  support type parameter to method_declaration", PR head 2a37d91d) for G2.
  PR #190 (shadowed make/new) overlaps #202's hunk with an alternative
  rework and is not taken; it stays watched (see Behaviour changes).
- Files copied unchanged from the published crate: Cargo.toml, LICENSE, README.md,
  tree-sitter.json, bindings/rust/lib.rs, bindings/rust/build.rs, queries/*.
- Changed: grammar.js, src/ (regenerated), test/corpus/literals.txt (one expectation).
- Added: test/corpus/sloplint_*.txt, sloplint-grammar.patch, this file.
- The upstream test/corpus is vendored so `tree-sitter test` runs in this directory.

## How src/ is generated

- Tool: tree-sitter-cli 0.27.1.
- Command, run in this directory: `tree-sitter generate`
- JS runtime: node v26.12.0 (the default). `--js-runtime native` gives byte-identical
  output. Regenerating twice gave identical files.
- Regenerating the unpatched upstream grammar with 0.27.1 does not reproduce the published
  src/ byte for byte. The header comment differs, array.h differs, and node-types.json
  drops the `_type` supertype entry (`_type` is both a supertype and inlined, and 0.27.1
  warns and ignores the supertype). These differences exist without any sloplint patch.

## Local grammar changes

Apply `patch -p1 < sloplint-grammar.patch` to the upstream grammar.js.
The LoGOs patch takes the resulting file as its base and preserves its
own grammar. Regenerate the Go parser before running `tree-sitter test`.

- G1 extends the upstream value form of `new` to shadowed calls. A spread
  argument must be last. Parenthesized `new` and `make` accept type literals
  without changing the expression reading of `(new)(x)`.
- G2 accepts generic method declarations. Selectors can also yield instantiated
  method values without a call, as in `S[T1, T2]{}.n[T3, T4]`. Ordinary
  indexing still takes precedence over single-argument instantiation.
- G3 keeps named method-expression bases as expressions and accepts
  parenthesized type literals such as `(*[3]int).f` as syntax.
- G4 accepts empty initializers, extra semicolons and nested labels. A labeled
  empty statement supplies its own terminator. A bare label can end a block
  but cannot stand immediately before a `case` or `default` clause.
- G5 accepts a const group whose last spec has no explicit semicolon before `)`.
- A general comment with a newline can terminate a declaration or statement.
  A comment on one line cannot replace a separator.
- A parameter list uses either named or unnamed declarations. This keeps
  `true, false int` in a single declaration. Only the last parameter can be
  variadic. The upstream example with two variadics is a rejection test.

The grammar corpus checks node roles. The Rust tests in
`crates/sloplint-syntax/tests/grammar_gaps/go.rs` check the facts those nodes
produce. Neither gate substitutes for Go type checking.

### G2 check against the Go toolchain

- Installed toolchain: go1.27.2 linux/amd64.
- A throwaway module outside target/ with `go 1.27` in go.mod, holding
  `type O[T any] struct{}` and `func (O[T]) G[U any](u U) U { return u }`, builds with
  `go build ./...` (exit 0). A call `o.G[int](3)` also builds.
- The same module with `go 1.26` fails: `generic method requires go1.27 or later (-lang
  was set to go1.26; check go.mod)`.
- So generic methods are valid in the latest released Go, and G2 is patched.

## Behaviour changes to know about

- The upstream corpus case "String literals" in test/corpus/literals.txt holds a
  deliberately broken string literal. Error recovery now yields a lone `const_spec` for
  `e` plus an `ERROR` for the string content, where it used to yield one `ERROR` that also
  held `e`. Both trees contain an `ERROR`. sloplint reports `meta/parse-error` on the
  corpus input before and after; the reported position moves from line 8 column 3 to
  line 8 column 5. The vendored literals.txt expects the new tree. With the unmodified
  upstream literals.txt the patched grammar passes 66 of 67 cases.
- `new(true)`, `new(false)`, `new(nil)` and `new(iota)` now yield a `true`, `false`, `nil`
  or `iota` node. They used to yield a `type_identifier`. The Go adapter reads neither.
- `;;;` runs yield one `empty_statement` per extra `;`. A trailing comment after a final
  empty statement now sits after the `statement_list`, not inside it.
- Upstream PR #190 (open, "Fixed call parsing for shadowed make/new") reworks
  the same `special_argument_list` area with a `builtin_argument_list`
  alternative instead of the in-place `choice` taken here from PR #202. The
  two do not compose, so #190 is not taken; it stays watched for the case
  of a shadowed `make`/`new`.
- Real sloplint binaries, built from the unpatched and the patched grammar, run with
  `--no-cache --format json --fail-on never --rule meta/parse-error`. Go files that report
  `meta/parse-error`: 164 to 121 under ~/go/pkg/mod (75625 files), 148 to 118 under
  ~/compiler, 0 to 0 under ~/.cargo/registry. Compared as sorted path sets over all
  languages, no file reports a parse error with the patched grammar that did not report
  one before, and 43 and 30 Go files stop reporting.
- The same two binaries over 40000 generated expressions, compared with `go/parser`: 16
  inputs parse with the unpatched grammar and fail with the patched one. All are of the
  `nil[..]` or `true[..]` kind above. Over 30000 generated statement lists and 8000
  generated const, type and function groups, none parses with the unpatched grammar and
  fails with the patched one while `go/parser` accepts it.

## Error visibility

The analyzer reports the first visible `ERROR` or `MISSING` node. If only
`has_error()` reveals the missing terminator, it reports `meta/parse-error`
at the root end. This position can be later than the actual error.

## Remaining syntax limits

- Some `go/parser` inputs that fail type checking remain outside the
  expression grammar. For example, `[]int.f` can denote a slice whose
  element type is `int.f`, used where a value is required.
