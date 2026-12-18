# tree-sitter-tlaplus, vendored for sloplint

Date: 2026-11-19.

## Origin

- Upstream repository: https://github.com/tlaplus-community/tree-sitter-tlaplus
  (community-owned, mirrored on SourceHut).
- Upstream revision: `add40814fda369f6efd989977b2c498aaddde984` (HEAD of `main`
  on 2026-11-19; commit date 2026-02-08, `scanner: remove erroneous
  array_delete on const parameter`).
- Latest release at pin time: `v1.5.0` (2024-10-20). HEAD is pinned instead of
  the release because two scanner correctness fixes postdate it
  (`8d749f9a fix(scanner): correct UB in nested_scan`, 2026-01-22, and the
  `add40814` fix above). The external scanner handles nested proofs and
  conjunction/disjunction lists, which is exactly the nesting the linter
  measures, so the fixes are linter-relevant.
- Licence: MIT (`Copyright 2020 Andrew Helwer`).
- Copied verbatim from upstream: `grammar.js`, `src/` (including the
  committed `parser.c` and `src/scanner.c`), `bindings/rust/`, `Cargo.toml`
  (plus one empty `[workspace]` table, which keeps `cargo fmt --all` from
  claiming the package for the parent workspace), `LICENSE`, `queries/`,
  `tree-sitter.json`, `test/corpus/`, `test/examples/Highlight.tla`.
- Dropped: `bindings/{c,go,node,python,swift}/`, editor and packaging files
  (`.github/`, `Makefile`, `Package.swift`, `binding.gyp`, `pyproject.toml`,
  `setup.py`, `shell.nix`), `integrations/`, `test/{consumers,
  crash_regressions,dependencies,examples/external,fuzzing,sanitize,
  run-corpus.*}`. The `external` examples submodule (github.com/tlaplus/examples)
  is not fetched.
- `sloplint-grammar.patch` holds the local changes below (S1-S5) plus the
  corpus expectations they flip. `grammar.js` is otherwise byte-identical to
  upstream HEAD.

## Regenerating src/

- Tool: tree-sitter-cli 0.24.7 (`/home/alpha/repos-devtool/tasks/tools-ts/bin`).
  Command, run in this directory: `tree-sitter generate --abi=14` (warning-free),
  then `tree-sitter test`. ABI stays 14, so the runtime keeps loading the
  parser as-is.
- `src/parser.c` is about 43 MB (`STATE_COUNT 6562`), committed uncompressed.
- `src/scanner.c` handles nested proofs, conjunction/disjunction lists and
  PlusCal clause separators. See S2 and S4 below.

## Changes to grammar.js

S1, empty files parse clean: the second `source_file` alternative uses
`repeat($._unit)` instead of `repeat1($._unit)`, so a file with no content
matches with zero units instead of erroring. The first alternative still
needs a module and the third a PlusCal algorithm, so the empty parse is
unambiguous, and every non-empty file parses exactly as before.
`test/corpus/modules.txt` flips the `Blank File Parse Error` `:error` case
to `Blank file parses clean` with `(source_file)`.

## Test

Run in this directory (`XDG_CACHE_HOME` pointed outside the checkout):

- `tree-sitter test` with CLI 0.24.7: 395 positive cases and 32 expected errors pass
  (3 committed `:skip` markers in `jlist.txt`, `labels.txt`, `proofs.txt`,
  applied upstream; `:error` cases pass as expected failures).
- `test/examples/Highlight.tla` parses with no `ERROR` or `MISSING` node
  (also pinned by `crates/sloplint-syntax/tests/grammar_gaps/tlaplus.rs`).
## Node compatibility

Node kinds and fields read by `crates/sloplint-syntax/src/lang/tlaplus.rs`:

- `operator_definition` (fields `name`, `parameter`, `definition`),
  `function_definition` (fields `name`, `definition`; `quantifier_bound`
  children are parameters), `recursive_declaration`,
  `pcal_macro_decl` (fields `name`, `parameter`), `pcal_procedure`,
  `pcal_process` (field `name`), `theorem` (field `name`).
- `operator_args` (function-like parameters), `quantifier_bound`
  (fields `intro`, `set`: bound-quantifier parameters).

## Mapping

See the `lang(tlaplus)` commit. Function-like units: `operator_definition`,
`function_definition` (parameters from `quantifier_bound` intros), `theorem`,
PlusCal `pcal_macro_decl` (parameters from `parameter` identifiers),
`pcal_procedure` (parameters from `pcal_proc_var_decl`) and `pcal_process`.
Parameters: `operator_args` and `quantifier_bound` intros. Branches:
`if_then_else`, PlusCal `pcal_if`/`pcal_either`, `case` with
`case_arm`/`other_arm`. Loops: bounded and unbounded quantification
(TLA+ has no loop statements) and PlusCal `pcal_while`; PlusCal `pcal_with`
is a scoped binding. Imports: `extends` and `instance`. Comments: `comment`
and `block_comment`. Calls: `bound_*_op`, `bound_op`, `prefixed_op`,
`function_evaluation`, `pcal_macro_call` and `pcal_proc_call` (callee names
only; argument shapes are unmapped, so message-content and dynamic-symbol
rules stay silent). Declarations: `variable_declaration`,
`constant_declaration`, `recursive_declaration`, PlusCal `pcal_var_decl`;
writes: PlusCal `pcal_assign` targets.
Unmapped (no honest counterpart, never force-fired): proofs (`_proof`
family: `proof_step`, `assume_prove`, `have_proof_step`,
`witness_proof_step`, `take_proof_step`, `pick_proof_step`,
`suffices_proof_step`, `qed_step`, `terminal_proof`, `non_terminal_proof`,
`use_body*`, `case_proof_step`, `definition_proof_step`), conjunction and
disjunction lists (`conj_list`/`disj_list` and items: idiomatic structuring,
not branches), strings (the linter has no string role), `match_arm`
scrutinees (TLA+ `CASE` has guards, not a scrutinee expression), and theorem
proofs bodies.

## Known limits

- Correctness is approximate by the grammar's own statement (README `Aims &
  Capabilities`): valid TLA+ parses correctly; invalid TLA+ parses
  approximately correctly. It is not a checker backbone.
- PlusCal parses only inside block comments (`block_comment` children include
  `pcal_algorithm`); line-comment PlusCal is comment text.
- The corpus `nonstandard/` cases pin comment-embedded and fragment shapes;
  three corpus cases stay `:skip`ped upstream.

S3, PlusCal declarations (2026-11-20 dogfood corpus):

- `pcal_p_definitions` / `pcal_c_definitions` are `repeat1(choice(
  definition, recursive_declaration))`: `RECURSIVE Op(_)` (the placeholder-arity forward declaration)
  is legal in a `define` block (jb567-style specs) and previously
  errored at `RECURSIVE`.
- New `pcal_fifo_decls`: `fifos`/`fifo`/`channels`/`channel` declarations
  alongside `variables` in P- and C-syntax algorithms
  (`fifos q1, q2;`, indexed `fifos ch[Agents]`), which the base grammar
  never admitted; fugue-style specs carry them. The declaration keywords
  remain usable as variable names (`variables channel = 1;`): keyword
  literals shadow `word` identifiers wherever both are valid, so
  `pcal_var_decl` aliases them back into `identifier` position and a
  `[$.pcal_var_decls]` self-conflict lets lookahead split
  `name =` (variable) from `name ident` (fifo/channel declaration).

S4, PlusCal statement and declaration boundaries (2026-12-13):

- Global and process variables accept a final comma as well as a semicolon.
  In P syntax, `begin` ends a procedure's local declarations even without
  a separator. In C syntax a bare final local can precede `{`, but an
  initializer needs a comma or semicolon. The procedure, parameter and
  local declaration nodes retain their existing names and fields.
- A C branch may end with `;` before `else` or `or`. The scanner marks
  only the semicolon, looking through whitespace and comments for the
  complete keyword. The grammar keeps right association, so an inner
  `if` takes its `else` and an inner `either` cannot donate its last
  `or` to an incomplete outer statement. Ordinary statement separators
  and labels such as `order:` stay separate.
- `goto "Label"` and `goto "Done"` expose the identifier inside the
  quotes as `statement`, just as unquoted jumps do. Label resolution
  belongs to the translator.
- Local patch, checked against `pcal.trans` 1.11 in TLA+ tools 1.7.4.
  Public examples include `BloemenSCC`, `CallReturn2`, `CEither1`,
  `FindOp`, `ghostferry` and `OpenAddressing.ConcurrentFlusher`.
  `test/corpus/pluscal/sloplint_boundaries.txt` keeps eight positive
  and nine invalid examples. The version 1.5 option that permits
  `fair { ... }` is not modeled; the default translator rejects it.

S5, instance-prefixed operator symbols as operator arguments (2026-12-14):

- `_op_or_expr` accepts `M!\oplus`, `A!B!^+` and `I!-.` (the
  GeneralInfixOp, GeneralPostfixOp and GeneralPrefixOp forms of the
  Specifying Systems grammar) through a hidden `_prefixed_op_symbol`
  rule aliased to `prefixed_op`, whose `op` field is the operator
  symbol. Only argument, `WITH` substitution and `DEF`/`DEFS` positions
  admit it; ordinary expressions and `M!+(a, b)` are unchanged. No new
  token or conflict: the existing `[$.subexpr_prefix]` conflict covers
  the shared prefix.
- `crates/sloplint-syntax/src/lang/tlaplus.rs` records no call for this
  shape, because its `op` child has a named child and no `name` field.
- SANY 1.7.4 (TLA+ tools 1.7.4) accepts `Apply(I!\oplus, x)`,
  `Neg(I!-.)`, `WITH Plus <- I!\oplus` and `BY DEF I!\oplus` and rejects
  `Apply(I!, x)`. Public examples are `ModuleSemanticsTheorems`
  (`BY DEF Cases!\oplus`) and `test219` (`OOp5(COp!@!++, ...)`).
  `test/corpus/sloplint_prefixed_op_args.txt` keeps two positive and
  two invalid examples.
- `\mod` is not an operator lexeme: SANY 1.7.4 lexes `5 \mod 3` as
  `5 \ mod` and rejects `u \mod v == u`, although its synonym table
  lists `\mod`. The grammar keeps rejecting it.

## Changes to src/scanner.c

S2, bounded `nested_scanner_serialize`: the serializer used to write the
full context stack unconditionally, overflowing
`TREE_SITTER_SERIALIZATION_BUFFER_SIZE` (1024, `src/tree_sitter/parser.h`)
when a deeply nested proof/PlusCal state ran up the serialized size, and
`nested_scanner_deserialize` then read stale bytes as the context count.
Now every context keeps its 4-byte size slot (reserved up front, so the
accounting cannot overflow) and each context's contents are written only
when they fit — a context that does not fit gets a zero size slot and
deserializes as an empty context at the right nesting depth, preserving
the block structure instead of truncating the stack. The wire format is
unchanged: `nested_scanner_deserialize` reads the depth, N sizes, N-1
contents, and the current context exactly as before. Only a stack deeper
than the size slots alone can hold drops the outermost contexts.
