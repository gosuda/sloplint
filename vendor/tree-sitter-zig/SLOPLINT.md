# tree-sitter-zig (vendored by sloplint)

## Origin

- Published crate: `tree-sitter-zig` 1.1.2 (crates.io). Name and version are unchanged.
- Upstream: https://github.com/tree-sitter-grammars/tree-sitter-zig. Base moved
  from tag `v1.1.2` (b670c8df) to master `6479aa13f32f701c383083d8b28360ebd682fb7d`
  (2025-09-10), which adds the `arguments` node to `call_expression` that
  `crates/sloplint-syntax/src/lang/zig` already reads. No release since
  v1.1.2; master is the newest upstream tree.
- Upstream fix: PR #43 ("feat: bitpack", open since 2026-11-11, head
  5ce23f05bd852efcc00a352db1314e6263d8125f). Its grammar commit
  a940925bbc91089ea8857e37d37657c1f07807ac (Robbie Lyman, 2026-11-10) is
  applied verbatim (the four `bitpack` declaration lines); its queries
  commit 5ce23f05 (same author, adds the `bitpack` keyword, drops two
  duplicated operators) updates `queries/highlights.scm`. Both cherry-picked
  with upstream authorship in a scratch clone.
- License: MIT (`LICENSE` is the upstream master file, fetched verbatim).
- Not shipped upstream: `test/corpus` is absent at master too, so the only
  corpus that runs here is `test/corpus/sloplint_*.txt`.
- Files kept from the upstream tree: `Cargo.toml` (normalized by cargo),
  `README.md`, `bindings/rust/`, `grammar.js` (patched), `queries/`,
  `src/` (regenerated), `tree-sitter.json`, `LICENSE`.
- `Cargo.toml` has one addition: an empty `[workspace]` table after `[lib]`. Without it `cargo fmt --all` reports the vendored package as belonging to the parent workspace and fails. No other manifest change.
- Files dropped: `Cargo.toml.orig`, `.cargo_vcs_info.json`, `.cargo-ok`.

## Why

The published grammar reports a parse error on valid Zig. sloplint skips a whole file on any error node, so each error hides the whole file. Against the Zig stdlib corpora in `.outline/corpora` the published grammar errors on 39 of 1203 files: 37 in `zig` (master) and 2 in `zig-0.14-lib`.

## Regeneration

`src/` is regenerated with tree-sitter-cli 0.27.1 (`tree-sitter generate` in
this directory). `LANGUAGE_VERSION` is 15 at master and stays 15.
`node-types.json` marks the `comment` kind `"extra": true`.

Regenerating the unpatched grammar also changes the tree of 5 files that parse clean under the published crate. The change is in how `N..(expr)` is parsed inside a `for` header. The published parse reads `(expr)` as call arguments on a range (`call_expression` with a `range_expression` callee). The regenerated parse reads `(expr)` as the range's right operand. Example: `for (0..(a.len - 1) / Scan.size)` in `zig-0.14-lib/std/mem.zig:780`. Neither parse matches Zig's precedence, where the range covers the whole division. The files:

- `zig/lib/std/crypto/ff.zig`
- `zig/lib/std/hash/xxhash.zig`
- `zig-0.14-lib/std/crypto/ff.zig`
- `zig-0.14-lib/std/hash/xxhash.zig`
- `zig-0.14-lib/std/mem.zig`

The paragraph above was measured on the v1.1.2 base. After the base move to
master, every call expression gains the upstream `arguments` wrapper node by
design, so tree-identity with the old base no longer holds anywhere a call
appears; the 1203-file corpora are not present in this checkout, so the
error-count sweep was not re-run. What is proved instead: the 8 sloplint
corpus cases and the 14 `grammar_gaps/zig.rs` tests pass on the new tree,
and the adapter (which reads `arguments`) is aligned with it.

## Changes (`grammar.js`, see `sloplint-grammar.patch`)

The patch is the diff against upstream master `6479aa1`. Item 4 below is
upstream PR #43 (commit a940925), kept verbatim; the rest is the retained
self-patch. One more upstream change arrives with the base move and is not
in the patch: `call_expression` on master wraps call args in
`field('arguments', $.arguments)` (commit 6479aa1), which is the node the
adapter reads; the `sloplint_bitpack_identifier.txt` expectation was updated
for it.

1. **Z-C, error sets as container fields.** Both the bare field in `struct { error{foo} }` and the named field in `struct { x: error{bar}, y: u8 }` accept `error_set_declaration`. Zig 0.14.1 accepts both. The named field previously recovered with a missing `..` after the error set.
2. **Z-A, struct-literal asm clobbers.** `asm_clobbers` accepts `.{ .name = expr, ... }` as well as a string list, so `: .{ .memory = true }` parses. Only `.name = expr` items are accepted; `:: .{ foo }` still errors.
3. **Z-B, `async` and `await` as identifiers.** `identifier` accepts the bare tokens `'async'` and `'await'`. Two conflicts are declared: `[$.async_expression, $.identifier]` and `[$.await_expression, $.identifier]`. The bare tokens keep the identifier node flat; an aliased form nested an extra `identifier` node and changed trees of valid code.
4. **Z-D, `bitpack` container declarations (upstream PR #43).** `struct`, `union`, `enum`, and `opaque` declarations accept `'bitpack'` where they already accepted `'packed'`. Zig 0.18 renamed `packed` to `bitpack`; during the migration both spellings appear in real code (e.g. arocc `bitpack struct(u32)`), so the grammar accepts both. `identifier` also accepts the bare `'bitpack'` token (retained hunk, not in PR #43), so `bitpack` stays usable as a plain name in code written for older zig releases (same over-acceptance as Z-B).
5. **Z-E, empty containers.** `struct`, `opaque`, `enum`, and `union` allow zero members between the required braces. For example, Ghostty uses `struct {}` for its browser app, the Zig standard library uses `*opaque {}` for FSEvents handles, and ZLS tests `[3:.{}]bitpack struct {}`. Requiring a member created a synthetic `container_field` with a hidden missing identifier. The raw root reported an error even when `tree-sitter parse -q` reported success, so sloplint flagged the end of the file. `sloplint_empty_containers.txt` checks that no field is invented.
6. **Z-F, negation and inferred error unions.** Only a function return type can omit the error set before `!`. Both `fn f() !bool` and `fn g() E!bool` retain the `error_union_type` node. Member access and calls bind inside the `ok` field of both forms. Otherwise a private method such as Ghostty's `fn cursorPosToPixels(...) !apprt.CursorPos` can end its signature at `!apprt` and parse the body as an initializer on `.CursorPos`. In expressions, `!f(y)` negates the call result and leaves `f` as the callee.
7. **Z-G, conditional element types.** Pointers, slices and arrays take `if_type_expression` as an element type. Ghostty's `src/Command.zig` declares `status: *if (builtin.link_libc) c_int else u32,`. Previously the pointer contained a range with a missing `..` before the comma. `sloplint_conditional_types.txt` checks the parameter boundary and rejects an `else` without a type.
8. **Z-H, literal spellings as labels.** Zig tokenizes `true`, `false`, `null` and `undefined` as identifiers. In a block label, give them the same `identifier` node as the reference in `break :true`. Ghostty's `src/Surface.zig` uses `.true => true: { ... }`. `sloplint_literal_labels.txt` keeps ordinary booleans as values and rejects `true: false` as a labeled expression.
9. **Z-I, labeled slice endpoints.** In `a[0..blk: { break :blk n; } :0]`, the first colon belongs to the block label. The second introduces the sentinel. A labeled switch follows the same rule. In `a[0..n :0]`, the only colon introduces the sentinel.

Controls that already parsed and still parse: `(-> T)` asm outputs, `[_]` output names, multiline `\\` templates with string clobbers.

## Results

| Corpus | Files | Published errors | Patched errors | Clean to error |
|---|---|---|---|---|
| `zig` (master stdlib) | 555 | 37 | 0 | 0 |
| `zig-0.14-lib` | 648 | 2 | 0 | 0 |
| total | 1203 | 39 | 0 | 0 |

Per-class, by error site in the published parse:

- Z-A, struct-literal clobbers: 30 files. The clobber-only edit alone clears 27 of them. `sha2.zig`, `mem.zig` and `Io/Kqueue.zig` need more than that edit. `Kqueue.zig` also uses `async`/`await` identifiers (Z-B). I did not isolate why `sha2.zig` and `mem.zig` need the full patch.
- Z-B, `async`/`await` identifiers: 6 files. `builtin.zig`, `Io.zig`, `Io/IoUring.zig`, `Io/Threaded.zig`, `zig/llvm/Builder.zig`, and `Io/Kqueue.zig` (also counted under Z-A).
- Z-C, bare error set field: 4 files. `zon/parse.zig` and `zon/Serializer.zig` (master), `zon/parse.zig` and `zon/stringify.zig` (0.14-lib).

Zig 0.14.1 `ast-check` exit 0 on the two `zig-0.14-lib` zon files that the Z-C fix clears (`std/zon/parse.zig`, `std/zon/stringify.zig`), so that fix is version-matched.

Before Z-E, corpus cases: `test/corpus/sloplint_*.txt`, 8 cases, all passing (`tree-sitter test`). Regression tests: `crates/sloplint-syntax/tests/grammar_gaps/zig.rs`, 14 tests. Against the vendored grammar all 14 pass. Against the published crate the 8 gap tests fail and the 6 control and invalid-input tests pass, which is the intended fail proof. (The table above was measured on the v1.1.2 base and is kept as history; the base move to master was not re-swept over the 1203 files.)

## Validator evidence (zig 0.14.1 `ast-check`)

| Input | zig 0.14.1 | Grammar |
|---|---|---|
| `struct { error{foo} }` | accepts | accepts (Z-C) |
| `struct { x: error{bar}, y: u8 }` | accepts | accepts (Z-C) |
| `.async = async`, `async,` enum tag, `async: *const fn` | rejects | accepts (Z-B, over-acceptance) |
| `.await = await` | rejects | accepts (Z-B, over-acceptance) |
| `::: .{ .memory = true }` | rejects | accepts (Z-A, over-acceptance) |
| `:: .{ foo }` | rejects | rejects |
| `const v = await x;` in a plain fn | rejects | accepts (also accepted by the published grammar) |
| `1e1f`, `1e1x`, `0b102`, `0o8`, `1__0`, `1.0e` | rejects | rejects |
| `1e1`, `1.5e3` | accepts | accepts |
| asm `(-> u64)` output, `[_]` output, multiline template with string clobber | accepts | accepts |

## Validator evidence (Z-G and Z-H)

Zig 0.17.1 `ast-check` accepts both Ghostty files at revision `74241405fe457d6a569a110cffe9d75a1c9a53b7` and the three positive examples in the two new corpus files. It rejects both malformed examples. The grammar before Z-G and Z-H fails all three positive examples. With these changes `tree-sitter test` passes all 20 cases.

## Over-acceptance (documented, accepted on purpose)

Zig master accepts the forms that Zig 0.14.1 rejects, and sloplint parses master in practice, so the following are accepted:

- Z-A: any `.name = expr` list as asm clobbers, which 0.14.1 rejects.
- Z-B: `async` and `await` as identifiers, which 0.14.1 rejects because they are keywords there.
- `await expr`: accepted by both the published and the patched grammar, and rejected by 0.14.1.

## Custom queries

The base move wraps call arguments in an `arguments` node:
`(call_expression function: (identifier) arguments: (arguments ...))`.
A custom rule written against the old shape,
`(call_expression function: (identifier) @callee (string) @match)`,
still compiles but matches nothing; write the argument under
`arguments:` instead:
`(call_expression function: (identifier) @callee arguments: (arguments (string) @match))`.
`custom_call_query_uses_the_arguments_wrapper` pins both shapes.

## Residuals (not fixed)

- Upstream corpus not run; see Origin.
- The 5 shape changes listed under Regeneration.

## Reproduce

- Build the tests: `cargo test -p sloplint-syntax --test integration grammar_gaps::zig`. The module `crates/sloplint-syntax/tests/grammar_gaps.rs` links `grammar_gaps/zig.rs` into the shared integration executable.
- Corpus: `TREE_SITTER_LIBDIR=<fresh dir> tree-sitter test` inside `vendor/tree-sitter-zig`. Use a fresh `TREE_SITTER_LIBDIR`; the CLI caches compiled grammars per language name.
- Regenerate: `tree-sitter generate` inside `vendor/tree-sitter-zig`.
