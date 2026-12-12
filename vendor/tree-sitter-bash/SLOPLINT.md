# tree-sitter-bash, vendored for sloplint

Updated: 2026-12-13.

## Origin

- Upstream repository: https://github.com/tree-sitter/tree-sitter-bash
- Upstream tag: v0.25.1, commit `a06c2e4415e9bc0346c6b86d401879ffb44058f7`
- Published crate: tree-sitter-bash 0.25.1 (crates.io).
- `sloplint-grammar.patch` is the diff of `grammar.js` and `src/scanner.c` against the
  upstream tag. It applies with `git apply` in a clone of tag v0.25.1.

## Why

sloplint reports parse errors and can recover only some facts. The retained changes
cover Bash constructs that the published grammar rejected. The regression corpus
also checks that the parser preserves commands and rejects invalid case patterns.

## Regenerating src/

- Tool: tree-sitter-cli 0.27.1, JavaScript runtime node v26.15.0 (the default).
- Command, run in this directory: `tree-sitter generate`
- It rewrites `src/parser.c`, `src/grammar.json`, `src/node-types.json` and
  `src/tree_sitter/*.h`. `src/scanner.c` is edited by hand and is not generated.
- Generation reports no conflicts beyond the existing supertype notes. The named kinds and
  fields that the sloplint Bash adapter reads are the same in `src/node-types.json` as in
  the published crate. Two hidden supertype entries differ: `_statement` and
  `_primary_expression` are not listed, because the 0.27.1 CLI expands supertypes. One
  anonymous token, `<>`, is added by the redirect change. Neither difference is a named
  kind or a field.
- Run `tree-sitter test` in an upstream clone with the patch applied and the
  `test/corpus/sloplint_*.txt` files copied in. Upstream does not ship them.

## Changes to grammar.js

- Read-write redirect: `file_redirect` accepts the `<>` operator (`exec 0<> file`,
  `echo a<>b`).
- Case patterns: `_extglob_blob` accepts one quoted chunk, including a single-quoted
  `raw_string`. The scanner handles the quote boundary as described below.
- `for x do` without an in-list: `for_statement` accepts `do` directly after the variable.
  With an in-list, the terminator before `do` is still required.
- Heredoc operator at the end of the opener line: `cat <<EOF &&` and `cat <<EOF ||` take
  their right side after the heredoc body, as the next statement. The right side is not a
  child of the heredoc. A right side on the same line still parses as before. The
  operator form is an alternative to the same-line right side, not an addition to it.

## Changes to src/scanner.c

- Closing paren in a parameter alternate: inside `${...}`, a `)` after an expansion
  starts a concatenated word. `CLOSING_BRACE` is valid only while the expansion can end.
- Extglob pattern: an opening single quote ends the pattern token, as a double quote
  already did. An escaped single quote is consumed as an ordinary pattern character.
- Deserializer hardening (D1-D3): the scanner validates every length before
  its read (`length < 4` entry guard, per-heredoc `length - size` plus
  `delimiter_size` bounds) and resets instead of asserting on malformed
  input; well-formed round-trips are unchanged.

No backtick change. An earlier version of this patch changed how a backtick starts a
concatenated substitution. It was removed because it changed the tree of valid input.

## Withdrawn upstream changes

The following pull requests were withdrawn from tree-sitter-bash. The vendor
patch now uses the v0.25.1 behavior for these constructs:

- #373: A here-string after a redirect could attach heredoc text to the command.
- #375: Preferring an assignment with redirects could drop the command name in
  `A=1 <<<a cmd` and `A=1 <<<a >f cmd`.
- #377: Permitting a simple expansion after `16#` consumed the next line as digits.
- #379: Repeating quoted chunks accepted separate words in a case pattern. The
  independent single-quote change still applies to one chunk.
- #380: Stopping a plain regex at a newline broke escaped newlines after `==`.

The heredoc and bare `16#` examples in `sloplint_regressions.txt` are valid Bash.
The pinned grammar reports errors on both. The corpus records those recovery
trees instead of accepting clean trees that misrepresent the input.

## Constructs verified fixed

Each was a parse error with the published crate and is valid for `bash -n`.

- `exec 0<> "${o}/fake-stdin"`, `exec 3<>file`, `exec 8<>V.input`, `echo a<>b`
- `for arg do` with no in-list, including inside an `if` branch (git `emacsclient.sh`
  under oh-my-zsh, and `ZeroMQ` `android_build_helper.sh`)
- `"$1${2:+ (from $2)}"` (git `t/lib-pack.sh`) and `"$PUSH_REMOTE${push_repo:+ ($push_repo)}"`
  (ktor `switch-base-branch.sh`)
- `case x in ?*' '?*)` (git `git-merge-octopus.sh`, `git-merge-resolve.sh`)
- `cat >f <<\EOF &&` and `cat >f <<\EOF ||` with the right side after the body (git
  `contrib/vscode/init.sh` and `t/t9500-gitweb-standalone-no-errors.sh`)

## Known gaps restored by the withdrawals

The published grammar and this version both report errors on a here-string
after a file redirect, a lone assignment with a redirect, `16#$h`, several
quoted chunks in one case pattern, and a bare `==` followed by a closer on a
later line. The original inputs remain in the corpus with the published trees.

Without #375, sloplint can no longer see the binding of a lone assignment
with a trailing redirect in the function in `sloplint_regressions.txt`.
The parser takes the closing brace as a command name and reports a missing
brace. Keeping #375 would break valid commands after here-strings. A redirect
on the enclosing group, as in `{ Y+=" b"; } 2>/dev/null`, preserves the write.

## Constructs known still failing

1. Two backtick substitutions in one file, the second opening across a newline (rocksdb
   `coverage_test.sh`, 2 files). Example: `G=\`a\`` newline `L=\`` newline `  b\``. The
   closing backtick of the first substitution and the opening backtick of the second have
   the same neighbouring characters, and the scanner sees the same valid-symbol set at
   both. Backticks inside the grammar are internal literals, so the scanner never sees the
   pairing. A fix needs the parity of the backticks, and the scanner does not track it.
   Tried and not kept: a guard on the character after the backtick (changed valid trees);
   gating on `OPENING_PAREN` (no effect); an optional `_concat` before the closing backtick
   (still failed); a backtick external token with a depth counter (18 of 27 calibration
   inputs changed).
2. `$((time -p "$@" >/dev/null) 2>&1)` (four golang.org/x/exp `shootout/timing.sh` files).
   Bash reads `$((` as arithmetic first and falls back to a command substitution. One
   attempt added a `$((` alternative. It regressed `echo $(( (a+b) * 2 ))` and was
   reverted.
3. A heredoc body whose first line starts with a backslash escape and contains `<`, `>`
   or `|` (dune `test/blackbox-tests/setup-script.sh`). Minimal repro:
   `cat > source <<'XX'`, `\_o< COIN`, `XX`. Mechanism: newlines are extras, so after the
   opener the body line is read as argument words on the same statement, and the `<` then
   fails. `\_o COIN` parses only because it is read as arguments. Not fixed: the fix changes
   how heredoc arguments may cross a newline.
4. A nested subshell opened with `((` (dune `bench/run-synthetic-dune-watch.sh`). Minimal
   repro: `((${p} build) || (echo x)) &`. `( (x) || (y) )` with a space parses. Cause: the
   lexer commits `((` to arithmetic before the group is known to be arithmetic. Not fixed.
5. `f() { :; } >f <<<x` (a function body followed by two redirects). Valid Bash. Still an
   error. A function with one redirect parses.
6. `exec 0> f` and `exec 0<> f`: the leading `0` is lexed as a command argument (`number`),
   not as a `file_descriptor`. The published grammar does the same for `0>`. `exec 3<> f`
   gives a `file_descriptor`.
7. A lone assignment with a redirect followed by a command on the next line
   (`Y=a >f` newline `other`) parses as one `command` whose name is on the next line. The
   published grammar gives the same tree. No parse error.

Inputs accepted that `bash -n` rejects. These are permissive, not clean-to-error changes:

- `cat >f <<\EOF &&` with nothing after the terminator. The right side is a following
  statement, and the grammar cannot require one.
- `?*' ' *)` (a quoted space followed by a space before the closing paren). The published
  grammar already accepts the double-quoted form, `?*" " *)`, and the single-quoted form
  now follows the same rule.

Inputs that are not Bash and are skipped, not analysed:

- Bats test files: `test/bats.bats` and `test/fixtures/bats/whitespace_no_shellcheck.bats`.
  `bash -n` rejects them (`@test "name" {` followed by `}` is bats syntax).
- Build templates: `git-filter-branch.sh` (`@SHELL_PATH@`) and `git-sh-setup.sh`
  (`@DIFF@`, line 283). These are substituted at build time.
- Zsh-dialect files in oh-my-zsh (`${(M)...}`, `${0:a:h}`, `#!/usr/bin/env zsh`).
- Invalid input for both grammars: `fbcode_config.sh` (`bash -n`: unexpected end of file).

## Corpus results

- All 100 upstream cases pass before and after the patch. All 100 parse
  without errors and have byte-identical trees, including fields and ranges.
- All 45 local cases pass, for 145 total. Nine previous cases now check the
  published recovery trees. All seven cases in `sloplint_regressions.txt` pass
  on v0.25.1 and fail on sloplint commit `f4437817`.

## Size

`src/parser.c`: 10,057,607 bytes (published: 9,912,254).
States: 7655 (published: 7571).
