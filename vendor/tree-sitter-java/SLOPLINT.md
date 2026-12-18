# tree-sitter-java, patched for sloplint

Date: 2026-10-20 (J-ANNVARARGS), 2026-12-13 (J-RECPAT).

## Origin

- Upstream repo: https://github.com/tree-sitter/tree-sitter-java
- Upstream tag: v0.23.5 (commit 94703d5a6bed02b98e438d7cad1136c01a60ba2c).
- Published crate: tree-sitter-java 0.23.5. Name and version are unchanged.
- Upstream fix: PR #206 ("Various fixes for parsing type use annotations",
  open since 2025-06-05, head 6018d681d319aada6d9fe1b8a8d17f9f4d6c758e).
  The pre-ellipsis `repeat($._annotation)` below is upstream commit
  ef003b25b850eb8c8fb9a00c07b2bc4a1ba764a8 (Abhinav Singh, 2025-06-05,
  "fix: annotations parsing order for spread parameters"), cherry-picked
  from that PR in a scratch clone (applies cleanly onto v0.23.5 with
  upstream authorship). The post-ellipsis repeat is intentionally retained:
  upstream moved the repeat instead of adding it, so upstream rejects
  `void m(String ... @B xs)` while this tree still accepts it; removing it
  would newly error files that parse today, so it stays.
- Files copied unchanged from the published crate: Cargo.toml, Cargo.toml.orig,
  README.md, tree-sitter.json, bindings/rust/lib.rs, bindings/rust/build.rs,
  queries/highlights.scm, queries/tags.scm, src/tree_sitter/alloc.h.
  (Verified byte-identical to the v0.23.5 tag for grammar.js, src/,
  queries/, and bindings/rust/ before patching.)
- The published crate does not ship test/corpus, so it is vendored from the
  v0.23.5 tag instead (comments, declarations, expressions, literals,
  precedence, types). test/highlight is not vendored.
- J-RECPAT is local. The manifest records zero grammar.js commits on
  upstream master past v0.23.5, so the pinned base lacks it. This lane was
  offline, so it found no upstream PR to cite.
- Changed: grammar.js (J-ANNVARARGS, J-RECPAT, Java 25 constructor bodies)
  and src/ (regenerated).
- Added: test/corpus/sloplint_varargs_annotations.txt,
  test/corpus/sloplint_record_patterns.txt,
  test/corpus/sloplint_constructor_prologue.txt, sloplint-grammar.patch,
  and this file.

## How src/ is generated

- Tool: tree-sitter-cli 0.27.1 (the pinned
  `.outline/tools/tree-sitter-cli/bin/tree-sitter`).
- Command, run in this directory: `tree-sitter generate`
- JS runtime: the default (node). Regenerating twice gave identical files.
- Regenerating the unpatched upstream grammar with 0.27.1 does not reproduce
  the published src/ byte for byte: LANGUAGE_VERSION 14 to 15, the bundled
  runtime headers (array.h gains the C++ decltype cast, parser.h gains
  TSLanguageMetadata), and node-types.json drops the `_simple_type`
  supertype entry (`_simple_type` is both a supertype and inlined, and
  0.27.1 warns and ignores the supertype). These differences exist without
  any sloplint patch; the same warning fires on the unpatched grammar.
- STATE_COUNT is 1390 (was 1385); SYMBOL_COUNT, TOKEN_COUNT unchanged.
  node-types.json is byte-identical between the unpatched 0.27.1 regen and
  the patched regen: the patch adds no node kind and no field.
- J-RECPAT regeneration (2026-12-13): tree-sitter 0.27.1 at
  `.outline/audit/generator/bin/tree-sitter` (the `.outline/tools` copy is
  gone), `tree-sitter generate --abi 15`, Node v26.15.0, with a private
  `TREE_SITTER_LIBDIR` and `XDG_CACHE_HOME`. The same CLI reproduces the
  J-ANNVARARGS src/ byte for byte from that grammar. Two regenerations
  gave identical files. STATE_COUNT 1439 (was 1390), SYMBOL_COUNT 327
  (was 320), PRODUCTION_ID_COUNT 210 (was 208); TOKEN_COUNT stays 138.
  node-types.json gains one entry: `scoped_type_identifier` as a
  `record_pattern` child. There is no new node kind and no new field.

## grammar.js changes

`sloplint-grammar.patch` is the unified diff against the v0.23.5
grammar.js. Apply it from this directory with
`patch -p1 < sloplint-grammar.patch` on the upstream file (verified with
`patch --dry-run`).

- In Java 25, `when` starts a switch guard only in guard position.
  It can also name a loop variable or a pattern binding. Identifier
  tokens use the start and continuation categories of
  [`Character`](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Character.html#isJavaIdentifierPart(int)).
  String literals accept one or more `u` markers before four hexadecimal
  digits, as in [JLS 3.3](https://docs.oracle.com/javase/specs/jls/se25/html/jls-3.html#jls-3.3).
  The parser does not perform whole-file Unicode escape translation.
- [Java literal escapes](https://docs.oracle.com/javase/specs/jls/se25/html/jls-3.html#jls-3.10.7) use
  the same character and octal forms in strings, characters and text
  blocks. Only text blocks allow a backslash before a line ending. The
  literal corpus treats named ASCII escapes, non-Java string escapes and
  multi-character literals as errors.
- [Java 25 constructor bodies](https://openjdk.org/jeps/513) accept
  statements before and after one explicit constructor invocation.
  Blocks and ordinary methods do not gain an invocation statement.
  Regeneration with 0.27.1 and ABI 15 changes STATE_COUNT from 1439
  to 1443. The node types do not change.
- J-ANNVARARGS (upstream PR #206, commit ef003b2): `spread_parameter`
  accepts `repeat($._annotation)` between `$._unannotated_type` and
  `'...'`, per JLS 8.4.1
  (`LastFormalParameter: {VariableModifier} UnannType {Annotation} ...`).
  The pre-ellipsis repeat is upstream's fix, kept verbatim. The existing
  `repeat($._annotation)` after `'...'` is intentionally retained although
  upstream dropped it (see Origin): the vendored corpus case `Annotations
  before a spread parameter's ellipsis` (`int... @Foo x` in
  `test/corpus/expressions.txt`) covers it, and removing it would newly
  error files that parse today.
  `String @N ... xs`, `@N Object @N ... a`, and `String @lib.Valid ... v`
  now parse; the leading `@N` in the second shape still parses as
  `modifiers`, and the pre-ellipsis annotation lands inside
  `spread_parameter`, so `crates/sloplint-syntax/src/lang/java.rs`
  (`spread_param`, which reads the type text up to `...`) is unchanged.

- J-RECPAT (JLS 14.30.1, JEP 440 and JEP 456): `record_pattern` accepts a
  qualified record type (`scoped_type_identifier`), as in
  `case EvaluationResult.Value(var value)`. A record component also takes
  `_` as its name (`Infinity(boolean _)`), and is tree-identical to the
  `identifier` it was before. A `case` label also takes a comma-separated
  list of patterns that declare no variables: unnamed type patterns
  (`Long _`) and record patterns whose components bind nothing (`_`,
  `T _`, or such records nested). An optional `when` guard may follow.
  These are hidden `_unbound_*` rules. They alias to the existing `pattern`,
  `type_pattern`, `record_pattern`, `record_pattern_body` and
  `record_pattern_component` nodes, so consumers see no new node kind. Both
  record rules carry `prec.dynamic(1)`, so a record pattern beats a
  same-text method call (`Foo(_)`) in GLR ambiguity. The `_` element of a
  grouped pattern must be the `_` token, so a binding name (`String name,
  Integer _`) or a binding inside a nested record still errors, as javac
  requires. The single `pattern` and constant-expression label paths are
  unchanged.

## Constructs verified fixed

Each repro is accepted by `javac 25.0.4.1` and errored with the published
crate. `crates/sloplint-syntax/tests/grammar_gaps/java.rs` and
`test/corpus/sloplint_varargs_annotations.txt` guard them.

- `void m(String @N ... xs) {}`
- `void m(@N Object @N ... a) {}`
- `void m(String @Valid ... v) {}`, `void m(String @lib.Valid ... w) {}`,
  `void m(String @V2("x") ... v) {}`
- `void m(int @N ... ns) {}`, `void m(String @A @B ... xs) {}`
- `C(String @N ... xs) {}` constructors and
  `record R(String @N ... xs) {}` headers.
- Controls that already parsed and still parse with unchanged trees:
  `void plain(String ... xs) {}`, `void dims(String @N [] f) {}` (still a
  `formal_parameter` with an `array_type`), and
  `<T extends @N Object> T id(T x)` (still an `annotated_type` bound).

J-RECPAT: each repro is accepted by `javac 27.0.1.1 --release 22` and
errors with the J-ANNVARARGS tree. `test/corpus/sloplint_record_patterns.txt`
guards the trees.

- `case EvaluationResult.Value(var value) -> ...` and
  `case EvaluationResult.NoResult _ -> ...` (trino
  `InformationSchemaMetadata.java:262`, `ColumnJdbcTable.java:198`).
- `case TrinoNumber.BigDecimalValue(BigDecimal decimal) -> ...`,
  `case NumericExpression.Variable(String variable) -> ...`,
  `value instanceof Nested.Pair(_, Nested.Value(String text))`.
- `case Long _, Integer _ -> ...`, `case String _, java.util.List<?> _, Double _`,
  `case DateType _, TimeType _, TimestampType _ -> ...`.
- `case NotANumber(), Infinity(boolean _) -> ...`,
  `case Groups.Pair(_, _), Groups.Value(var _) -> ...`,
  `case Empty(), NoBindings.Wrap(A(_, var _)), CharSequence _ when ok -> ...`.
- Rejected by javac and still errors: `Value(var value, )`,
  `case String name, Integer _`, `case String _, Integer i`,
  `case String _, Outer(Inner(var value))`, `case null, Long _`,
  `case String _, 1`, `case String _, Integer _, ->`, `case String _, _`,
  `case MissingType.(var x)`.
- Controls whose XML trees did not change: constant labels
  (`case Color.RED, Color.BLUE`, `case var, 2` for a constant named `var`,
  `case var + 1, var << 2`), generic and guarded record patterns, and `var`
  as a local, field, method, label, package segment, lambda parameter,
  resource, enum constant and annotation element.

## Behaviour changes to know about

- Real sloplint binaries, built from the unpatched and the patched grammar,
  run with `--no-cache --format json --fail-on never --rule
  meta/parse-error`. Files that report `meta/parse-error`: guava 13 to 0,
  spring-framework 61 to 3, jdk21-src 0 to 0 (3275 + 9291 + 15619 .java
  files). Compared as sorted path sets, no file reports a parse error with
  the patched grammar that did not report one before, and 71 Java files
  stop reporting (13 guava, 58 spring).
- Annotations after `...` (`void m(String ... @B xs) {}`) were already
  accepted before this patch and still are, even though javac rejects them.
  That leniency predates this lane and is out of scope: removing it would
  newly error files that parse today. Upstream's own corpus case
  `Annotations before a spread parameter's ellipsis` (`int... @Foo x`)
  exercises the retained repeat, so the line is pinned by `tree-sitter test`.
- J-RECPAT on trino `core/trino-main/src/main/java` (2732 .java files,
  `tree-sitter parse` with each grammar). The failing set drops from 39
  files to 1, and no file fails that passed before. The pinned sloplint
  0.1.5 CLI reports `meta/parse-error` at all 6 replay rows. The new
  grammar parses those files with no ERROR or MISSING node. This lane did
  not rebuild the CLI.
- A grouped label accepts `var _` as a type pattern and `void _` as a
  record component, even though javac rejects both. The single-pattern
  rules already accept `case var x` and `Wrap(void x)`. Rejecting them only
  in groups would need a contextual `var` reservation, and that breaks
  valid `var` names (labels, package segments), so it is not done.

## Known still failing

These still report `meta/parse-error` after this patch and are out of scope.

- Three Kotlin test files in spring-framework using `vararg val` record
  components (`PersonWithAlias.kt`, `PersonWithoutAlias.kt`,
  `AnnotationAsyncExecutionInterceptorKotlinTests.kt`). They parse with the
  Kotlin grammar (`tree-sitter-kotlin-ng`), not this one; a Kotlin lane
  owns them.
- trino `UnwrapFunctionInComparison.java:34`: a statement before
  `super(...)` (JEP 513 flexible constructor bodies). It fails the same
  way before and after J-RECPAT; another lane owns it.

## Upstream corpus (`tree-sitter test`, tree-sitter-cli 0.27.1)

- Before, unpatched v0.23.5: 108 cases, 108 pass.
- After J-ANNVARARGS: 112 cases, 112 pass (108 upstream and 4 in
  test/corpus/sloplint_varargs_annotations.txt).
- After J-RECPAT, this directory: 120 cases, 120 pass. That is the 112
  above, with no expectation changed, and 8 cases in
  test/corpus/sloplint_record_patterns.txt (4 `:error`). In an isolated
  rebuild, the J-ANNVARARGS grammar fails the 4 positive cases and passes
  the 4 `:error` cases.
