# tree-sitter-c-sharp, patched for sloplint

Date: 2026-11-23 (re-vendor; first vendored 2026-10-20).

Upstream v0.24.0 absorbs the ref-partial, pointer-deref, methodelem,
extension, `#:`-directive and dangling-else hunks. Local changes cover
allows-struct, ref-conditional assignment, U+202F trivia, unsafe
destructors, async identifiers, `#if`-split bodies and fluent chains, consts, accessors,
ctor initializers, base/argument/parameter lists, class/method heads,
guarded while/foreach/fixed heads, a shared if alternative, guarded
class and method access modifiers, guarded assignment member chains,
and single positional patterns with a property clause.
The `#line` filename fix was cherry-picked from upstream master
(`77145f6`). Node renames versus the old tree: `extension_block` is now
upstream's `extension_declaration`/`extension_body`/`receiver_parameter`,
and `preproc_colon` is now upstream's `ignored_directive` (a named extra,
so `#:` lines appear in trees as `ignored_directive` nodes, which custom
queries must match by that name). The old `dangling_else` helper is gone;
its position is covered by upstream's scanner-gated `preproc_if_in_else`.

## Origin

- Upstream repo: https://github.com/tree-sitter/tree-sitter-c-sharp
- Upstream tag: v0.24.0 (commit `d4bbe18103c3380c6454085e589d2610938da142`).
  The published crate's `grammar.js` is byte-identical to the tag, and the
  tag commit matches the crate `.cargo_vcs_info.json` sha1.
- Published crate: tree-sitter-c-sharp 0.24.0. Name and version are unchanged.
- Files copied unchanged from the published crate: `Cargo.toml`,
  `Cargo.toml.orig`, `LICENSE`, `README.md`, `tree-sitter.json`,
  `bindings/rust/lib.rs`, `bindings/rust/build.rs`, `queries/*`,
  `src/scanner.c`, `src/tree_sitter/parser.h`. No `Cargo.lock` is vendored
  (workspace `exclude = ["vendor"]` covers it; same convention as wave-1).
- Cherry-pick (upstream authorship kept in the scratch history):
  `77145f6` ("fix: read `#line` file names without escape sequences",
  master-only past v0.24.0) applied to `grammar.js` and
  `test/corpus/preprocessor.txt`.
- Changed: `grammar.js` (patch below), `src/` regenerated
  (`parser.c`, `src/grammar.json`, `src/node-types.json`;
  `src/tree_sitter/*` and `src/scanner.c` are byte-identical to the crate).
- Added: `test/corpus/` (vendored from the v0.24.0 tag, including the
  cherry-picked `#line` test), `test/corpus/sloplint_cases.txt` (19 cases,
  expectations follow the renames above),
  `test/corpus/sloplint_positional_properties.txt` (5 cases),
  `sloplint-grammar.patch`, this file.
- The crate's `Cargo.lock` is the only intentional omission versus
  crate+tag.

## How src/ is generated

- Tool: tree-sitter-cli 0.27.1 (ABI 15).
- Command, run in this directory: `tree-sitter generate --abi 15` (Node v26.15.0).
- The parameter-list fix changed the state count from 11221 to 11293.
  The original re-vendor needed three rounds to resolve GLR conflicts
  where the kept hunks meet new upstream rules;
  each was resolved with the conflict entry the CLI suggested
  (`extension_declaration`/`_reserved_identifier`,
  `type_parameter_constraints_clause`/`_reserved_identifier`, and the
  `preproc_if/else/elif_in_top_level` + `_in_initializer` + `_in_class_head`
  triples). Two carried-over conflict entries proved unnecessary on the
  new base and were dropped (`attribute_target_specifier`/`_reserved_identifier`,
  `preproc_if_in_top_level`/`preproc_if_in_expression`/`preproc_if_in_class_head`).

## Grammar.js changes

Directives can select a type name, a base list or a lock header. The adapter reads each shared body once. A partial type inherits access only when the names agree. Directives and their conditions do not become base types.

An `#if` group can supply arguments before a shared argument. Each active arm must supply the comma after its last argument. A group after an argument without a comma can still provide its own leading comma. The call and assertion checks count only the argument positions present in every arm. Without an `#else`, a group supplies no guaranteed arguments.

`sloplint-grammar.patch` is the unified diff against the 0.24.0 crate,
including the cherry-picked `#line` corpus case
(`test/corpus/preprocessor.txt`, upstream master `77145f6`) and the
scanner warning fix below. The original fixes were checked with dotnet
SDK 10 Roslyn CSC (syntax-only: only CS1xxx counts as invalid).

Dropped from the old patch because upstream v0.24.0 carries an equivalent:
CS-REFPARTIAL (`ref`/`partial` order; upstream spells it
`optional(seq('ref', optional('partial')))` with no modifier alias),
CS-PTRDEREF (upstream widens only to parenthesized and a guarded
`_pointer_cast_expression`, which parses every kept corpus case),
CS-METHODELEM (upstream lists the attribute-target words in
`_reserved_identifier` itself), CS-EXTBLOCK (replaced by upstream's
contextual `extension_declaration`), CS-SPLITPP dangling-else/post-if
(replaced by upstream's scanner-gated `preproc_if_in_else`), CS-#:-directives
(replaced by `ignored_directive`), and the `type_pattern` pin (upstream
now uses `prec.right(2, ...)`).

Kept, rebased onto v0.24.0 (upstream has no equivalent; each still fails on
the plain upgrade per the 19-input before/after table):

- Guards can select complete namespace heads or the name alone. The body
  occurs once. Imports from either namespace are local. A conditional head
  does not share partial-type access with a global type.
- A guard can introduce a complete `where` clause or a comma-led
  constraint. Switch guards can select labels or entire sections. A
  shared statement after a guarded label requires a preceding section or
  a label in every arm. A default arm counts enum labels from its own
  branch and enclosing scopes, not sibling alternatives or guard and
  result expressions.
- CS-ALLOWS: `type_parameter_constraint` accepts
  `seq('allows', 'ref', 'struct')`, so `where T : allows ref struct` and
  `where T : notnull, allows ref struct` parse. `allows` was added to
  `_reserved_identifier` so a type literally named `allows` still parses
  as a type. (~27 runtime-libs files.)
- Assignment targets: `assignment_expression.left` also accepts
  `$.invocation_expression` (ref-return calls: `Unsafe.Add(ref x, i) =
  v`), `$.conditional_access_expression` (C# 14 null-conditional
  assignment: `a?.B = v`, `a?[i] = v`), `$.parenthesized_expression`
  (`(c ? ref a : ref b) = v`), and
  `alias($._conditional_member_chain, $.conditional_chain_expression)`
  for a guarded member target `o #if X .A #else .B #endif = v`. Each
  branch is one or more `_chain_member` segments (optional `?` plus
  `.name` member binding) under a required `#else`/`#elif`
  alternative, with no invocation arguments, so the guarded target
  invents no calls; the rule carries `prec.right(PREC.ASSIGN)`.
  `a?[i]` reads already parsed.
- CS-U202F: extras whitespace class gains `\u202F` (Roslyn trivia;
  synthetic case only).
- Unsafe destructors: `destructor_declaration` takes `repeat($.modifier)`
  before the kept `optional('extern')`, so `unsafe ~C() {}` parses.
- CS-SPLITPP, method/property/arrow bodies: `preproc_if_in_function_body`
  (branches: block, `=>`-body, bare `;`, or `expr;`; plus a `=>`-headed
  form for `=> #if` bodies) is accepted as a `_function_body`, as a
  property body, and after `=>`. Upstream's own `_in_function_body`
  variant (constraints prefix) is kept alongside as a union.
- CS-SPLITPP, const initializers: `field_declaration` gains an
  alternative `type name = preproc_if_in_field_value` (branches `expr;`,
  no trailing declarator `;`), for `= #if 10; #else 300; #endif`.
- CS-SPLITPP, accessors: `accessor_list` accepts
  `preproc_if_in_accessor` (branches: modifiers, accessor name, body),
  for `#if`-split get/set.
- CS-SPLITPP, ctor initializers: `preproc_if_in_constructor_initializer`
  (branches: `constructor_initializer`) is accepted, so
  `public C() #if X : this() #else : base() #endif {}` parses.
- CS-SPLITPP, initializer/collection elements: kept for the `#if`-split
  base/argument lists only (`preproc_if_in_base_list`,
  `preproc_if_in_argument_list`, with the separator living inside the
  guard). Upstream's `_collection_items`/`_initializer_items` now cover
  the `{...}`/`[...]` element splits, so the old comma-optional rewrites
  there are dropped.
- CS-SPLITPP, base lists and argument lists: restructured so each slot is
  `type + optional(argument_list)` or the preproc arm, for
  `class X : B #if , I #endif {}` and `F(x #if , y #endif)`.
- CS-SPLITPP, parameter lists: ASP.NET Core route constraints put `)`
  inside each `#if` branch. Each branch must close the list, including
  the required `#else`. Serilog also guards comma-terminated parameters
  before a shared parameter. These branches leave the final parameter
  and `)` outside the guard. Both forms keep the method body separate
  and preserve `parameter` nodes inside `preproc_if`. The adapter reads
  only the unconditional parameters directly under `parameter_list`.
- CS-SPLITPP, declaration heads: the five type declarations and
  `method_declaration` wrap their initializer as
  `choice($._X_declaration_initializer, alias($.preproc_if_in_class_head /
  _in_method_head, $.preproc_if))` — `#if` arms carry attrs+modifiers+
  keyword+name+partial tail, so `#if`-split class/method heads parse.
- CS-SPLITPP, guarded statement heads: `while_statement`,
  `foreach_statement`, and `fixed_statement` accept
  `preproc_if_in_while_head`/`_in_foreach_head`/`_in_fixed_head`
  aliased to `preproc_if` in place of the plain head. Each branch
  carries one complete head (`while (expr)`,
  `_foreach_statement_initializer`, or `_fixed_head`) under a
  required `#else`/`#elif` alternative, and one statement after
  `#endif` is the shared body; branch-head and shared-body calls are
  kept, e.g. `#if X while (Ready()) #else while (Poll()) #endif {
  Tick(); }`. An empty or unclosed head and a missing `#endif`
  still error. Shared alternative: `preproc_if_in_else_head` carries
  `#if`, an `if (expr)` head, the consequence, and `else` inside the
  guard, and the statement after `#endif` is the shared
  `alternative`, e.g. `#if X if (Try()) { Run(); } else #endif {
  Fallback(); }`, keeping Try/Run/Fallback; that shared alternative
  statement is required after `#endif`.
- CS-SPLITPP, guarded access modifiers:
  `_class_declaration_initializer` and
  `_method_declaration_initializer` accept one optional
  `preproc_if_in_access` aliased to `preproc_if` after attributes
  and before `repeat($.modifier)`. Each branch is a single
  `_access_modifier` (`public`/`internal`/`private`/`protected`)
  aliased to `modifier`. A guard can omit `#else` when it controls
  only access. Each selected arm supplies one modifier. The remaining
  modifiers and the class or method declaration follow `#endif`. The
  shared body contributes its calls once. Only the access word is
  guarded; other modifiers stay in the shared repeat after `#endif`,
  and other declaration kinds take no access-only slot.
- CS-SPLITPP, guarded binary fragments: a conditional branch can supply a leading operand and operator or a trailing operator and operand.
  A missing operand or `#endif` still reports a parse error, and calls in branches remain visible.
- A conditional attribute argument can include its leading or trailing comma. A guarded initializer must provide a value in each arm or explicitly stop compilation with `#error`.
- CS-SPLITPP, fluent chains: `conditional_chain_expression` accepts an expression followed by `preproc_if_in_chain` (aliased to `preproc_if`). Each branch repeats an optional `?` plus a `_chain_segment`: a `.name` member binding or a chain-segment invocation aliased to `invocation_expression`. `#else` is optional. This parses with or without a preceding `#define X`, and the same chain with an `#else` branch carrying `.D()` parses too:
  ```csharp
  class C { static B M() => A()
  #if X
  .B()
  #endif
  .C(); }
  ```
   Invocations in every branch remain `invocation_expression` nodes and keep their calls. A missing `#endif`, a duplicate `#else`, a branch segment without its leading `.`, and a continuation on the `#endif` line remain errors.
- CS-ASYNCIDENT: `async` and `extension` join `_reserved_identifier`, so
  `bool async` parameters, `if (async)`, `(async, x)` tuples and
  `x.async` members parse, and `extension` stays usable as an identifier
  outside declaration position. The lambda/local-function `static`+`async`
  modifier forks keep `prec(1)` on the alias with the narrow conflict
  entries (a dozen `modifier`/`_local_function_declaration`/
  `_lambda_expression_init` entries).
- CS-PREPLINE (from upstream `77145f6`, kept verbatim): `preproc_line`
  file names use `_preproc_file_name` (no escape sequences, aliased to
  `$.string_literal` so existing queries keep working), so Razor
  `#line 2 "..\..\.."` paths parse.
- CS-POSITIONAL: In `x is (K.Get) { Body.Statements: [Return {
  Expression.RawKind: (int)K.Field }] }`, the braces turn the single
  parenthesized item into a positional clause. Right associativity on
  `subpattern` shifted `)`
  before the parser could reduce that item. A three-way conflict now
  keeps the positional, grouped and designated readings alive. When
  both clauses are present, dynamic precedence 2 beats the cast's 1,
  so `(K.Get) { }` is a recursive pattern rather than a cast of an
  initializer. Dotted names and list patterns use the existing rules.
  This local change follows Roslyn's `ParsePatternContinued`; no
  upstream patch was used.
- CS-LAMBDA `(out T x) => e`: unresolved upstream limitation — the
  `(`-position merged LR state statically reduces `out float x` to
  `argument` (`argument` is `prec(1)`, beats `parameter`) before `=>`
  can disambiguate, and no GLR fork forms. `in`/`out`/`ref`/`scoped`/
  `readonly` modifiers parse in every other position (method params,
  call args, tuple elements, non-lambda lambdas); only lambda-position
  `in`/`out` params fail. Verified identical failure on pristine
  upstream v0.24.0 — ceiling, not a sloplint regression.

## Adapter stability

New node kinds
seen by the adapter: `extension_declaration` (a declaration container;
members inside are ordinary declarations the hooks already walk, exactly
as the old `extension_block` was),
`type_parameter_constraint` (the `allows` form; hooks do not read
constraints), `receiver_parameter`/`extension_body` (walked through
generically), and `preproc_if` in body/initializer/accessor positions,
which is skipped by the fact hooks; chain-position `preproc_if` keeps branch invocations as calls. `ignored_directive` is a named extra
and stays visible in trees (the directive corpus shows it); the fact
hooks read no facts from it. One consequence is unchanged: a method whose
whole body is a `#if` split is not recorded as a function (only
block/arrow bodies count). Those files previously contributed no facts
at all, so partial facts strictly dominate.

## Corpus results with tree-sitter-cli 0.27.1 `tree-sitter test`

- New tree (this directory): 218/218 pass — 194 upstream corpus tests
  (including the cherry-picked `#line file names with backslashes` test)
  plus 19 sloplint cases with expectations rewritten for the renames
  above (6 cases: ref-partial, extension, preproc-ctor, preproc-elseless,
  line-path, hash-colon), plus five positional/property cases. Three
  assert the tree shape and two require errors for a trailing positional
  comma and a missing property pattern.
- No upstream expectation file changed (the `-u` whitespace-only rewrite
  of 6 upstream files was reverted).

## Differential sweep (raw trees, never analyze-only)

Roslyn 4.8 (C# 12) parsed
`CSharpSimplifyPropertyAccessorDiagnosticAnalyzer.cs` without
diagnostics and identified four single positional clauses followed by
property clauses. The previous parser reported eight error nodes and two
missing nodes. The new tree has neither, and the root has no error.
Among 42 Roslyn files selected for nearby pattern syntax, this was the
only changed tree. The separate ambiguity between a predefined type
pattern and a cast, as in `x is (string) { P: 1 }`, remains unresolved.

Among 79 distinct paths from public C# parse-error reports, 77 had a
raw tree error before the parameter-list fix and 58 after it. The 19
newly clean files comprise 17 ASP.NET Core route constraints,
`TreeRouteBuilder.cs` and Serilog's `LevelOverrideMap.cs`. Neither of
the two clean paths regressed. The 12 expanded signatures from the
regression fixture produced identical trees before and after the fix.

Historical (v0.23.5 era, corpora not in this checkout so not re-run):
all 2767 runtime-libs `src/**/*.cs` plus all 735 Humanizer `**/*.cs`
(3502 files), parsed with the stock registry grammar and with this crate
via throwaway binaries keying only on `root.has_error()`:

- Before: 280 files with parse errors.
- After: 168 files with parse errors.
- Fixed: 112. Clean-to-error regressions: 0.

Superseded by the 19-input before/after table in the lane evidence log
(old vendored 19/19 clean; plain v0.24.0 7 clean / 12 ERROR matching the
audit; new tree 19/19 clean, so no shape that parsed before fails now).

## Constructs known still failing (deliberate; each verified on the old base)

The 3502-file sweep cannot be re-run here (corpora absent), so items
upstream plausibly addressed are annotated NEEDS-RE-SWEEP instead of
being claimed fixed:

- Preview/invalid, kept as regression controls: `safe` members (CS8652
  preview + CS9388), `closed` classes (CS8652 preview), `union`
  declarations (CS1001).
- CS-SPLITPP, modifier splits (`[Attr] #if public #else internal #endif
  sealed class`, ~29 files): the access-only class/method slot above
  now parses that shape for a class, including an attribute before
  the guard and shared modifiers after `#endif`; splits carrying
  other modifiers, after shared modifiers, or an access-only slot on
  other declaration kinds still have no production. Balanced and
  real, but tree-sitter LR(1) could not house the general `#if`
  variant beside the attribute/top-level variants without forking
  every declaration (four attempted shapes, all of which conflicted
  or mis-resolved: choice-in-repeat, fixed slots, shared rule,
  modifier-rule membership). Needs a real preprocessor.
- CS-SPLITPP, declaration splits (`public Lock(...) #else internal
  Lock(...) #endif : this()`, ctor/method declarators across `#if`).
- CS-SPLITPP, other statement/expression-fragment splits outside the
  guarded heads and shared alternative above (dangling `else` after
  `#if`, `if` conditions, binary arms, `case`/`return` interiors,
  `();`-level and collection/attribute-argument interiors, namespace-name
  `namespace X[.Y]` splits, `32;`-style value splits outside const
  fields). Representative: CalendarData.Icu `else`, ByteSize.TryParse
  args, PipeReadBufferState args, StreamReadBufferState arity splits,
  Volatile.cs, OperatingSystem.cs returns, ResourceReader.cs namespace
  split, OfType.SpeedOpt `};`, EventListener `{`. NEEDS-RE-SWEEP:
  upstream added `_in_statement_tail` plus collection/initializer `#if`
  machinery that overlaps this list.
- CS-SPLITPP, multi-attribute `#if` branches (`#if X [A] [B] [C]
  #endif`, EnumDehumanizeExtensions): branch-vs-outer repeat ambiguity. A single guarded attribute followed by a shared attribute after `#endif`, before class `C`, still parses.
- CS-SPLITPP, accessor attribute-only branches (`#if MONO [Intrinsic]
  #endif` before `get`, RuntimeFeature.NonNativeAot).
- CS-PTRDEREF writes with cast/postfix operands (`*(T*)p = v`,
  `*p++ = v`): reads parse; the write glues `p = s` inside the cast
  value (shift-favor; Roslyn precedence needs climbing, not CFG).
  `(*(T*)p) = v` parenthesized form parses. NEEDS-RE-SWEEP: upstream
  added a guarded `_pointer_cast_expression` explicitly to keep
  `*(T*)p = 1` an assignment to the dereference.
- CS-INTERP `$"{{{f("..")}}}"` (api-access.cs): `{{`-escape + hole +
  inner string needs multi-token lookahead; a pairing prototype regressed
  `$"{{nope}}"` and was reverted. NEEDS-RE-SWEEP: upstream has since
  fixed two adjacent interpolation shapes (#448, verbatim end-quote).
- Disabled-branch invalid code, valid per Roslyn, unfixable blind:
  `?using System;` (EnumHelper.cs), `typeof(ICollection>)`
  (TrimmingTests).

## Compiler warnings

The `cc` build (`-Wall -Wextra`) reported warnings here. `src/scanner.c` casts the two `array_pop` statements to `void`. The macro yields the popped value, which the scanner discards, so `-Wunused-value` fired. `sloplint-grammar.patch` carries the change.
