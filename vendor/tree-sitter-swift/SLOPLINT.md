# tree-sitter-swift, vendored for sloplint

Upstream review: 2026-12-13.

## Origin

- Upstream repository: https://github.com/alex-pinkus/tree-sitter-swift
- Upstream tag: 0.7.4 (`171fa3bc343233fe07f5e17205aaada33d778825`, matches the
  crate `.cargo_vcs_info.json` sha1).
- Published crate: tree-sitter-swift 0.7.4 (crates.io). Name and version are unchanged.
- This directory is the published crate plus the patch below. `Cargo.toml`,
  `Cargo.toml.orig`, `LICENSE`, `README.md`, `queries/`, `bindings/rust/` and `src/`
  are the published files. `Cargo.lock` and `node_modules/` from the crate are not
  vendored, following the other vendored grammars.
- Added from the upstream tag (the crate does not ship them): `grammar.js`,
  `tree-sitter.json`, `test/corpus/` (upstream cases).
- `sloplint-grammar.patch` is the diff of `grammar.js` and `src/scanner.c` against
  the upstream tag. It applies with `git apply` in a clone of tag 0.7.4.
- Backport [PR #684](https://github.com/alex-pinkus/tree-sitter-swift/pull/684)
  (head `38b1a7b4d24564a33268ac5125f673b7d00bdfe8` against `9726bd4b`) to
  correct the typealias and associated type changes from PR #675.
  Upstream merged PR #684 on 2026-12-12 (UTC) as merge commit
  `722a65a4e1d504534a7dde2053cf6d98e746d9b3`. Drop the backported hunks
  when the pin reaches that commit, then re-check the local adjustments:
  the retained 0.7.4 cast precedence and the contextual `each` names.
  Keep the 0.7.4 pin and generator, not the rest of upstream main.
- Upstream merged [PR #682](https://github.com/alex-pinkus/tree-sitter-swift/pull/682)
  on 2026-12-12 (UTC) as merge commit
  `d9a9e1bb5a5a51818345dfde709cdf5cb03bae5c` (head `3528dcb2`). This
  patch does not backport it. The local switch and optional-binding rules
  below leave binary operand grouping at 0.7.4.

## Why

sloplint skips a whole file on a parse error. The local changes cover
Swift syntax used in swift-nio, swift-collections and the Swift standard
library. Some shortcuts also changed valid trees or accepted invalid
source. The guards below use Swift 6.4.3 syntax verdicts and the pinned
grammar as the baseline for existing trees.

## Regenerating src/

- Tool: tree-sitter-cli 0.27.1, `--js-runtime native` equivalent (default Node runtime
  was also used during development; both give identical output for this grammar).
- Command, run in this directory: `tree-sitter generate`
- It rewrites `src/parser.c`, `src/grammar.json`, `src/node-types.json` and
  `src/tree_sitter/*.h`. `src/scanner.c` is edited by hand and is not generated.
- `test/corpus/sloplint_*.txt` checks accepted trees and known errors.
  Use a private `TREE_SITTER_LIBDIR` and `XDG_CACHE_HOME` for each build.
- Compare the ranged trees without CLI timing lines. Also check the raw
  root's `has_error()` with tree-sitter 0.27.2: a missing token under a
  type alias can be invisible in the CLI's printed tree.

## Changes to grammar.js

- A function body can declare a local protocol. Its method requirements
  belong to the protocol signature, not to the enclosing function body.
- SW-KEYPATH: In `\.[index]` the external scanner emits the same dot as in
  `\.name`. The old parser reduced the key path before the dot and inserted
  a missing member name. Keep both parses until `[` or a member name decides
  between them. A subscript accepts labeled or unlabeled values, not function
  references like `[id:]`. `\.[id: key]!` keeps the subscript and unwrap in
  `key_path_expression`. SwiftLint and swift-composable-architecture use these
  forms. Ordinary member key paths retain their navigation nodes.
  Match postfix `!` immediately in both the subscript and expression rules.
  Otherwise `\.[index] !` can fall back to unwrapping the whole expression,
  although Swift rejects the space. Prefix `!` still uses the scanner.
- SW-VOID: `tuple_expression` gains an explicit empty `seq("(", ")")` choice, so
  `()` parses as a value (`let x = ()`, `return ()`, `g(())`, `case .a: ()`).
  An `optional()` wrapper instead of the explicit choice was tried and reverted:
  it perturbs LR states enough that `(~x)` misparses. A `token("()")` was also
  tried and reverted: the lexer token hijacks type-position parens (`() -> Void`).
- SW-LIFETIME: `_attribute_argument` gains three narrow branches for compiler
  lifetime attributes: `borrow <ident>` (pinned to the word `borrow`, which has no
  operator or contextual-keyword role, so no new conflicts), `self: <expr>`, and
  `<ident>: borrow <ident>` (`dependent: borrow source`). `copy X` keeps parsing
  through the `consume`-operator expression branch. Pinning `copy` as well was
  tried and reverted: it is genuinely ambiguous with the consume operator.
- SW-OWN: `_parameter_ownership_modifier` gains `__consuming`, `__owned`,
  `__shared` (legacy spellings, still used across both corpora). They also widen
  `_contextual_simple_identifier`, so they stay usable as identifiers.
- SW-RUNTIME: `_compilation_condition` gains `_runtime(<ident>)`,
  `objectFormat(<ident>)`, `hasFeature(<ident>)`, `_pointerBitWidth(<ident>)`
  and `_hasAtomicBitWidth(<ident>)`. Widths are identifiers, as in
  `#if _hasAtomicBitWidth(_64)`, not integers. Compound conditions include
  `#elseif (compiler(<6.1) && !os(WASI)) || (compiler(>=6.1) &&
  _runtime(_multithreaded))`.
- Dropped the related `await` and `unsafe` binary shortcuts. They moved
  trailing closures outside ten conditions. Both the tag and the shortcut
  disagree with Swift on these closures. For example, in `if await a + b
  { 1 } { 2 }`, Swift attaches the first block to `b`. The tag attaches it
  to the sum. The shortcut took the first block as the body of the if.
- The original PR #682 shortcut for `consume` and `copy` took the first
  block of `if consume a + b { 1 } { 2 }` as the if-body and attached the
  second block to the if-expression. The repaired change (head
  `3528dcb2`, merged as `d9a9e1bb`) needs condition and prefix rules
  absent from 0.7.4. Revert to the tag: its first closure attaches to
  the sum, not to `b` as in Swift. This is a known grouping limitation,
  not a complete fix for Swift precedence.
- In `switch consume x {` and `switch copy self {`, the brace starts the
  switch body, not a trailing closure. This rule covers a bare identifier
  or `self`. A leading `#if` can precede the first case.
- The brace after a binding or a simple `unsafe` condition starts the
  statement body. This includes member paths, comparisons and combined
  comparisons. A `try await` binding can read a property without a call.
- A switch case can contain a local function with attributes. `prefix`
  can be a binding name in the body. A `case` condition requires a value
  to match. Nested tuple bindings shadow a name only in their own scope.
- An inline array count may be parenthesized. `[(count) of Int]` is a
  fixed array. `[(Int) -> Void]` is an array of callbacks.
- Module selectors such as `Swift::Bool` work in declarations and macro
  types. An explicit module selector bypasses local name lookup. The
  blocking-sleep check still requires an import and ignores known
  nonpositive durations.
- A specialization target is a declaration reference, not a call.
  A diagnostic on several lines takes a static string.
- SW-ASSOCWHERE: `_modifierless_typealias_declaration` gains
  `optional($.type_constraints)` (`typealias R<B> = Range<B> where ...`);
  `associatedtype` bounds become `sep1(..., ",")`
  (`associatedtype Index: Equatable, Comparable, Hashable`); `type_constraints`
  uses `sep1` instead of `sep1Opt` because swiftc rejects a trailing comma, and
  the trailing form let a newline after the comma end the list early
  (`A.C == B,\n A.D == B` in protocols).
- PR #684 requires `==` in same-type requirements, puts defaults before
  `where`, and restricts associated types to protocols. It requires a
  parameter tuple in function types and excludes reserved type names,
  while retaining `class` as a leading protocol constraint. The backport
  also checks the left side of a requirement and requires an operand for
  `each` and `repeat` at the start of a pack. `each` can instead name a
  type in a typealias, struct, class, actor, enum or protocol declaration,
  after a dot (`Outer.each`, `[Int].each`), after `~`, after `any` or
  `some`, and after `&` in a composition (`any each & Q`, `Q & each`).
  A bare `each` type, such as `typealias A = each` or `each & Q`, stays
  an error, as `swiftc -parse` requires.
  Keep the tag's static type and expression precedence so consecutive
  casts to `Generic<T>` and `Generic<A, Type>` stay separate.
- A nested type declared as ``struct `self` {}`` can be referenced as
  `Outer.self` or `[Int].self` in a type. Only the qualified member can
  omit the backticks. Bare `self` is still invalid as a type or declaration
  name, and `let t = Outer.self` remains a navigation expression.
  Qualified members also work on either side of a `where` requirement,
  including `T.self: Sendable` and `T.self == T.self`.
- Use upstream's dynamic priority of 1 for `type_arguments` (as in
  `38b1a7b4`). Swift's AST for `let x = MemoryLayout<Int>.size` shows a
  member reference, not two comparisons. The same correction applies to
  `MemoryLayout<T>.size` and the constructor in `if try Box<Int>(x) { 1 }`
  `{ return }`. The first closure is now inside the condition, although
  the grammar still nests the call rather than using one Swift call.
- SW-ATTRCLASS: `modifiers` is a pinned-first `seq` (a lone directive still parses
  as a directive statement) whose tail admits `$.directive`, so attributes may
  wrap `#if` blocks (`@a #if X @b func`, `#if !DEBUG @exclusivity(unchecked)
  #endif ... var x`). Five conflict sets cover the new `{ @attr` competitions;
  the generator demanded each one. `nonisolated(unsafe)` is accepted in local
  scope too, via a named `_nonisolated_modifier` rule aliased to
  `member_modifier` (an inline `alias(seq(...))` distributes over its tokens and
  yields four sibling nodes; aliasing the named rule keeps one node).
- A parenthesized closure can bind `self` with or without a type.
  A bare parameter list takes identifiers only. A typed parameter may
  have `_` as its external label, but not an argument label.
  The scanner recognizes the label only before another identifier. An
  underscore in a selector, inferred type or assignment stays separate.
  A trailing closure label can start with a projected name such as `$x`.
  A positional argument such as `$1` is not a label.
- Attributes can precede a freestanding macro at file, type or local
  scope. The attribute run stays outside the expression grammar so it
  cannot turn an initializer into a macro declaration.
- Accessors: `borrow_specifier`, `mutate_specifier`, `unsafe_address_specifier`
  and `unsafe_mutable_address_specifier` fold into the existing
  `computed_getter`/`computed_setter` rules (no new conflict entries needed) and
  into `protocol_property_requirements` (`subscript(i:) -> Element { borrow
  mutate }`). New specifiers are ordinary keywords; `mutate` stays usable as an
  identifier outside accessor position (state-driven lexing) and the sweep shows
  no clean-file change from it.
- Withdrew the case-pattern range alternative from upstream PR #679.
  It stole ordinary range and navigation nodes from expressions such as
  `MemoryLayout<Int>.size...10`. Switch range patterns use the 0.7.4
  expression grammar. Its `size...(10 ~= n)` grouping remains a limitation: the
  later `1522fed8` grammar groups the range before `~=`.
- SW-IMPLICITRANGE: in a pattern, a leading `.name` always shifts into
  `_case_pattern` (the `_dot` prefix-operator reduction loses statically), so
  `case .min..<0:` (swift-nio `GlobalSingletons.swift`) was an error.
  The grammar keeps implicit members and parenthesized lower bounds in the switch pattern. It accepts closed ranges, half-open ranges with both bounds, and ranges with only a lower bound such as `case .min...:`. The range node retains the lower expression and its calls. `case .min + 1..<0:` remains unsupported.
- Function types accept one `sending` after the arrow, as in
  `() async throws -> sending Int`. Unlike the parameter modifier list,
  this position does not accept a second `sending`.
- Function imports marked `@_extern(c, "name")`, `@_silgen_name("name")` or
  `@_silgen_name(raw: "name")` may omit the body. Other attributes can
  appear on either side but do not themselves allow a missing body.
  `@_silgen_name` also works on definitions, globals, computed properties
  and initializers.
- `@abi` has a signature, not a second declaration. It accepts
  initializer, function and typed property signatures without bodies,
  and only the following definition contributes executable facts.
- `[()]` is an array of unit values in an expression (`let x = [()]`)
  and a type in an annotation (`let x: [()]`).
- `repeat (each T).Element` can occur as a type argument, with an
  optional suffix.
- `catch` alternatives share one handler, with optional
  per-alternative `where` clauses.
- A `nonisolated` modifier applies to one conformance, and extension
  conformances count without redeclaring the type.
- `test/corpus/sloplint_where.txt` checks that associated types outside
  protocols are rejected without specifying the recovery tree.
- `@_specialize` accepts a `where` clause with an optional availability
  list, as in `@_specialize(availability: SwiftStdlib 5.9, *; where T == Int)`.
  `@_effects` accepts paths in `notEscaping` and `escaping` arguments, such
  as `@_effects(notEscaping x.value**)`.
- A qualified function import can select an operator, as in `import func Swift . *`. The operator is a named selection. The grammar rejects `import Swift.*` and `import func *`.
- A function-type parameter may use a bare `_:` label, as in `(_: String, _: Int) -> Void`. Multiple attributes can precede one parameter. `final` and `weak` can be expressions without displacing their ordinary modifiers.
- A parenthesized function type can be a navigation target, as in `(@convention(c) (Int32) -> Int32).self`. An expression such as `(~x).leadingZeroBitCount` keeps its prefix operator.

## Changes to src/scanner.c

- A multiline raw string closes with three quotes and the same number
  of hashes as its opener. Interpolation preserves the delimiter.
- A block comment separates an operator from its left operand. An attached
  `++` or `--` before a colon or dot stays postfix. A leading `*` can
  continue a product across a newline. Key paths can end in `.!` or `.?`.
- Explicit `;`: when `;` follows whitespace, the branch never assigned the result
  symbol and never marked the token end, emitting whatever was on the stack, so
  `{ 4 ; 5 }` and `let x = 4 ; let y = 5` failed while `{4; 5}` passed. The branch
  now sets `*symbol_result = EXPLICIT_SEMI` and marks the end.
- In a function import, a separated dot can introduce an operator. Keep comments between the dot and operator outside the operator token.
- Labeled trailing closures across a newline stay one call: the scanner
  suppresses the implicit semicolon before `label:` when a `{` follows, so
  `g { ... }\nlabel: { ... }` does not end at the newline.

## Verified fixed (each fails on the published crate, passes here)

- Void values, all lifetime argument forms in the corpora (24 distinct, enumerated
  by sweeping `@_lifetime(`), `__consuming`/`__owned`/`__shared`, compound
  `_runtime`/`objectFormat` conditions, unsafe calls and trailing closures in
  return position, borrow/mutate/unsafeAddress/unsafeMutableAddress accessors,
  typealias `where`, multi-bound associatedtypes, multiline dotted `where`
  constraints, attributes around `#if`, local `nonisolated(unsafe)`, spaced
  semicolons.

## Constructs known still failing

Valid Swift, documented for follow-up (each confirmed with `swiftc -parse`):

- `class func` keeps parsing but resolves `class` to the anonymous slot instead
  of `property_modifier` on two files (`ServerSocket.swift`,
  `TestBigString.swift`), so the adapter's `global_scope` reads false there.
  Static and dynamic precedence both failed to flip it; the files parse cleanly
  and no error count changes.
- Some mixed operands and trailing closures still parse incorrectly.
  Examples include `while await a + b {}`, `switch consume a == b
  { default: break }` and `if await a + b { 1 } { 2 }`.
- Generic calls without a binary operator also lose coverage, including
  `if await Box<Int>(x) {}`, `switch consume Box<Int>(x) { default: break }`,
  and `while let b = await Queue<Job>(on: q) {}`. The earlier grammar
  often read type arguments as comparisons but still analyzed the file.
- Implicit-member lower bounds other than a bare `.name` still have limits (see SW-IMPLICITRANGE).
- A newline before a constraint or bound separator, and value-generic
  typealiases such as `typealias A<let N: Int> = [N of Int] where N == 4`.

Swift 6 accepts bare slash regex literals, including `/^]: (\d+)$/`, `/#[0-9a-f]{8}/` and escaped slashes. Swift 5 mode rejects these forms. A slash in a string stays text even when it looks like a comment.

Deliberately still errors (swiftc rejects them too):

- Trailing comma in `where` clauses; `;`-terminated labeled closures.

Known leniency (parser accepts, swiftc `-parse` rejects; pre-existing except
where noted):

- `g { .. } { .. }` (two unlabeled trailing closures): parses as nested calls;
  swiftc rejects at parse level (`consecutive statements ... must be separated
  by ';'`). Pre-existing upstream behavior, untouched.
- `@_lifetime(self: consume self)` / `@_lifetime(consume self)`: accepted through
  the generic labeled/expression attribute branches. Distinguishing parse- from
  type-level rejection matters here: tighten only with lifetime-specific value
  restrictions, out of scope.

## Adapter stability

Node kinds and fields read by `crates/sloplint-syntax/src/lang/swift.rs` are
unchanged, except: (1) new specifier nodes (`borrow_specifier` etc.) appear
folded under the existing `computed_*` nodes;
(2) `nonisolated` keeps the `member_modifier` kind via alias; (3) repeated `must_inherit` fields on
multi-bound associatedtypes (the adapter reads the first); (4) `class func`
loses the `property_modifier` node on two files (see above). The `unsafe:`
`expr:` field now renders on `unsafe_expression` (matching the tag grammar
source; the published `parser.c` was built from a dirty tree without it). The
adapter never reads that field (`unwrap_statement` returns unsafe nodes as-is).

## Corpus results at the upstream review (tree-sitter-cli 0.27.1 `tree-sitter test`)

- All 296 upstream cases and 297 local guards pass. The tag retains all
  295 clean trees. Of 318 pin-clean inputs from the `1522fed8` corpus,
  317 keep identical trees. The exception is `MemoryLayout<T>.size`,
  now parsed as a member reference as Swift requires.
- Against 0.7.4, the old consume/copy shortcut changed 11 clean trees and
  accepted 72 rejected inputs. Swift 6.4.3 rejected five of those inputs,
  and grouped the other 67 differently. The local corpus checks all 83.
- For `await` and `unsafe`, the shortcut also accepted 93 valid programs
  that 0.7.4 rejects. Only 27 grouped as Swift does. The other 66 treated
  generic calls as comparisons or misplaced operators. All 103 changed
  inputs, including the ten originally clean trees, have guards.
- Of 372 clean tag trees in the 613-input operand matrix, 371 stay
  identical. The `try Box<Int>(x)` trailing-closure case above is the
  exception. All 241 other inputs still report errors. Recovery trees
  differ on 40 of them.
- On 334 targeted constraint probes, the grammar rejects all 150 inputs
  rejected by `swiftc -parse`, including 31 that the tag accepted. It
  accepts 181 of 184 valid inputs. The other three also fail at the pin.
- Of the 34 original local guards, four clean trees retain intentional
  changes to the tag: two `objectFormat` conditions and the `borrow` and
  `borrow`/`mutate` accessor cases. Swift 6.4.3 accepts all four.

## Historical sweep before the upstream review

Raw-tree verdicts (`root.has_error()`, which also sees hidden recovery MISSING
nodes invisible to cursor walks; cursor output is diagnostics only). Tree
comparison between the published parser and this one on 1290 Swift files
(`swift-nio` 556 + `swift-collections` 734):

- Files with an error node: 323 before, 53 after.
- Files that changed from error to clean: 270. Files that changed from clean to
  error: 0.
- Findings with `sloplint --no-cache` were not re-run here; the orchestrator gates
  them. The only known tree-shape changes on dual-clean files: ownership and
  addressor accessors now parse as accessors instead of misparsed calls with
  trailing closures (6 files); `unsafe:` gains its `expr:` field (5 files,
  adapter-neutral); `class func` loses `property_modifier` (2 files, see above).

## Compiler warnings

The `cc` build (`-Wall -Wextra`) reported warnings here. `src/scanner.c` drops the unused `valid_symbols` parameter from `eat_comment` and its two calls. This removes `-Wunused-parameter`. `sloplint-grammar.patch` carries the change.
