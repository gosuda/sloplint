# tree-sitter-objc, vendored for sloplint

Original import: 2026-10-20. Guard repairs: 2026-12-13 and 2026-12-14.

## Origin

- Upstream repository: https://github.com/tree-sitter-grammars/tree-sitter-objc
- Upstream tag: v3.0.2 (`18802acf31d0b5c1c1d50bdbc9eb0e1636cab9ed`, matches the
  crate `.cargo_vcs_info.json` sha1).
- Published crate: tree-sitter-objc 3.0.2 (crates.io). Name and version are unchanged.
- This directory is the published crate plus the patch below. Local crate
  metadata and the Rust build script package the generated parser in `src/`,
  while the original `Cargo.toml.orig` records the upstream metadata.
  `README.md` and `queries/` are the published files (the crate ships no
  `LICENSE` file; the tag's is used).
- Added from the upstream tag (the crate does not ship them): `LICENSE`,
  `grammar.js`, `tree-sitter.json`, `test/corpus/` (the upstream C regression
  suite, the only corpus upstream ships). The inputs under `test/corpus/c/`
  come from the tag. Two expected trees differ as described below. The
  `sloplint_*.txt` files are local.
- Added for packaging, not from upstream: `.gitattributes` pins
  `test/corpus/c/crlf.txt` to `-text`, so the CRLF fixture keeps its carriage
  returns on machines with `core.autocrlf=input` (without the pin, `git add`
  normalizes them away and the CRLF case stops testing CRLF handling).
- `sloplint-grammar.patch` covers `grammar.js` and `src/scanner.c`.
  Reversing the previous patch locally, then applying this one with
  zero fuzz, reproduces both inputs byte for byte. This offline check
  does not verify the upstream tag.
- Upstream `master` is byte-identical to v3.0.2 in `grammar.js`; none of these
  fixes exist upstream.

## Why

The published grammar reports a parse error on valid Objective-C that ships in
AFNetworking and SDWebImage headers. sloplint skips a whole file on any error
node, and `.h` files that fail as C fall back to C++ then Objective-C, so
these headers were skipped entirely. These patches remove the errors
reproduced on the two corpora (343 `.h`/`.m` sources). Every fix below was
checked against the real headers; Apple-macro shapes follow the Foundation
headers (`NSObjCRuntime.h`, `NSAvailability.h`), not the preprocessor output.

## Regenerating src/

- Tool: tree-sitter-cli 0.27.1.
- The `grammar.js` starts with `require('tree-sitter-c/grammar')`. For
  regeneration it MUST resolve to this repo's own `vendor/tree-sitter-c`
  (e.g. `NODE_PATH=<repo>/vendor`): the grammar inherits and references
  sloplint-only C rules such as `preproc_ifdef_in_statement`, so pointing
  it at upstream tree-sitter-c (any tag) fails to load with
  `Undefined symbol 'preproc_ifdef_in_statement'`. No file from it is
  copied here. Do not leave a `node_modules/` dir behind.
- Commands, run in this directory:
  `NODE_PATH=<repo>/vendor tree-sitter generate`, then
  `NODE_PATH=<repo>/vendor tree-sitter test`.
- Pack the generated source with `zstd -19 --long=27 -c src/parser.c >
  src/parser.c.zst`. Cargo unpacks this file into `OUT_DIR`. Run the Rust
  tests after repacking. The uncompressed parser exceeds the GitHub file
  limit and is not part of the crate.
- It rewrites `src/parser.c`, `src/grammar.json`, `src/node-types.json` and
  `src/tree_sitter/*.h`. `src/scanner.c` is hand-written and not generated.
- 2026-11-26 refresh: regenerated against the current patched C base after
  lane #94 carried the upstream tree-sitter-c PR #331/#329 shapes into
  `vendor/tree-sitter-c` (optional case-range `end`, inline enum underlying
  types, `[sized_type_specifier, enum_specifier]` conflict). Only
  `src/grammar.json` changed; `src/parser.c` and `src/node-types.json` are
  byte-identical, so parsing behavior is unchanged. `tree-sitter test`
  109/109 before and after; `grammars.sh verify tree-sitter-objc` passes.
- Regenerating the unpatched grammar with 0.27.1 moves the parser from ABI 14
  to ABI 15 with no rule and no node-kind change (454 kinds before and after).
- `test/corpus/sloplint_*.txt` holds 81 cases alongside the 75 upstream
  inputs. In `sloplint_guarded_members.txt`, the protocol property and the
  method after `@synthesize` now have their unguarded shapes.
  The include cases pair an unguarded directive with a guarded one so the
  corpus checks both node kinds. The Rust tests check argument ranges
  separately.
- A note on harnesses: the `tree-sitter` CLI caches compiled parsers by
  language name, so every CLI number below was measured with a private
  `XDG_CACHE_HOME`. Cargo-harness numbers use the vendored crate through the
  workspace build. Verdicts throughout are raw-tree `root.has_error()` plus a
  `to_sexp` MISSING scan, which also sees hidden recovery nodes that cursor
  walks miss.

## Changes to grammar.js

A selector fragment such as `copy:` occupies one macro argument. The analyzer requires an earlier function-like macro definition in the file and checks its arity. It recognizes definitions in function bodies. A call after a conditional group must have a valid argument count in every possible arm. The analyzer ignores directives in inactive arms of literal `#if 0` and `#if 1` groups. An `#undef` cancels that definition. Ordinary calls cannot take bare selector fragments.

The C grammar supplies the statement boundary for a macro with a balanced `(;)` argument. In a `do` loop, the macro statement ends before `while`. The inherited C parent also lets a run of statement macros with nested arguments end at a closing brace or before runtime control flow, without consuming the next statement.

- Conditional directives can enclose an ivar block, select individual
  fields or choose dictionary entries. A guarded last entry can omit
  its comma. `NS_NOESCAPE` can qualify a block pointer or follow a
  parameter without becoming its name.
  A storage guard on a C prototype also controls the linkage of the
  definition that follows it.
- Objective-C inherits storage-qualified macro declarations and file-scope
  macro initializers from C. In a record, a field macro requires an argument
  list and a semicolon.
- Fixed-underlying-type enum typedefs: `type_definition` gains a
  `typedef NS_ENUM(UIntegerType, Name) { ... };` alternative, also accepting
  `NS_OPTIONS`, `NS_ERROR_ENUM`, `CF_ENUM`, `CF_OPTIONS` and `NS_CLOSED_ENUM`.
  The macro call is parsed by a hidden `_ns_enum_specifier` rule aliased to
  `enum_specifier` with the same `name`, `underlying_type` and `body` fields
  a plain `typedef enum Name : Type { ... };` would carry. The rule must be
  named: aliasing an inline `seq` renames each child instead of wrapping them.
  `NS_ERROR_ENUM`'s first argument is a domain value, not a type, but it takes
  the same `underlying_type` field position; adapters ignore the field value.
- Trailing string-enum annotations: `_type_definition_declarators` accepts one
  of `NS_STRING_ENUM`, `NS_EXTENSIBLE_STRING_ENUM`, `NS_TYPED_ENUM`,
  `NS_TYPED_EXTENSIBLE_ENUM` after the declarators
  (`typedef NSString * Name NS_STRING_ENUM;`). Anonymous tokens add no node.
- Bare Apple annotation macros: a hidden `_standalone_annotation` rule matches
  `NS_ASSUME_NONNULL_BEGIN`, `NS_ASSUME_NONNULL_END`, `NS_SWIFT_NONISOLATED`
  and `NS_SWIFT_UI_ACTOR` on their own line. It is a member of
  `_top_level_item`, `_block_item` and `interface_declaration`, covering
  regions, `@interface` prefixes, and the `NS_ASSUME_NONNULL_END` that sits
  inside `@interface..@end` (SDImageFramePool.h). Every occurrence in the
  corpora is on its own line, so no declaration-modifier membership was
  needed. Hidden with only anonymous tokens: no new node kind.
- Preprocessor macro names: the new keywords beat `identifier` in the lexer,
  which would break the `#ifndef NS_ENUM` / `#define NS_ENUM(...)` fallback in
  SDWebImageCompat.h. A hidden `_preproc_macro_name` rule (plain identifier or
  any introduced keyword) is now the `name` of `preproc_def`,
  `preproc_function_def`, the generic `preproc_ifdef` / `preproc_elifdef`, the
  objc `preproc_undef`, and every `preproc_ifdef`/`preproc_elifdef` the
  `preprocIf` helper generates.
- Preprocessor argument ranges: `preproc_call` keeps the vendored C
  grammar's comment handling, but only matches the newline in its final
  immediate token. Including horizontal whitespace in that token moved
  the start of the argument back onto the separator. Clang's raw tokens
  put `A` in `#undef A` and `mark` in `#pragma mark` after that space,
  as does v3.0.2. The same applies to an unguarded `#include` in a
  class or protocol body. The tree-sitter corpus does not compare byte
  ranges, so `member_include_arguments_exclude_leading_space` checks
  the source slices, including trailing spaces and `H(a.b)`.
  Blanks may follow the directive name alone or a trailing block comment.
  The external scanner in `src/scanner.c` reads them together with the
  newline in either case. A blank-led token in the internal lexer
  shares its lex state with the next argument and comment, and started
  them on the separator (`#pragma mark /* c */ x`, `/* c */ /* d */`).
  Here the directive ends at the newline and the next line keeps its
  own node. See the directive limits below for v3.0.2.
  `blanks_after_a_trailing_directive_comment_end_the_directive`,
  `directive_items_after_a_comment_exclude_the_separator` and the
  `sloplint_preproc.txt` case cover member, struct, function and
  top-level positions with spaces and tabs.
  `sloplint_blank_directives.txt` checks that spaces or a tab after
  `#pragma` leave the next declaration outside the directive.
- Feature checks in `#if`: `preproc_argument_list` also accepts
  `string_literal` and `system_lib_string`, so `#if
  __has_warning("-Wunguarded-availability-new")` and `#if
  __has_include(<UIKit/UITraitCollection.h>)` parse. One conflict is declared
  for this: `[$._preproc_expression, $.preproc_argument_list]`.
- Availability attributes: `API_DEPRECATED_WITH_REPLACEMENT` joins the
  `availability_attribute_specifier` names; its string plus
  platform-version-group arguments already fit the argument shapes
  (`API_TO_BE_DEPRECATED` is an identifier inside a version group).
- `NS_EXTENSION_UNAVAILABLE("...")` can follow `FOUNDATION_STATIC_INLINE`
  before a function definition.
  Apple availability attributes can also follow the declarator before a function body.
  The availability annotation is not a call.
- A stack of availability attributes may precede a typedef. Both function
  pointers and Apple enum aliases keep their ordinary declarators. An
  ordinary declaration with the same prefix is still a declaration.
- Stacked trailing attributes: `declaration` and `struct_declaration` take
  `repeat` instead of one `optional` declaration modifier, so
  `... API_UNAVAILABLE(ios, tvos, watchos) API_DEPRECATED("...", ...)` parses
  on properties and declarations (methods already repeated).
- Mid-enumerator attributes: `enumerator` accepts declaration modifiers
  between the name and the `= value`
  (`Foo API_DEPRECATED("...", ...) = 1 << 18,`). One conflict is declared:
  `[$.enumerator]`.
- Numeric availability attributes may precede a class interface.
- Conditional compilation may switch message arguments, message
  prefixes, method signatures or conditions before a shared body.
  Each message prefix owns its receiver and the common trailing
  arguments. Wrapped messages retain each branch’s outer call. A shared
  method body contributes one function. If the signatures differ, rules
  that require an unambiguous API skip that method.
- Member guards: `#ifdef` and `#ifndef` keep the generic `preprocItem`
  alternatives. The opening, `#elif` and `#else` arms also accept method
  definitions in implementations and `@property` in interfaces and
  protocols. The guarded property rule shares the ordinary declaration
  body but starts with `@` and immediate `property`. Reusing the existing
  `@` lookahead kept that revision's generated parser below 100 MiB. Adding
  `property_declaration` directly grew it to 113,292,972 bytes. Nested
  `#ifdef` blocks and `#elifdef` arms still lack the property rule.
  The scoped alternatives proposed
  in [withdrawn upstream PR #30](https://github.com/tree-sitter-grammars/tree-sitter-objc/pull/30)
  rejected valid enums, unions, empty declarations, forward declarations
  and protocol requirements. In this grammar they also turned calls into
  declaration macros and added implementation wrappers. `#if` still
  uses the scope-specific rules.

- Member macro generators: `interface_declaration` and
  `implementation_definition` accept `$.macro_declaration`, so a bare
  `NAME(args)` line between members parses as a declaration macro
  (`AAPropSetFuncImplementation(AAOptions, NSString *, name)` in AAChartKit,
  `QMUISynthesizeBOOLProperty(isOn, setOn)` in QMUI_iOS).
- A method can have `#pragma` and `#define` lines between its selector and body. A declaration after a directive cannot replace the method body.
- Trailing method attributes: `method_definition` and `method_declaration`
  take `repeat(choice($._declaration_modifiers, $.macro_qualifier))`, so
  identifier-shaped attribute macros after the selector parse
  (`- (void)m SPU_OBJC_DIRECT { ... }` in Sparkle).
- Bare statement macros: `_non_case_statement` gains
  `alias(prec.dynamic(-2, $.identifier), $.macro_declaration)`, so a lone
  identifier on its own line inside a method body parses as a statement
  macro (`MJRefreshCheckState`, `BeginIgnorePerformSelectorLeaksWarning`).
  Unreachable as an `expression_statement` (no `;`) and dynamic -2 keeps any
  declarable read ahead of it.

- `#if` inside a method signature's selector list: a new
  `preprocIf('_in_method_signature')` suite whose arm items are
  `selector ':' param` pairs or `, ...`, aliased into the
  `method_declaration`/`method_definition` parameter repeats —
  `- (instancetype)initWithEd:(NSString *)ed\n#if LEGACY\n
  dsa:(NSString *)dsa\n#endif\n error:(NSError **)e;` (Sparkle).
- The `preprocIf('')` arm set and C-base rules ride the vendored C
  grammar via `node_modules/tree-sitter-c`; regenerating pulls in the
  latest C fixes (bare `NAME` arms, `__ASM`, declaration-specifier arms).
- Inside `@implementation`, a C function definition can end with one or more
  semicolons after its closing brace, even with an intervening comment.
  `crates/sloplint-syntax/tests/grammar_gaps/objc.rs` checks that the following
  method and its call to the helper survive both plain and guarded definitions.
  With the patched C grammar, tree-sitter-cli 0.27.1 and ABI 15, all 156
  vendored cases passed.

## Adapter impact

Node kinds and fields that `crates/sloplint-syntax/src/lang/objc.rs` depends
on keep their names. `node-types.json` gains no new named kind (every new rule
is hidden or an alias); `enum_specifier` gains one optional `macro` field that
no hook reads. `tag_typedef` reads the aliased `name`/`body` fields, so
`NS_ENUM` names are type facts with no Rust change.
`crates/sloplint-syntax/src/lang/objc.rs` is untouched.

One known shape change: in `#ifndef NS_ENUM` / `#define NS_ENUM(...)` (and the
`NS_OPTIONS` pair) the macro name is now an anonymous keyword token instead of
an `(identifier)` node. No hook reads preproc macro names (only `value` is
read, for `##`), but a custom query matching `(preproc_ifdef name:
(identifier))` no longer matches those four spots.

## Constructs verified fixed

Each was a parse error with the published crate (raw tree, `has_error` plus
MISSING scan); each is clean now.

- `typedef NS_ENUM(NSUInteger, X) { ... };`, `NS_OPTIONS` with `1 << N`
  values, `typedef NS_ERROR_ENUM(Domain, X) { ... };`
- `typedef NSString * X NS_STRING_ENUM;` (and the `EXTENSIBLE` / `TYPED`
  siblings, pointer and integer forms)
- `NS_ASSUME_NONNULL_BEGIN` / `_END` around and inside `@interface`,
  `NS_SWIFT_NONISOLATED` / `NS_SWIFT_UI_ACTOR` before `@interface`
- `API_UNAVAILABLE(..) API_DEPRECATED("..", ..)` stacked on a property,
  `API_DEPRECATED_WITH_REPLACEMENT("..", ios(..), ..)` on a method,
  `API_AVAILABLE(macos(..), ..)` on a property
- `Foo API_DEPRECATED("...", macos(10.10, 10.10)) = 1 << 18` in an enum body
- `- (instancetype)initWithEd:(NSString * _Nullable)ed` newline `#if
  SPARKLE_BUILD_LEGACY_DSA_SUPPORT` newline `dsa:(NSString *
  _Nullable)dsa` newline `#endif` newline `error:(NSError **)error;`
- `#if __has_warning("...")`, `#if __has_include(<...>)/("...")`
- `- (void).cxx_destruct;` — clang's synthesized `.cxx_destruct` selector
  in class-dumped headers; `method_selector_no_list` accepts a leading
  `.` before the identifier
- `enum { kMax = 100, };` and `struct _opaque_pthread_rwlock_t;` inside
  `@interface` ivar braces — `instance_variable` gained a declarator-less
  `enum_specifier`/`union_specifier`/`struct_specifier` + `;` arm
- `SEL selector __unused = 0;` — `init_declarator` mirrors the C base's
  post-declarator `macro_attribute`/`macro_qualifier`/`ms_call_modifier`
  repeat (the ObjC override had dropped it)

## Guarded method definitions (2026-12-14)

In an `@implementation` guard, `_method_definition_sign` reduces `+` or
`-` before the inherited C unary expression can shift the return type.
The rest of the method uses the same rule as an unguarded definition.
A semicolon after the closing brace stays with the method instead of
becoming an empty statement. Guards inside method bodies still parse
`-x;` as a unary expression. Nested `#ifdef` and `#elifdef` arms still
use the generic rules.

`sloplint_guarded_methods.txt` covers both signs, a multi-part selector,
alternative arms, invalid definitions and a guarded unary expression.
Clang 23.1.7 accepted the active valid arms and rejected the negative
controls with `-x objective-c -std=gnu23 -fobjc-runtime=macosx-13.0
-fsyntax-only`. CLI 0.27.1 with ABI 15 and `NODE_PATH=<repo>/vendor`
generated a 103,367,248-byte `src/parser.c`. All 156 corpus cases passed.
Of 81 listed Objective-C failure inputs, 14 now parse cleanly and
`RKMappingTest.m` still fails on an interface declaration.

## Member guards and corpus comparison (2026-12-13)

Regenerated with CLI 0.27.1, ABI 15 and `NODE_PATH=<repo>/vendor`.
On the 22 Clang-valid examples from PR #30, v3.0.2 and this grammar
produce byte-identical trees, including fields and ranges. Before the
repair 12 had errors or missing nodes, three static assertions became
declaration macros and seven includes had shifted argument ranges.

`sloplint_preproc.txt` and `sloplint_guarded_members.txt` now check
`property_declaration` nodes in guarded interfaces and protocols.
`sloplint_guarded_properties.txt` covers class extensions, mixed enum
and property arms, keyword boundaries, missing semicolons and invalid
property positions. Clang 23.1.7 accepted the active arms with
`-x objective-c -std=gnu23 -fobjc-runtime=macosx-13.0 -fsyntax-only`.

The `DEBUG` property in FirebaseCore's `FIRApp.m` now parses without
errors or missing nodes. A property inside a nested `#ifdef` or an
`#elifdef` arm still needs preprocessing.

These method declaration forms still differ from sloplint f4437817:

- A method declaration with several selector parts under `#ifdef` or
  `#ifndef` in an `@interface` or `@protocol` gives an `ERROR`. Input:
  `#ifdef A` around `- (void)m:(int)a b:(int)c;`. Test:
  `sloplint_guarded_members.txt` "@interface: a multi-part method
  declaration under ifdef still needs preprocessing".
- `- (void)m;` or `+ (int)n;` under `#ifdef`, `#ifndef` or `#else` in an
  `@interface` or `@protocol` parses without error, but as an
  `expression_statement` instead of the `method_declaration` that
  sloplint f4437817 gave. Inputs: `#ifdef A`, `#ifndef A` or
  `#ifdef A` / `#else` around `- (void)m;` or `+ (int)n;`. In an
  `#elifdef` arm the line is an `expression_statement` in all three.
  Test: `sloplint_guarded_members.txt` "Interface methods in ifdef and
  elifdef arms stay expressions" (its `#ifdef` arm). The "@protocol: an
  optional method under ifdef stays an expression" and "@protocol: a
  required method under ifdef stays an expression" cases keep the v3.0.2
  trees; sloplint f4437817 gave an `ERROR` for them, so they are not
  losses.

`#if defined(...)` parses these forms with method declaration
and method definition nodes.

Generated `src/parser.c` sizes: 28,242,603 bytes at the v3.0.2 pin,
96,545,932 at sloplint main (f4437817 and 54acc9ff) and
98,599,850 with guarded properties.

Known over-acceptance: `F(x)` without a semicolon inside `#ifdef A`
in `@implementation X` parses as a statement macro inherited from the
vendored C grammar. Without a macro definition, Clang 23.1.7 with
`-std=gnu23 -DA` rejects it: unknown type `F` and missing semicolon.
The member-guard revert does not change that separate fallback. Other
guarded members that Clang rejects, such as `int v;` or `@class Y;` in
an interface, parse as in v3.0.2. A guarded `- (void)m;` without a body
in an implementation now gives a parse error.

Known differences in directive lines:

- A comment inside a `preproc_call` argument is in the `argument` field,
  as in the vendored C grammar. v3.0.2 keeps it as an unnamed child.
- With blanks after a trailing block comment, a `preproc_call` here
  ends at the newline. In v3.0.2 the result can depend on what follows.
- `#pragma mark /* c */ x` parses, with the argument starting at `x`.
  v3.0.2 rejects the line.
- A hidden missing newline sets `has_error` even when
  `tree-sitter parse` reports a clean tree. Sloplint reports a parse
  error for the file. Clang accepts these examples with `-std=gnu23 -DA`
  and an empty `ok.h` on the include path.
  - `#define M 1 /* c */ ` and `#define F(x) x /* c */ ` (blanks after
    a trailing comment) get a hidden missing newline in v3.0.2, in
    sloplint main and here at top level and in function, method and
    struct bodies. In the unguarded member examples, a following
    method gives the same hidden newline. With `@property int p;` next
    in `@interface` or `@protocol`, all three report a visible `ERROR`
    inside `preproc_def` instead. In an enum body both definitions
    give an `ERROR` in all three.
  - If `@end` follows either unguarded definition, with or without an
    empty line before `@end`, all three give an `ERROR` without a
    missing newline and `tree-sitter parse` exits 1. In a file with
    just that class or protocol and no other member, the root is
    `ERROR`. With a preceding method, or a preceding property in an
    interface or protocol, the `ERROR` inside `preproc_def` runs from
    the macro name through the `@` of `@end`, and the tree has a
    missing `@end`. Adding `int y;` before or after the otherwise
    isolated class or protocol also gives the nested `ERROR` and
    missing `@end`.
  - `#include "ok.h"`, `#include <ok.h>`, `#import "ok.h"` and
    `#import <ok.h>` followed by blanks, or by a block comment and
    blanks, get a hidden missing newline in all three at top level
    and in function and method bodies.
  - In `@interface`, `@protocol` and `@implementation` bodies all four
    unguarded header forms parse as a `preproc_call` without error
    in sloplint main and here. In v3.0.2 they do so with trailing
    blanks alone. With a block comment and blanks, v3.0.2 gives a
    hidden missing newline in the examples with a following method.
    For `#include "ok.h" /* c */ ` before `@property int p;` in an
    `@interface` or `@protocol`, v3.0.2 reports a visible `ERROR`
    instead. If `@end` follows the include, recovery depends on the
    rest of the file. In an isolated `@interface X` the error covers
    the interface. With `int y;` after it, the error spans the include
    through `@end` and the tree has a missing `@end`.
  - With a trailing block comment and blanks, put either definition
    or any of the four header forms alone in an `#ifdef` or `#ifndef`
    arm, or in its `#else` or `#elif defined(A)` arm. At top level
    and in function and method bodies, all six get a hidden missing
    newline in all three grammars. In the three member bodies, the
    same holds for both definitions.
  - In those member guards the four header forms give a `preproc_include`
    with a hidden missing newline in v3.0.2 and here, even with blanks
    alone. Sloplint main gives a `preproc_call` without error. In
    member guards opened by `#if defined(...)` instead, with the
    comment and blanks, all three give a `preproc_call` and only
    v3.0.2 has the hidden missing newline.
  - At top level, `#undef M`, `# 1 "ok.h"`, `#line 1 "ok.h"` and
    `#pragma mark` with a trailing block comment and blanks get a
    hidden missing newline in v3.0.2. Sloplint main and this grammar
    parse each as a `preproc_call` without error.

Known difference in guarded attributes: in a function or method body,
`#ifdef A` or `#if defined(A)` around `__attribute__((unused)) int q;`
gives a `declaration` that contains the `attribute_specifier`, as
sloplint main does and as the unguarded line does. v3.0.2 makes the
`attribute_specifier` and the `declaration` siblings in the guard. At
top level and in an `@implementation` the guarded tree matches v3.0.2.

Of 75 upstream corpus inputs, 73 give byte-identical trees including
ranges. Clang's raw tokens confirm the restored argument positions
for `#undef A` and `#pragma mark`. Two local expectations remain:

- `Top-level macro invocations`: `DEFINE_SOMETHING(...)` is a
  `macro_declaration`, not an expression statement. The raw fixture
  lacks its definition. With a variadic declaration macro, Clang
  emits two variable declarations, not calls.
- `Number literals`: Clang groups `-0.1f` as unary minus applied to a
  floating literal. The complete upstream fixture also contains the
  invalid exponent `0.1E`, so the sign was checked in isolation.

The sweep counts below describe earlier revisions.

## Sweep evidence (AFNetworking + SDWebImage, 343 `.h`/`.m` sources)

Raw-tree verdicts, published vs vendored crate through the same harness:

| Class | Count |
|---|---|
| Published failures | 69 (59 header paths = 39 unique contents incl. 20 `include/` mirrors; 10 `.m`) |
| Vendored failures | 10 (2 headers + 8 `.m`) |
| Fixed, fail to clean | 59 (57 header paths + 2 `.m`: `User.m`, `AFNetworkActivityIndicatorManager.m`) |
| New failures, clean to error | 0 |
| Clean under both, tree changed | 2 files (`SDWebImageCompat.h` + its `include/` mirror: only the four macro-name `(identifier)` nodes became keyword tokens, as designed) |

Upstream corpus: 75 of 75 before and after. New corpus: 20 of 20.
Gap tests (`crates/sloplint-syntax/tests/grammar_gaps/objc.rs`): 23 pass
vendored; 14 of them fail against the published crate, 5 pin already-clean
inputs, 4 pin invalid inputs that stay errors. Full `sloplint-syntax` and
`sloplint-core` suites pass.

## Sweep evidence (second corpus, 2026-11-18)

Recount over the ObjC error-cluster repositories of the 23-language corpus
(`meta/parse-error` findings, vendored grammar vs the previous vendored
revision): AAChartKit 114 to 34, QMUI_iOS 62 to 22, Sparkle 127 to 69,
SDAutoLayout 30 to 10, MJRefresh 26 to 11, JXCategoryView 18 to 7, FLEX 23 to
16, HexFiend 16 to 12, EarlGrey 31 to 26, Darling 240 to 226, Masonry
unchanged. Residual clusters are `SHADER_STRING(...)` raw-GLSL bodies
(GPUImage, 134 files; the macro argument is GLSL, not ObjC) and `#if` arms
splitting binary expressions (Masonry's `MASAttribute` bitmask chain): both
need the real preprocessor and stay errors by design. Upstream corpus plus
`sloplint_*.txt`: 103 of 103.

## Sweep evidence (third corpus, 2026-11-19)

Same recount, class-dump round (`method_selector_no_list` dot selector,
declarator-less ivar declarations, post-declarator macro attributes):
XVim 529 to 212 still-erroring files (317 went fully clean). GPUImage
stays at 134 — all of it is `SHADER_STRING(...)` raw-GLSL argument
bodies, the preprocessor ceiling already documented. Residual XVim
errors are C++ template syntax inside ObjC headers
(`struct vector<T*, allocator<...>> {}`), which a C-family grammar does
not model. Upstream corpus plus `sloplint_*.txt`: 109 of 109.

## Still failing (honest residuals)

Every one needs a real preprocessor: the failing shape expands to different
token streams per configuration, so no fixed grammar accepts exactly the
valid inputs.

- `AFURLSessionManager.h:384,423`: the only failing header. Trailing
  `AF_API_AVAILABLE(ios(10), macosx(10.12), watchos(3), tvos(10))` and
  `AF_API_UNAVAILABLE(macos)` on method declarations. These are AFNetworking
  project macros, `#define`d in the same repo to `API_AVAILABLE(...)` /
  `API_UNAVAILABLE(...)` or to nothing. Accepting two third-party project
  names as grammar keywords would not generalize (next project brings its own
  prefix); Apple-platform names are in, project names are out. Everything else
  in the file parses.
- `SDInternalMacros.h:129`: `MISSING #endif`. `#if defined(__cplusplus)` /
  `extern "C" {` / `#endif` ... `#if defined(__cplusplus)` / `}` / `#endif`:
  the linkage braces balance only after preprocessing.
- `.m` files, same verdict under both grammars (positions may shift with
  recovery, all fail before and after):
  - `AFNetworkReachabilityManager.m`: `#if`/`#endif` splitting an
    `if`/`else if`/`else` chain inside a function.
  - `AFURLSessionManager.m`: cascades from the `AF_API_*` macros above.
  - `SDAnimatedImageView.m`: method declarators split across `#if`/`#else`
    (`- (void)viewDidMoveToSuperview` vs `- (void)didMoveToSuperview`) with a
    shared body after `#endif`.
  - `SDGraphicsImageRenderer.m`: `#if`/`#endif` splitting `{`/`}` inside
    method bodies.
  - `SDImageCoderHelper.m`: `SD_SEL_SPI(deviceInfoForKey:)`: a function-like
    macro invoked with trailing-colon selector syntax.
  - `SDImageIOAnimatedCoder.m`, `UIView+WebCache.m`, `SDUtilsTests.m`:
    same-position failures under both grammars, not in the header lane scope;
    left for a `.m` follow-up, if ever.
- **`#` lines with no directive name** — `preproc_null` (same shape as the
  C grammar's: whole-line banner token + `'#'` + immediate-newline arm)
  joins `_top_level_item`, `_block_item`, `interface_declaration`,
  `implementation_definition` and `_field_declaration_list_item`. Covers
  the null directive and the `# comment` banner idiom that BSD-derived
  sources use; see the C grammar's SLOPLINT.md for why it is a dedicated
  token/rule rather than an optional directive name or a `prec` token.
- **`extern "C"` braces split across preproc guards** — `guarded_linkage`
  (ported from the C grammar; the stock C base lacks it) joins
  `_top_level_item` and `_block_item`, covering the shared ObjC/C++ header
  idiom `#ifdef __cplusplus` / `extern "C" {` / `#endif` … `#ifdef` / `}` /
  `#endif`. Two new conflicts mirror the C grammar's: `_linkage_guard` vs
  `preproc_if`, and `_preproc_macro_name` vs `_linkage_guard` (this
  grammar's ifdef head uses `_preproc_macro_name`, not a bare identifier).
- **`_Atomic (type)` as a type specifier** — `macro_type_specifier` gains
  an `alias('_Atomic', $.identifier)` name arm (the C grammar's fix; the
  stock C base's `name` is a plain identifier), so `_Atomic (BOOL)*` works
  in ivars, method parameters, properties and casts. The dedicated
  `atomic_declaration` rule was removed — it only covered the
  `_Atomic (T) name;` ivar shape, not the pointer and parameter forms, and
  `struct_declaration` + `macro_type_specifier` now parse all of them
  uniformly.
- **Operator tokens as preproc call arguments** — `preproc_argument_list`
  gains the same comparison-operator item arm as the C grammar
  (`BOOST_WORKAROUND(BOOST_MSVC, < 1300)`, `CHECK(x, ==, y)`).
- **Bare top-level macro calls** — `_macro_declaration_top` +
  `macro_argument_list` (ported from the C grammar; the stock C base lacks
  them) join `_top_level_item` via `prec.dynamic(-2)`, covering
  declaration-expanding macros like `DEBUG_OPTION_DECLARE_GROUP (name)`
  and `DEBUG_OPTION_DECLARE_SWITCH_D (name)`. Unlike C, `NAME(args);`
  also resolves as `macro_declaration` (the macro read absorbs the `;`):
  header lines of that shape are practically always generator macros, so
  the macro fact is the more truthful record. `concatenated_string` is
  overridden without the inherited `call_expression call_expression`
  first pair — adjacent `NAME(args)` lines otherwise merged into one
  fake concat at `prec.dynamic(2)`, outranking the macro read and
  emitting phantom calls. New conflicts mirror the C grammar's
  `_macro_declaration_top` set plus `macro_argument_list` vs
  `type_specifier`/`type_qualifier`/`sized_type_specifier`/
  `generic_specifier`/`macro_type_specifier` and `expression` vs
  `concatenated_string`; the inherited `type_specifier` ×
  `_top_level_expression_statement` pair is now filtered out (made
  redundant by the three-way that includes `_macro_declaration_top`).
- **`number_literal` drops its leading sign** — same fix as the C grammar
  (see `vendor/tree-sitter-c/SLOPLINT.md`): the inherited
  `macro_argument_list` free-atom stream makes `number_literal` valid
  after an operand, so `f(1)-1`, `f(1) -1` and `s + sdslen(s) - 1` lexed
  the signed literal and left binary `-`/`+` with no operator — a
  whole-file ERROR. Signed operands still parse through
  `unary_expression` (`f(-1)`, `x - 1`); exponent tails keep their own
  `optional(/[-\+]/)`. The C corpus `Number literals` case now expects
  `-0.1f` as `unary_expression(number_literal)`.
- **`macro_argument_list` accepts `'__kindof'`, `'@selector'` and
  `block_literal`** — macro invocations like QMUI's
  `ExtendImplementationOfNonVoidMethodWithoutArguments([C class],
  @selector(init), __kindof C *, ^__kindof C *(C *s, __kindof C *r) {
  ... })` carry `__kindof`/`@selector` keywords and a
  `^type(params){body}` block literal as plain arguments; `';'` joined
  the token set for the bodies that ride the raw stream. Without them
  the `NAME(...)` read fell back to `call_expression`, whose
  expression-only `argument_list` dies on the type tokens
  (`__kindof C *`). The `@selector`/`__kindof`/`block_literal` keeps
  the parse inside `macro_argument_list` so the statement is a
  `macro_declaration`; the block still builds a real `block_literal`
  node. New conflict: `macro_argument_list` vs `block_literal` (a `^`
  token vs block start). Note: injecting the `preproc_*` directive
  rules into `enumerator_list` (X-macro enum bodies, whisper.cpp /
  CocoaAsyncSocket) was tried and reverted — it inflates the generated
  `parser.c` past GitHub's 100 MB file cap; those enum-directive
  clusters stay a known residual.
