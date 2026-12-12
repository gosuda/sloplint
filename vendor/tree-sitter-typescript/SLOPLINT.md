# sloplint vendored tree-sitter-typescript

This directory is the published crate tree-sitter-typescript 0.23.2 with a patched grammar.
The crate name and version are unchanged. It builds the typescript and tsx parsers.
The workspace uses it as a path dependency.
The grammar now extends the vendored `vendor/tree-sitter-javascript` (0.25.0 plus sloplint patches).
The published crate extended tree-sitter-javascript 0.23.1.

## Provenance

- Upstream repo: https://github.com/tree-sitter/tree-sitter-typescript
- Upstream tag: v0.23.2. Published crate version: 0.23.2.
- Date of the patch: 2026-10-20.
- Reference for the `using` work: upstream PR #357 (open draft, not merged).
  It bumps the JS grammar to 0.25. This change takes the same direction in fewer edits.
- Generator: tree-sitter-cli 0.27.1 with Node v26.15.0.
  Run `tree-sitter generate --abi 15` in `typescript/` and `tsx/`.
- Grammar files are ES modules (`import` and `export default`), converted from CommonJS.
  The CLI 0.27.1 loads them with Node v26.12.0 and with `--js-runtime native` (no Node).
  Both runtimes give a byte-identical `parser.c` for typescript.
  No older Node was tested.
- How `common/define-grammar.js` resolves the JS grammar:
  `import JavaScript from '../../tree-sitter-javascript/grammar.js'`.
  That is the sibling directory `vendor/tree-sitter-javascript`.
  The npm package `tree-sitter-javascript/grammar` is no longer used.
  No `node_modules` directory is needed.
- `src/` is regenerated for typescript and tsx. `scanner.c` and `common/scanner.h` are unchanged.
- `test/corpus/` holds the upstream corpus and the `sloplint_*.txt` guard files.
  `tsx/test/corpus/` also runs the shared super type-query guards in the TSX parser.
- `sloplint-grammar.patch` is the unified diff of the three grammar files against the tag.

## Grammar changes

- `using` and `await using`: the hack `optional('using')` in `assignment_expression` is removed.
  Declarations now come from JS 0.25.0: `using_declaration` (field `kind`),
  `for (using r of xs)` and `for (await using r of xs)` (`for_in_statement`, field `kind`),
  and `for (using x = f();;)` (`for_statement.initializer`, a sloplint change in the JS grammar).
  The TypeScript `variable_declarator` is reused. `using f: Disposable = g();` parses.
  `using x = f();` is a declaration, not an assignment.
- Optional chaining: JS 0.25 reserves keywords everywhere except after `.` and `?.`.
  A literal `'?.'` in the TypeScript rules made tree-sitter keep `optional_chain` as a non-terminal.
  The state after `?.` then lost the "properties" reserved set, and `a?.delete(b)` failed.
  The three literal `'?.'` (call_expression and two type-query rules) are now
  `alias($.optional_chain, '?.')`. The tree is the same: an anonymous `?.` node.
- Variable named `of`: the TypeScript `variable_declarator` override lacked the JS
  `alias('of', $.identifier)`, so `for (var of;;) {}` failed. It is added back.
- [Withdrawn upstream PR #387](https://github.com/tree-sitter/tree-sitter-typescript/pull/387)
  treated `super` as a keyword only in the member branch of a type query.
  That broke `typeof super`, `typeof super['foo']`, `typeof super[]` and
  `typeof super<T>`. Removing the branch alone still fails because the
  vendored JavaScript grammar reserves `super`. The type-query word set
  excludes just `super` from the inherited set. The normal identifier
  path now handles all four forms, including the outer lookup and array.
- Inside parentheses, `typeof` can also start a JavaScript expression.
  Keep the expression parse available alongside a qualified type name
  rooted at `super`. The type path uses the normal precedence for union,
  intersection and conditional types. It accepts spaces and comments
  before type arguments or `[`, but not a line break or a
  line-terminating character. It also treats intersections before
  unions, as the TypeScript compiler does. Type queries use an
  `identifier` leaf; expression-level `super` stays a keyword.
- These inputs parse cleanly in both dialects, although `tsc` 7.0.2
  rejects them:
  - Sloplint main accepts them too; the upstream base reports errors:
    `type T = (typeof super.foo/*\n*/[0]);`,
    `type T = (typeof super.foo/*\n*/<T>);`,
    `type T = (typeof super.foo\n extends A ? B : C);`,
    `type T = [(typeof super.foo)\n[0]];` and
    `const y = x as (typeof super.foo)();`.
  - Sloplint main and the upstream base accept them too:
    `type T = number | typeof super?.foo;`,
    `type T = number | typeof super.#x;`,
    `type T = number | typeof super.foo();` and
    `type T = typeof super.foo\n<T>;` (no parentheses).
  - The upstream base accepts them; sloplint main reports errors:
    `type T = typeof super();`, `type T = typeof super()[];` and
    ``type T = typeof super?.['p'];``.
- Inside parentheses, a line break before `<T>` reports an error, as it
  does in the compiler: `type T = (typeof super.foo\n<T>);`.
- One TypeScript adapter change in crates/sloplint-syntax/src/lang/typescript.rs:
  `exported_names` skips empty names. The grammar gives the anonymous keyword `default`
  no named node, so a bare `default` in an export list reads as an empty name and would
  otherwise poison the public fact of other declarations.
- Type queries: the property of `_type_query_member_expression` and of
  `_type_query_member_expression_in_type_annotation` uses `reserved('properties', ...)`.
  `import('x').default` and `typeof Map.prototype.delete` parse.
- Decorators: `decorator_parenthesized_expression` takes any expression (as PR #357 does).
  `@(super.decorate)` is an expression. Preserve the vendored correction
  from `(identifier)` to `(super)` for the keyword. TypeScript 7.0.2
  accepts the upstream class with this decorator in both dialects under
  `tsc --noCheck --noEmit`. This is the only changed upstream tree.
- Inherited from the vendored JS grammar: lenient escapes in templates, JSX reserved words,
  reserved words as export and import names, and the `await` precedence.

- `export type *` and `export type * as ns`: `export_statement` accepts
  `export type` with `*`, `* as ns`, or a named export clause
  (`export type * from './t';`, `export type * as ns from './t';`,
  `export type { A } from './t';`). TS 3.8+ syntax; same shape in the tsx
  grammar via the shared `common/define-grammar.js`.

- `import(...)` inside `foo<T>()`: upstream v0.23.2 drops the type-side fork when
  `call_expression`'s `$.import` and the hidden type-query rules share the `import`
  shift in a merged state, so `foo<typeof import("m")>()` and `foo<import("m")>()`
  failed (vitest's `importOriginal<typeof import("...")>` pattern). `import` moved
  out of the multi-choice function fields of `_type_query_call_expression` and
  `_type_query_call_expression_in_type_annotation` into two dedicated hidden rules
  `_type_query_import_call_expression` and `_type_query_import_call_expression_in_type_annotation`
  (single production `seq(import, arguments)`, each aliased to `call_expression`).
  The new aliases appear next to every `alias($._type_query_call_expression*, $.call_expression)`
  use site. Conflicts added: `[call_expression, _type_query_import_call_expression]`,
  `[call_expression, _type_query_import_call_expression_in_type_annotation]`,
  `[call_expression, instantiation_expression, binary_expression, unary_expression]`,
  `[type_query, unary_expression]`. `Foo<Bar<typeof bar>>` still parses; the
  `$.call_expression`-as-operand route was rejected because it killed that
  nested-generic `typeof` case.

- `foo<T>` tagged templates, `import("m").T[]` and `import("m").T[K]`: upstream
  v0.23.2 rejects `styled(Link)<P>\`...\`` / `sql<T>\`...\`` (instantiation
  expressions could not be a template_call function — a `!` was demanded) and
  cannot suffix `import("m").T` with `[]` or `[K]` (`array_type`/`lookup_type`
  only wrapped `primary_type`, while the in-annotation member chain is a `type`
  member). `instantiation_expression` joins the template_call function choice;
  both rules also wrap the `_type_query_member_expression_in_type_annotation`
  member alias. Trees: `call_expression(function: instantiation_expression,
  arguments: template_string)`, `array_type(member_expression(call(import)))`
  and `lookup_type(member_expression(call(import)), index)`. The TS adapter
  unwraps `instantiation_expression` when computing a call's callee, so
  `logger.info<T>\`msg\`` still reports `logger.info`.

## Verified fixed

- `using x = f();`, `await using x = f();`, `using a = 1, b = 2;`, typed `using`.
- `for (using r of xs)`, `for (await using r of xs)`, `for await (await using r of xs)`.
- `for (using d1 = open(), d2 = null;;)`.
- Tagged templates with invalid escapes in typescript and tsx.
- Parity with the published grammar on keyword property names, type queries, JSX
  attributes and export names (all of them failed with plain JS 0.25.0 under TypeScript).
- Real corpora, parsed with `tree-sitter parse` using the published and the patched
  libraries, files with a parse error:
  50072 TypeScript files: 1986 before, 1890 after, 120 fixed, 24 new failures.
  All 24 are compiler test fixtures for invalid code or error recovery (tsc conformance
  fixtures that require an error, swc and oxc invalid-fixture files). No real project file regressed.
  1278 TSX files: 49 before, 49 after, 0 changes.
- Tree shape on 1160 sampled TypeScript files that parse in both: 0 differences.

## Known still failing

- `using` as a plain identifier at the start of a statement (`using = 1;`, `using(x);`).
  The published grammar fails on these too.
- Reserved words as type names, as in `class void {}` or `interface void {}`.
  They are invalid, but the published grammar accepted them.
- Bare `super` inside a parenthesized type query reports an error,
  although `tsc` 7.0.2 accepts it: `type T = (typeof super);`,
  `(typeof super['x'])`, `(typeof super[])`, `(typeof super<T>)`,
  `(typeof super | B)`, `(typeof super [0])` and
  `interface I { m(): (typeof super); }`. The upstream base and sloplint
  main report errors for all seven. A qualified name such as
  `(typeof super.foo)` parses.
- Flow annotations in `.js` files.

## Upstream `tree-sitter test` corpus

- `tree-sitter test` passes 145 of 145 cases at the root (112 upstream,
  33 local) and 19 of 19 in `tsx/`. The applicable shared cases pass
  144 of 144 under each parser. Fifteen type-query guards fail on
  sloplint `f4437817` or the previous branch tip in each dialect.
- Comparing all 112 upstream `75b3874` inputs separately in each dialect,
  111 parse without errors. Of these, 110 have identical ranged trees.
  The only difference is the decorator keyword correction above. The
  remaining input in each dialect belongs to the other dialect and
  still produces the same error tree.

## Regenerating

1. Regenerate `vendor/tree-sitter-javascript` if its `grammar.js` changed.
2. Run `tree-sitter generate` in `typescript/` and in `tsx/` with tree-sitter-cli 0.27.1.
3. Run `tree-sitter test` here and again inside `tsx/`.
