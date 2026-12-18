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
- `src/` is regenerated for `typescript` and `tsx`.
  `typescript/src/scanner.c` and `tsx/src/scanner.c` are unchanged.
  `common/scanner.h` handles JSX entities in text and attributes and line
  breaks before generic call signatures.
- `test/corpus/` holds the upstream corpus and the `sloplint_*.txt` guard files.
  `tsx/test/corpus/` also runs the shared super type-query and generic
  call signature guards in the TSX parser.
- `sloplint-grammar.patch` is the unified diff of the three grammar files,
  `common/scanner.h`, and the revised `test/corpus/declarations.txt`
  interface-method fixture against the tag.

## Grammar changes

- A deferred import binds a namespace: `import defer * as lazy from "./work.js";`. A dynamic `import.defer(path, options)` accepts an optional second argument. The name `defer` still works in ordinary default and named imports, including `import { defer as runLater } from "./work.js";`.
- Template literal types accept escaped backticks and dollar signs. Only an unescaped interpolation opens a type expression.
- A line break before `<` can start another call signature in an object
  type or interface. The scanner emits a member separator only after a
  completed signature or a typed property. A bare name still takes its
  own type parameters, as in `method` followed by `<T>(): T` on the next
  line. A line break inside a block comment counts. The ordinary
  expression scanner still treats `<` as a continuation.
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
- Callback parameters can be named `string`, `unknown`, `never` or `undefined`.
  Both dialects distinguish `(string) => void` from a parenthesized `(string)`
  type. Neither `void` nor `unique symbol` can be used as a parameter name.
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
  reserved words as export and import names, the `await` precedence, JSX literal
  ampersands and extended HTML character references (with the matching
  `common/scanner.h` scanner rules).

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
- Generic import types: both dialects accept `type C<T> = import('./connect.js').Config<T>;` and `type M<T> = import('m').N.K<T>[];`. `generic_type.name` accepts the in-annotation member alias (`_type_query_member_expression_in_type_annotation` aliased to `member_expression`), so `<T>` is the generic type's `type_arguments`, outside the `import(...)` call. `array_type` accepts a `primary_type` (which includes `generic_type`) or that same member alias, then `[]`; `lookup_type` accepts a `primary_type` or that same member alias, then `[` type `]`. This covers the plain `import("m").T[]` / `Options[K]` forms and the generic `N.K<T>[]` / `Options<T>[K]` forms. `index_type_query` is `keyof` plus a `primary_type`, and `template_type` is `${` plus a `primary_type` or `infer_type` and `}`; `primary_type` includes the in-annotation member alias, so both accept `keyof import('m').T` and `` `${import('m').T}` ``. In both, the only `call_expression` is `import('m')`. An incomplete member (`keyof import('m').;`) and an unterminated substitution still report an error. `type_query` keeps the `typeof import('query').factory<T>` form; its choices include the import-call alias (`_type_query_import_call_expression` aliased to `call_expression`) and the instantiation alias. These import references stay module references: a type argument on one does not become a runtime call in the adapter facts.
- Asserted assignment targets: both dialects accept `[x as any] = values;`, `[v as any, o.p as string] = values;`, `[x as any = 0] = v;`, `[...x as any] = v;`, `({a: x as any} = obj);` and the loop header `for ([x as any] of rows) {}`. `_asserted_destructuring_pattern` aliases `_asserted_array_assignment_pattern` to `array_pattern` and `_asserted_object_assignment_pattern` to `object_pattern`; it is a choice for `assignment_expression.left`, and `_asserted_assignment_lhs` (an asserted target or a nested asserted pattern) is also added to `_for_header` before `in`/`of`. The target (`_asserted_assignment_target`, aliased to `as_expression`) is an identifier, member expression, or subscript expression followed by `as` and a type. An element may carry a default (`_asserted_assignment_default`, aliased to `assignment_pattern`: asserted lhs, `=`, expression), an array or object list may end in an asserted rest element (`...` plus the same target, aliased to `rest_pattern`), and an object pair's value is the same element rule. Ordinary elements may precede or follow an asserted element. In an asserted array pattern, a rest element must come last, with no trailing comma. Declarations still fail in these positions (`const [x as any] = values;`, `const [x as any = 0] = v;`, `const [...x as any] = v;`, `const {a: x as any} = obj;`, `for (const [x as any] of rows) {}`), because `variable_declarator` uses `_destructuring_pattern`, not these rules. Binary targets and missing parts still fail: `[x + y] = values;`, `[x + y as any] = values;`, `[x + y as any = 0] = v;`, `[...x + y as any] = v;`, `for ([x + y as any] of rows) {}`, `({a: x + y as any} = obj);`, `[...x as] = v;` and `[x as any = ] = v;`. Adapter facts write only the asserted value, not identifiers in its `as` type. Node `stripTypeScriptTypes` accepts the asserted assignment forms.
- Contextual `abstract`: in an interface or object type, `abstract` followed by
  an optional `?` and a callable signature stays a property name, as in
  `abstract?(): void`. In an abstract class, `abstract` before a method name
  still takes the modifier, as in `abstract foo(): void`
  (`abstract_method_signature`).

- An auto-accessor can follow field modifiers, as in `static accessor value`
  or `abstract override accessor value`.
  A field or method named `accessor` keeps that name. A line break after
  `static accessor` can start a separate field.
- Ordinary class fields and methods cannot use commas as separators.
  Index signatures retain their comma form. Flow-style `declare class`
  bodies still accept comma-separated member signatures.

- Both dialects accept keyword tuple labels and variance on class, interface and alias parameters. A parameter named `out` still denotes a type name. Functions do not admit variance modifiers.
- A tuple can contain both a label such as `type: string` and a qualified type such as `type.Inner.Key`. An import type needs a call: `import("pkg").Key`, not `import.Key`. In the predicate `type is string`, `type` is the parameter name; in `type<number>`, it is the generic type name; in `...type.Rest[]`, it is the root namespace qualifier of the qualified spread type.
- Qualified names parse with a keyword middle segment: `foo.as.T`, `foo.type.T`, `foo.abstract.T`, and `foo.satisfies.T`, including a repeated keyword segment in `foo.as.type.T`. A spread form parses the same way: `...foo.as.T[]`.
- A direct alias value `type A = intrinsic;` is complete, as is
  `type A = intrinsic.T;`. Continuing bare `intrinsic` directly, with
  `<number>`, `[]`, `| t`, `& t`, a conditional `extends`, or
  `['x']`, is invalid. Qualified or nested uses are valid, including
  `intrinsic.T<number>`, `(intrinsic[])`, `A<intrinsic<number>>`,
  `string | intrinsic[]`, `let x: intrinsic<number>;`, and the alias
  name in `type intrinsic<T> = T;`.
- An alias named `as` is valid locally in `type as = number;` and in `export declare type as = string;`. The direct form `export type as = string;` is invalid. A property or method can be named `export` (`export: string;`, `export(x: number): string;`), but object types and interfaces cannot contain export statements.

## Verified fixed

- `type Dual = { (): <A>(self: E<A>) => E<A>` followed on the next line
  by `<A>(self: E<A>): E<A> }` has two sibling `call_signature` nodes.
  TypeScript 7.0.2 (`tsc --noCheck --noEmit --noResolve`) accepts all 19
  affected Effect files. All 19 failed to parse before the change and
  now parse cleanly in both dialects. Both parsers reject same-line
  overloads without a separator and a new `<A>` without a parameter list.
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

- `tree-sitter test` passes 150 of 150 cases at the root (112 upstream,
  38 local) and 24 of 24 in `tsx/`. Three of the five generic call
  signature cases fail with the previous parser in both dialects.
  Fifteen type-query guards fail on sloplint `f4437817` or the previous
  branch tip in each dialect.
- Comparing all 112 upstream `75b3874` inputs separately in each dialect,
  111 parse without errors. Of these, 110 have identical ranged trees.
  The only difference is the decorator keyword correction above. The
  remaining input in each dialect belongs to the other dialect and
  still produces the same error tree.

## Regenerating

1. Regenerate `vendor/tree-sitter-javascript` if its `grammar.js` changed.
2. Run `tree-sitter generate` in `typescript/` and in `tsx/` with tree-sitter-cli 0.27.1.
3. Run `tree-sitter test` here and again inside `tsx/`.
