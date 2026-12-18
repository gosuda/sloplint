# tree-sitter-bash, vendored for sloplint

Updated: 2026-12-14.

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
- Command, run in this directory: `tree-sitter generate --abi 15`
- It rewrites `src/parser.c`, `src/grammar.json`, `src/node-types.json` and
  `src/tree_sitter/*.h`. `src/scanner.c` is edited by hand and is not generated.
- Generation reports no conflicts beyond the existing supertype notes. The named kinds and
  fields that the sloplint Bash adapter reads are the same in `src/node-types.json` as in
  the published crate. Two hidden supertype entries differ: `_statement` and
  `_primary_expression` are not listed, because the 0.27.1 CLI expands supertypes. One
  anonymous token, `<>`, is added by the redirect change. `redirected_statement` also lists
  `variable_assignment` as a child without a field, for an assignment that follows a
  redirect in a statement with no command name. None of these differences is a new named
  kind or field.
- Run `tree-sitter test` in an upstream clone with the patch applied and the
  `test/corpus/sloplint_*.txt` files copied in. Upstream does not ship them.

## Changes to grammar.js

- After `$(` or `(`, a second opening parenthesis starts arithmetic only when its
  matching close is followed by another close. The scanner looks past quoted and
  escaped parentheses. Otherwise the ordinary subshell grammar keeps the commands,
  pipes, and redirects. Empty arithmetic and a continued closing pair are allowed.
- Read-write redirect: `file_redirect` accepts the `<>` operator (`exec 0<> file`,
  `echo a<>b`).
- An unescaped newline ends the preceding command even when the next
  command starts with a backslash. A backslash before the newline still
  continues the current command.
- A backslash-newline inside a word joins the next word character.
  An escaped space or tab can start or continue a word. A heredoc body
  that starts with an escaped word keeps its redirection and pipe
  characters as text.
- A redirect list that starts with a file redirect can include here-strings, as in
  `cat > "$definition" <<<"echo python-build"` (pyenv
  `plugins/python-build/test/hooks.bats`). The first redirect of a plain `cat <<<x`
  stays on the command.
- Case patterns: `_extglob_blob` accepts one quoted chunk, including a single-quoted
  `raw_string`. The scanner handles the quote boundary as described below.
- `for x do` without an in-list: `for_statement` accepts `do` directly after the variable.
  With an in-list, the terminator before `do` is still required.
- Adjacent `$name` in arithmetic: a `$` with no whitespace before it continues the
  operand. `10#$h` and `16#$h` are a `number` with a `simple_expansion` child, as
  `16#${h}` already was, and `${p}$1` or `$a$b` inside `$((...))` or `((...))` is one
  `concatenation` operand. Bash expands these as text before it evaluates the
  arithmetic. Whitespace still separates operands: `16# $h` and `${p} $1` keep
  their errors, and `echo 16#` followed by `$cmd` on the next line keeps the command.
- On a heredoc opener line, `;` and `&` separate commands even without
  spaces. Quoted or escaped separators stay in the delimiter. A trailing
  `&&`, `||`, `|` or `|&` requires a command after the last body. That
  command belongs to the statement list, not the heredoc. End of file,
  `}` or `;;` cannot supply the missing command.
- Each file redirect after a heredoc opener takes only its own destination.
  In `cat <<E $left >$out $right && echo $own`, the adapter keeps `$left`
  and `$right` on `cat` in source order and `$own` on `echo`. The same
  boundary keeps pipeline arguments on the receiving command.
- Assignments and redirects without a command name: `Y=a >f`, `Y=a <<<x`,
  `Y="a" && Y+=" b" 2>/dev/null`, `>f A=1` and `A=1 >f B=2` are each a
  `redirected_statement`. A leading assignment is its `body`, later assignments are
  unnamed children. `command` reads its prefix with the same structure, so the parser
  decides only at the end of the line: a newline ends the statement, and a word on the
  same line, as in `A=1 <<<a cmd`, is the command name.
- Negation preserves compound commands, including functions, loops and case
  statements. Brace groups require a body. A single-bracket command can take
  adjacent words, while `[[ ... ]]` distinguishes a lone `-` from an operator
  and rejects chained comparisons.

## Changes to src/scanner.c

- The scanner recognizes `<<`, `<<-` and `<<<` only when a word can follow
  on the same logical line. A backslash-newline continues that line. A
  quoted empty delimiter is a word; a comment or newline cannot supply one.
- The scanner reads queued bodies in opener order, even across commands
  as in `cat <<'A' & cat <<B`. Each delimiter keeps its own quoting and
  `<<-` tab handling. A heredoc inside `$(...)` in the body finishes before
  the scanner resumes the outer body and its pending siblings.
- After quote removal, the scanner compares full Unicode code points
  without normalization. The terminator must match the whole line.
  `EOF <<<x` is body text, and `EOF$(make)` still expands `$(make)` in
  an unquoted body.
- Closing paren and literal characters in a parameter default or alternate: inside
  `${...}`, after a word element or a nested expansion, a `)`, `<`, `>` or `\` starts
  a concatenated word. `CLOSING_BRACE` is valid only while the expansion can end. The
  `<`, `>` and `\` cases are off after a subscript or a `${!...}` operand, where the
  `#`, `!` and `=` operators are valid.
- Literal angle text in a parameter default or alternate: the scanner reads a `<` or
  `>` and the literal text after it, up to the next `}`, `$`, quote, backtick,
  backslash, `<` or `>`, as one expansion word. `<(` and `>(` still start a process
  substitution, and literal text that reaches the end of the file is rejected.
- Extglob pattern: an opening single quote ends the pattern token, as a double quote
  already did. An escaped single quote is consumed as an ordinary pattern character.
- Deserializer hardening (D1-D3): the scanner validates every length before
  its read (`length < 4` entry guard, per-heredoc `length - size` plus
  `delimiter_size` bounds) and resets instead of asserting on malformed
  input; well-formed round-trips are unchanged.
- The scanner tracks whether it is inside a backtick substitution. Only
  the last pending heredoc in a backtick substitution can end immediately
  before its closing backtick. In an ordinary heredoc the same text is
  part of the body. Text on either side of an adjacent substitution
  belongs to the same shell word.
  Empty substitutions are valid. The two quote flags share a byte so
  storing the backtick state does not reduce the space for delimiters.
  In a legacy command substitution, a final literal dollar sign leaves the closing backtick intact. Each repeated backtick assignment containing a pipeline keeps its own command boundary, including a following command.
- A digit can touch a command substitution inside arithmetic expansion. The command still contributes a call. A space between the operands requires an operator.
- A file redirect requires a word on the same logical line. A leading
  zero can be a descriptor, and functions can carry several redirects.
  The special parameters `!` and `#` accept a default word without
  changing indirect name or length expansions.
- The scanner distinguishes unary predicates such as `-n` from binary
  predicates such as `-eq`. Both keep the `test_operator` node. At the start
  of `[[ -eq ]]`, the spelling is a word. A continued `]]` at column zero
  closes a conditional only where the parser accepts a closing token. A
  literal `$` can end a word or stand alone in a conditional. Declaration
  options such as `-A` stay separate from the next assignment.

## Withdrawn upstream changes

The following pull requests were withdrawn from tree-sitter-bash. Except for the
new redirect handling described above, the vendor patch retains v0.25.1 behavior
for these constructs:

- #373: A here-string after a redirect could attach heredoc text to the command.
- #375: Preferring an assignment with redirects could drop the command name in
  `A=1 <<<a cmd` and `A=1 <<<a >f cmd`.
- #377: Permitting a simple expansion after `16#` consumed the next line as digits.
  The adjacent-`$name` change above accepts `16#$h` without whitespace only.
- #379: Repeating quoted chunks accepted separate words in a case pattern. The
  independent single-quote change still applies to one chunk.
- #380: Stopping a plain regex at a newline broke escaped newlines after `==`.

The heredoc and bare `16#` examples in `sloplint_regressions.txt` are valid Bash.
The pinned grammar reports errors on both. The heredoc now parses with a single
command and no here-string. The corpus still records the recovery tree for the
bare `16#` example.

## Constructs verified fixed

Each was a parse error with the published crate and is valid for `bash -n`.

- `exec 0<> "${o}/fake-stdin"`, `exec 3<>file`, `exec 8<>V.input`, `echo a<>b`
- `for arg do` with no in-list, including inside an `if` branch (git `emacsclient.sh`
  under oh-my-zsh, and `ZeroMQ` `android_build_helper.sh`)
- `"$1${2:+ (from $2)}"` (git `t/lib-pack.sh`) and `"$PUSH_REMOTE${push_repo:+ ($push_repo)}"`
  (ktor `switch-base-branch.sh`)
- `case x in ?*' '?*)` (git `git-merge-octopus.sh`, `git-merge-resolve.sh`)
- `${X:-${WINDOWS_K8S_DIR}\cri-auth-config.yaml}` and
  `${EVICTION_HARD:-memory.available<250Mi,nodefs.available<10%,nodefs.inodesFree<5%}`,
  quoted and unquoted (Kubernetes `cluster/gce/config-common.sh`, `config-default.sh`
  and `config-test.sh`). `${x:-a<(echo hi)}` keeps its process substitution.
- `cat >f <<\EOF &&` and `cat >f <<\EOF ||` with the right side after the body (git
  `contrib/vscode/init.sh` and `t/t9500-gitweb-standalone-no-errors.sh`)
- `Y=a >f`, `Y=a <<<x`, `Y=a 2>f 3>g`, `>f A=1`, `A=1 >f B=2`, and
  `f() { Y="a" && Y+=" b" 2>/dev/null; }`. Each assignment is a write, and
  `Y=a >f` newline `other` keeps `other` as a separate command.
- `if ((10#$HORA >= 12))` (oh-my-bash `themes/minimal-gh/minimal-gh.theme.sh`) and
  `$(( $hash ^ ${OCT_PREFIX}$1 ))` (shellspec `lib/libexec/list.sh`)
- `$((time -p "$@" >/dev/null) 2>&1)` (four golang.org/x/exp
  `shootout/timing.sh` files) and the nested subshell
  `((${p} build) || (echo x)) &` (dune
  `bench/run-synthetic-dune-watch.sh`). `echo $(( (a+b) * 2 ))`
  stays arithmetic.

## Known gaps restored by the withdrawals

The published grammar and this version both report errors on several quoted chunks
in one case pattern and a bare `==` followed by a closer on a later line. These
inputs remain in the corpus with the published trees.

The lone assignment with a redirect, which the published grammar also rejects, is
fixed without #375: the assignment statement and the command prefix share one
structure, so `A=1 <<<a cmd` keeps its command name.

## Constructs known still failing

1. A continuation between the last unquoted word character and a quote or
   expansion can split a word. A continued assignment name can also split.
2. Two or more assignments with a redirect followed by a command on the next line
   (`A=1 B=2 >f` newline `other`), and three or more assignments without one, parse as
   one `command` whose name is on the next line. The previous vendored grammar gives
   the same tree. `variable_assignments` forks from the command prefix, and the command
   version reads the newline as whitespace. No parse error.
3. A `;` after an expansion inside an alternate, as in `x="${out:+$out;}"` (oh-my-bash
   `lib/omb-prompt-colors.sh`, Kubernetes `cluster/gce/util.sh` line 3259). Valid Bash.
   The published grammar also rejects it.
4. A single-quoted pattern in a replacement, as in `x="${url//'https://a/'/gs://}"`
   (Kubernetes `cluster/get-kube.sh` line 246 and `cluster/get-kube-binaries.sh`
   line 161). Valid Bash. The published grammar also rejects it.
5. A subscript without `$` in an arithmetic `for` condition, as in
   `for ((i=1; i<=a[0]; i++)); do :; done` (Kubernetes `cluster/gce/util.sh`). Valid
   Bash. The published grammar also rejects it.

Inputs accepted that `bash -n` rejects. These are permissive, not clean-to-error changes:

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

- The earlier patch passed all 100 upstream cases with byte-identical trees,
  including fields and ranges. The vendored corpus does not include those cases.
- All 84 local cases pass. The continued-word change preserves XML trees
  for all 76 Bash and Bats files under `scripts` and `crates`.
- The 55 Bash and Bats files in the earlier check have
  byte-identical trees before and after the lone-assignment and heredoc-operator
  changes. In a sample of 70 Bash and Bats files with here-strings or heredocs, the
  six pyenv files that failed on here-strings now parse. The 63 already clean files
  have byte-identical XML trees, including fields and ranges.
- Literal default and alternate words: 3 of the 19 failing Kubernetes files parse
  (`cluster/gce/config-common.sh`, `config-default.sh` and `config-test.sh`); the other
  16 still fail at the same first error. The files that parsed before (205 Kubernetes,
  220 of 231 oh-my-bash, 357 of 363 bash-it, and 56 Bash and Bats files in this
  repository) have byte-identical XML trees, and none reports an error.

## Size

`src/parser.c`: 27,109,218 bytes (published: 9,912,254).
States: 17,687 (published: 7571).
