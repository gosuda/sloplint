# tree-sitter-scala, vendored for sloplint

## Origin

- Upstream: https://github.com/tree-sitter/tree-sitter-scala, HEAD `master`
  at merge `01876d1` ("Merge pull request #759", 2026-11-23). The manifest
  (`vendor/grammars.toml`) pins this commit; no published crate matches it
  (Cargo metadata at the pin says `0.26.14`, unreleased), so the crate fields
  stay empty and the Cargo metadata is taken verbatim from upstream.
- Previous base was tag `v0.26.3` plus a 1985-line self-written patch.
  The rebase absorbs everything upstream fixed since: releases v0.26.4
  through v0.26.13 and the unreleased fix PRs #752 (extension clauses on
  the next line), #753 (polymorphic function bodies), #755 (infix star
  inside parentheses), #756 (empty colon body before an end marker),
  #758 (argument clause on a deeper line), #759 (end marker after
  semicolon lines). Node kinds are unchanged from v0.26.3 to HEAD, so the
  Scala adapter needs no changes.
- Copied verbatim from upstream: `Cargo.toml`, `Cargo.toml.orig`,
  `Cargo.lock`, `LICENSE`, `README.md`, `bindings/`, `queries/`,
  `tree-sitter.json`, and `test/corpus/*.txt` (10 files).
- Changed: `grammar.js` and `src/scanner.c` (see `sloplint-grammar.patch`),
  and `src/` regenerated.
- Added: `test/corpus/sloplint_endnew.txt`, `sloplint_parenif.txt`,
  `sloplint_instar.txt`, `sloplint_oplam.txt`, `sloplint_multipat.txt`,
  `sloplint_softkw.txt`, `sloplint_enum.txt`, `sloplint_opcmt.txt`,
  `sloplint_iftry.txt`.
- Removed: `scala.so` (a stale build artifact with no references).

## Regeneration

- Tool: tree-sitter CLI 0.27.1 (pinned binary), run in this directory:
  `tree-sitter generate --abi 15`. Give the run a private `TREE_SITTER_LIBDIR`
  and an isolated `XDG_CACHE_HOME`.
- The generation reports the same warnings as pristine upstream HEAD:
  two `_definition`/`_pattern` supertype-inlined notes and one
  pre-existing unnecessary-conflict note
  (`_simple_expression`, `_single_lambda_param`).
- Test: `tree-sitter test` in this directory: 374/374 (upstream cases
  plus the sloplint files below).

## Changes to grammar.js

A generator can have consecutive guards without a semicolon. For example, `for (x <- xs if present(x) if allowed(x)) yield send(x)` retains both guard calls.

- Scala 3 permits Unicode decimal digits after the first character of an identifier, including in string interpolation. A digit cannot start the identifier.
- A single non-ASCII mathematical operator can name a value or method, including `⁄` and `⦁`. The Scala 2 arrow `⇒` remains a lambda arrow.

Kept hunks (each names the shape it fixes; none of these parses cleanly
on pristine HEAD):

- Scala 2 can use `enum`, `given` and `export` as infix and postfix
  operator names. An enum declaration still needs its header and body.
- SC-MULTIPAT: `val_definition`/`var_definition` take a comma-separated
  pattern list (`val a2_1, List(a2_2) = …`; SLS PatDef). Successors after
  the first comma exclude unparenthesized infix patterns, so
  `val a, b | c` stays an error. New `_comma_definition_pattern` rule
  plus three declaration conflicts. The pure name list keeps its
  `identifiers` node; `decl_names` in the adapter filters separators.
- SC-SOFTKW_ARG: `keyword_named_argument` (`using = v`, `given = v`)
  aliased to `assignment_expression` in `_argument_list` and
  `_exprs_in_parens` (jackson-module-scala `@JsonDeserialize(using = …)`,
  Scala 2 named-argument idiom). Scoped to argument lists only.
- SC-OPSLASH: `/`-led operator names ending in `/` (`def /:/`, breeze)
  admitted to the operator partition without opening comments.
- SC-SOFTENUM: `enum` stays usable as a Scala 2 operand and call callee
  after a line-broken operator (`1 +\nenum`, `enum(2)`); the definition
  reading itself is upstream's (`enum_head` precedence plus `_name_gate`).
- SC-TYPEDLAMBDA: an unparenthesized typed parameter in expression
  position (`case c => a: Array[Long] => new W(a)`), kept below the
  colon-argument and ascription readings by dynamic precedence. The
  parameter takes plain names only, so soft keywords keep their
  upstream identifier readings.
- SC-SOFTKW_CTXF: `(using T, …) ?=> R` context function types via a
  dedicated `_context_parameter_types` rule outside `parameter_types`.
- SC-SEMI: a top-level separator may be a run of literal `;`
  (`package breeze.plot;;;`), including a leading run.
- SC-SYMNAME: quote names for operators (`'*`, scalding) and keywords
  (`'row`, `'col`, `'val`), with the immediate-regex bound and the
  `_op_symbol` external for `/`-final spellings.
- SC-OPCMT / SC-OPRIGHT: operators cut short by a comment keep their
  class (`_op_right_*`, `_op_assign` externals); slash-tail operand and
  postfix probes with comment transparency and blank-line termination;
  `export`/`given` soft-keyword operand lookaheads. A comment-only line
  is content, not a blank line, so it resets the operand-search break
  count; the slash probe treats `@` and `enum Name` as declaration
  starts; `export` rejects expression-tail continuations (`match`);
  `using` accepts parenthesized, tuple, and literal singleton types.
- SC-WILDLAMBDA: `{ _: Any => () }` (kept; upstream covers it too, but
  the hunk is load-bearing for the exercised shapes).
- SC-SELFWILD: `new T { _: (A, B) => … }` reads as a wildcard self-type
  (`self_type` dynamic 3 beats the braced-lambda reading).
- Braced-lambda colon: the `_braced_typed_lambda` parameter takes the
  `_colon_mid` external (a colon with same-line content after it)
  instead of `colonEol`, so an end-of-line colon after a braced
  parameter keeps the fewer-braces colon-argument reading and both
  spellings produce the flat upstream tree.
- SC-PARENIF_NEXT: when `then` sits on the line after the condition
  arguments (`if x.exists` + `(p)` + `then`), the condition keeps the
  `split_call_condition` reading (function plus arguments across the
  line break) instead of failing. Upstream e2f0983 covers only the
  same-line `then`; covered by `sloplint_parenif.txt`.
- SC-IFTRY (local): an `if` branch can be a `try` followed by `else`,
  as in Metals' `JavaDefinitionProvider.scala` and Scala's partest
  `package.scala`. The shared control-tail gate does not distinguish
  `else` from `finally`. A static right shift consumed the gate before
  the parser could reduce the `try` and attach `else` to the `if`.
  Keep both readings until the keyword decides. A direct nested `try`
  body gets a dynamic preference so the nearest `try` still owns its
  `catch` and `finally`. Reserve `catch` and `else` to prevent a missing
  body from swallowing either keyword as an identifier. Scala 2 symbol
  literals and backquoted names retain their identifier nodes. This
  follows the Scala compiler's `Parsers.scala` (`expr0`, `IF` and `TRY`)
  and `Scanners.scala` (`allKeywords`); no upstream patch was used.

Dropped hunks (upstream now covers them, each verified clean on HEAD):

- SC-INSTAR (`_asterisk` in `infix_pattern`; upstream 2fd3302, same fix
  plus a precedence repair).
- SC-PARENIF (`split_call_condition` for same-line `then`; upstream
  e2f0983 continues the condition in the scanner instead; the
  next-line-`then` shape keeps the narrow SC-PARENIF_NEXT rule above).
- SC-ENDNEW (dedicated `instance_expression` alternative; upstream
  dc2b699 closes empty colon bodies, see the guard hunk below).
- SC-SOFTKW_PARAM (`given` as a parameter name; upstream 51aae0f).
- The `_soft_identifier` widening to `enum` (upstream 6779fac reads
  `enum` as an identifier; operand positions keep the scanner probes).
- The moved `[block, capture_set]` duplicate and given-definition
  conflicts upstream subsumed.

Conflict declarations: the fork set the wider identifier reads need
(`using`/`given` as names, `enum` as a name, polymorphic `[T] =>`
bodies, unparenthesized typed lambdas, self-types, ascriptions). Each
names the two readings and the token that decides; five proposed forks
proved unnecessary under `tree-sitter generate` and were pruned, and
the upstream pin already carries the enum-narrowed braced-lambda forks.

Guard hunk (the one intentional difference from upstream HEAD):

- Upstream dc2b699 lets an end-of-line colon alone stand as an empty
  template body, which also accepts a marker-less empty `new:` template
  (the invalid control `val x = new Foo:` with no `end new` parses
  clean on HEAD; scalac rejects it). The grammar's empty-body
  alternative takes a new external token instead of `_colon_eol`, and
  the scanner emits it only when the next significant line starts with
  an `end` marker — every other flow is byte-identical to upstream.

## Changes to src/scanner.c

- The operand, postfix, slash-tail, quote-tail, and soft-keyword probes
  described above, with comment transparency and blank-line termination.
- The empty-body guard: `empty_body_end_follows` (blank rest-of-line,
  then the next significant line must start with `end` plus a name)
  and the `after_colon_eol` bookkeeping for the new token.
- The mid-line colon probe: `COLON_MID` is emitted only when the rest
  of the line holds same-line content, so the braced typed lambda's
  parameter colon cannot be the fewer-braces colon argument's
  end-of-line colon.
- The blank-line nesting walk tracks brace depth: a `}` with no opener in
  the walk closes the enclosing block (which holds statements) and ends
  the search, so outer call parentheses cannot override separation inside
  a block argument (`identity({ a +\n\n b\n})` keeps `a +` postfix).
  Inner balanced pairs ride through unchanged. A rejected first word ends
  the search at once: a `,` ends the argument (`f(a +\n\n, g(b))` keeps
  `+` postfix across it) and a definition word opens a new statement, so
  no later bracket can prove an infix continuation across them — which
  also keeps stacked blank-separated declarations linear instead of
  walking the rest of the block per operator. A separated statement never
  continues a slash operator either, so a failed walk ends the slash probe
  with postfix directly instead of re-reading past the walk. A quotation's
  brackets are real nesting delimiters, not a quote tail: the `[` or `{`
  after a `'` counts toward the depth proof (`'[...]` and `'{...}` are
  quote_expressions), so `a +` blank-separated from `foo('[Int])` keeps
  `a +` postfix instead of pairing the quotation's `]` with the call's
  `(`. A character literal (`'['`, `'{'`) stays opaque — its bracket is
  content. The walk skips XML nodes, whose text can hold any delimiter:
  a `)` inside `<x>)</x>` or a standalone comment, CDATA section, or
  processing instruction (`<!-- ) -->`) cannot pair the call's closer,
  so `a +` blank-separated from `foo(<x>)</x>)` or `foo(<!-- ) -->)`
  keeps `a +` postfix. `<` opens a node only where an operand can start;
  after an operand it stays the less-than operator (`f(a<b)`), and `<=`,
  `<-`, `<:` never open one. An unmatched `)` or `]` still proves nesting
  unless the post-blank line sits at the statement's own level inside the
  active indentation region while the closer sits below that region: then
  the region closed first and the blank separated its statements — an
  indented block holds statements even as a call argument, so
  `identity(\n  if true then\n    a +\n\n    b\n)` keeps `a +` postfix —
  while a deeper operand line still continues (`g(a +\n\n      b\n)` stays
  infix even with the `)` at column zero), as does a closer met at the
  region's own width.
- The `given` using-clause probe no longer takes a `(` after `using` as
  proof of a clause on its own: the group runs through the balanced scan
  and the definition syntax after it decides, so `given(using(1))` keeps
  the call's operand read. A `:` after the group opens the result type
  only when the group holds an actual clause — `using` followed by a
  parenthesized type (`given (using (Int, Int)): String = ...`), told
  from a call's argument list by the first token inside the inner group
  (a value head proves `using(...)` is a call); a bare `using` argument
  or a call through `using` takes the call's type-ascription read instead
  (`given(using): Int` and `given(using(1)): Int` stay infix).
- The empty-state reset restores `statement_indent` to -1 with the other
  fields, so resetting a scanner equals creating a fresh one: a stale
  indent could otherwise insert an automatic semicolon before a continued
  block argument (`g(1)` with a deeper `  { 2 }` line and `  { 3 }` after
  it keeps both continuations).
- Soft modifiers need a definition or another modifier followed by a
  definition. In `update map { x => f(x) }`, `update` is an ordinary
  receiver. Parameter modifiers and the scrutinee of `inline match`
  keep their own lookahead rules.
- Upstream scanner work (perf lexing, trivial-end semicolon, continuing
  paren lines, NAME_GATE, word-operator EOL, case-body indent) is taken
  verbatim.

## Intentional divergence (documented, not a regression)

None: the rebased tree reproduces every upstream corpus shape exactly,
including the varied-indentation braced lambda (both statements inside
the lambda, as upstream pins it). The `_colon_mid` token keeps it that
way: with the patch's extra typed-lambda forks, the braced parameter's
end-of-line colon would otherwise take the narrower fewer-braces
reading, so the braced reading takes a mid-line colon only. The
invalid-control guard only narrows the empty-body alternative.

## Fixed shapes (scalac 3.10.0 `-Ystop-after:parser` accepts each)

- All six upstream fix shapes above (their corpus cases pin them).
- SC-MULTIPAT val and var lists (scalameta Issue1872 fixture).
- SC-SOFTKW_ARG (`@JsonDeserialize(using = classOf[MyDeserializer])`)
  and SOFTKW_PARAM (`given: Int`, filodb).
- SC-SOFTENUM operand and call forms, SC-OPSLASH (`def /:/`),
  SC-TYPEDLAMBDA (scalding case body), SC-SOFTKW_CTXF
  (`(using T) ?=> R`), SC-SEMI (breeze `;;;`), SC-SYMNAME (scalding
  symbol literals), SC-OPCMT slash runs, SC-WILDLAMBDA, SC-SELFWILD.
- SC-POLYARG (`[X] => (_: List[X]).headOption`, cats
  FunctionKLiftSuite; `[t] => _ match`, tests/pos/i23774typeclass):
  fixed upstream by #753, now clean.
- SC-OPCMT comment-line operands (`a &&` with a `//`-only line before
  the operand, including inside `if` conditions), slash-tailed
  operators before annotations and `enum` definitions
  (`x /` with `@deprecated val y` or `enum E` on the next line),
  `export` before an expression tail (`10 / export match {…}` stays
  division), `enum` before an expression tail (`10 / enum match {…}`
  and `1 +` with `enum match {…}` on the next line stay infix),
  `using` clauses with tuple, parenthesized, or literal types after a
  postfix line (`given (using (Int, Int)): String`), blank-line
  separation inside a block argument (`identity({ a +` with a blank line
  before `b` keeps `a +` postfix), an argument separator after a blank
  line (`f(a +` with a blank line before `, g(b))` keeps `a +` postfix),
  calls through `using` inside a `given` argument (`1 +` with
  `given(using(1))` on the next line stays infix) and ascribed ones
  (`1 +` with `given(using): Int` or `given(using(1)): Int` on the next
  line stays infix),
  blank-separated calls whose XML argument holds a delimiter (`a +`
  with a blank line before `foo(<x>)</x>)` or a standalone
  `foo(<!-- ) -->)`, `foo(<![CDATA[)]]>)`, `foo(<?pi )?>)` keeps `a +`
  postfix), blank-separated calls whose argument holds a quotation
  (`a +` with a blank line before `foo('[Int])` or `foo('{1})` keeps
  `a +` postfix; a `'['` character literal stays opaque), and stacked
  block-argument continuations (`g(1)` with a deeper `  { 2 }`
  line and `  { 3 }` after it keeps both continuations instead of
  splitting before `  { 3 }`).

## Still failing (residual)

- End-marker alignment is not checked (pre-existing; upstream also
  unchecked): a misaligned `end` marker still parses.
- Blank-line termination does not apply inside brackets: `f(a +` with a
  blank line before the operand still misreads the operator as postfix.
  The external scanner carries no bracket depth, so the cutoff cannot
  tell a parenthesized break from a statement separator.
- Out of scope: `tests/pos/i19642/i19642.java` (Java).
- Invalid shapes checked to stay errors: the marker-less empty `new:`
  template above; dangling `[X] =>`; spaced `' +`; bare infix in
  pattern lists; `(using T) => R` with a plain arrow.

## Verification

- SC-IFTRY: the frozen parser passed 1 of the 7 new cases. The patched
  parser passed all 7 and all 367 existing cases. The two source files
  above now parse without error or missing nodes on tree-sitter 0.27.2.
  In both trees the `try_expression` is the consequence and the `else`
  branch is the alternative. The 49 already-clean Scala and Metals
  source controls containing `try` retained their tree shapes.

Earlier rebase checks:

- Parse battery over the 28 sloplint corpus inputs: 27 clean, only the
  invalid control errors (byte-identical accept set to the vendored
  0.26.3 tree plus the six upstream fixes and the two polyarg probes).
- `tree-sitter test`: 366/366 (upstream 340 plus sloplint files).
- `cargo test -p sloplint-syntax` plus the workspace scala suites and
  `cargo clippy --workspace --all-targets --locked -- -D warnings`:
  see the lane packet gate log.
- `scripts/grammars.sh check` passes; `verify tree-sitter-scala`
  reproduces this tree from the pinned commit plus the patch.
