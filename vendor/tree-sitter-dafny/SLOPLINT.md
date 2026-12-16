# tree-sitter-dafny, vendored for sloplint

Date: 2026-11-19.

## Origin

- Upstream repository: https://github.com/hath995/tree-sitter-dafny
- Upstream revision: `8085572ab23ba703a1f5c1cf753136a3508c68a6` (HEAD `main`,
  commit date 2026-06-30; no tags or releases exist).
- Published crate: tree-sitter-dafny 0.1.0 (crates.io, updated 2026-06-30).
  The crate's `.cargo_vcs_info.json` records sha1
  `8085572ab23ba703a1f5c1cf753136a3508c68a6`, so the published crate is the
  pinned revision. Name and version are unchanged.
- This directory is the published crate plus the files the crate omits:
  `LICENSE` (MIT, fetched from the upstream repository at the pinned
  revision; the crate ships no license file), `grammar.js`, `src/`
  (`parser.c`, `grammar.json`, `node-types.json`, `scanner.c`,
  `src/tree_sitter/`), `bindings/rust/`, `queries/`, `tree-sitter.json`,
  `README.md`. Dropped from the crate: `Cargo.toml.orig`, `Cargo.lock`,
  `.cargo_vcs_info.json`. `Cargo.toml` is the crate's manifest with one
  change: the `tree-sitter` dev-dependency is bumped to `0.25` so the
  standalone `test_can_load_grammar` can load the ABI-15 `parser.c` (the
  workspace itself uses tree-sitter 0.27).
- `sloplint-grammar.patch` holds the local grammar diff versus the pinned
  upstream revision: stray `;` is tolerated after a top-level declaration
  (`source_file` and `module_body` repeat `seq($._top_decl, repeat(prec(-1, ';')))`,
  so a leading `;` before any declaration still errors), and decl/spec
  rules ending in `optional(';')` are wrapped in `prec.right` so the `;`
  binds to the declaration rather than reading as a stray. Object and array
  allocations share a type rule so that the dimensions in
  `new Types.Item[Width()]` stay inside the allocation. Block comments are
  an external scanner token that follows Dafny 4.11's nested comment
  scanner: `/*` and `*/` pairs nest, `/** ... **/` and star banners close
  at the first balancing `*/`, and an unterminated comment stays a parse
  error. The upstream regex token ended `**/` late and could swallow code
  up to a later `*/`. `string_literal` is one token, so a `/*` inside a
  string cannot open a comment. Variable declarations take attributes
  where Dafny 4.11's parser does: before each later variable
  (`var lo, {:ghost} hi := Pick();`), before `:|`
  (`var n {:trigger P(n)} :| P(n);`, also in `var` let expressions) and
  after `:| assume` (`:| assume {:axiom} e`). Apply the patch to upstream
  `grammar.js`, `src/scanner.c`, `test/corpus/sloplint_block_comments.txt`
  and `test/corpus/sloplint_var_attributes.txt`, then regenerate `src/`.

## Why

Dafny is a verification-aware language with no tree-sitter grammar in the
existing set. This grammar follows Dafny's EBNF reference grammar and parses
the language's declaration, statement, and expression forms, including the
specification clauses (`requires`, `ensures`, `invariant`, `decreases`) that
the sloplint adapter deliberately leaves unmapped.

Dafny proof statements can precede an operand. In `a ==> assert b; b`, the
assertion and the resulting expression belong to the right side of the
implication. The expression after the semicolon is required.

In `requires` and `assert`, a colon distinguishes a decimal label from the
first operand of a comparison. A label can also name a loop. Only one
underscore can separate adjacent digits. Hexadecimal and real literals cannot
name labels. `ensures` and `invariant` do not take labels. An assertion in an
initializer must have a result expression.

## Regenerating src/

- Regenerate with `tree-sitter generate --abi 15` from this directory
  (tree-sitter CLI 0.27.1). The committed `src/parser.c` carries
  `#define LANGUAGE_VERSION 15` and `EXTERNAL_TOKEN_COUNT 16`; the
  tree-sitter 0.27 runtime used by sloplint loads ABI 15.
- `src/parser.c` is 104,386,106 bytes (`STATE_COUNT 42054`), below GitHub's
  100 MiB blob limit, so it is committed plain (no `parser.c.zst` packing,
  no `.gitignore`).
- `src/scanner.c` is upstream's external scanner for context-sensitive
  tokens (generic brackets, `|` cardinality/comprehension families, `>>`
  split-close) plus the nested block comment token from
  `sloplint-grammar.patch`.
- Upstream `test/` holds only `test/parse-suite.js`, a node runner script,
  not a tree-sitter corpus. `test/corpus/sloplint_block_comments.txt`
  holds the six local block comment cases and
  `test/corpus/sloplint_var_attributes.txt` the seven variable attribute
  cases, so `tree-sitter test` runs those thirteen cases. Adapter-visible
  shapes are pinned by `crates/sloplint-syntax/tests/grammar_gaps/dafny.rs`.

## Node kinds the sloplint adapter reads

Constructor calls accept named arguments such as `new Plan(weight := Scale(factor := 3))`. Array dimensions still require expressions.

From `src/node-types.json` (324 entries, 178 named; the pinned revision
has 326, and the token `string_literal` drops its anonymous `"` and `""`
entries).
Only `call_expression` (`function`, `type_arguments`) and the declaration
nodes (`method_decl`, `function_decl`, `constructor_decl`, `iterator_decl`,
`class_decl`, `trait_decl`, `datatype_decl`, `newtype_decl`,
`synonym_type_decl`, `datatype_formal`, `formal`, `local_var_decl`,
`module_definition`, `module_import`, `module_export`) define fields; every
other kind the adapter reads is field-less, so the adapter uses positional
named-child access throughout.

## Known gaps

- Float literals `.5` / `42.` (leading/trailing-dot forms).
- Empty `match` expressions/statements.
- Backtick frame expressions in `reads`/`modifies` clauses.
- Digit-leading member names and a few other `Remaining Known Issues`
  entries (~1.5% of the grammar's 1,400-file corpus).
- Attributes after `else` and after a right-hand side
  (`var q := p {:myAttr p};`).
- `@` attributes are accepted wherever `{:...}` attributes are, although
  Dafny 4.11 rejects them inside statements (`var k @A :| P(k);`).
- Some long arithmetic or relational chains, such as a six-line `calc`
  over products, error even though Dafny 4.11 accepts them.

## Size

- `src/parser.c`: 104,386,106 bytes (`STATE_COUNT 42054`).
- `src/scanner.c`: 11,906 bytes.

## Compiler warnings

The `cc` build (`-Wall -Wextra`) reported warnings here. `src/scanner.c` drops `is_type_keyword` and `is_cardinality_expression`. Upstream defines both and calls neither, so `-Wunused-function` fired. `sloplint-grammar.patch` carries the change.
