const PREC = {
  KEYWORD: 1,
  UNARY: 2,
  CAST: 3,
  ELEMENT_ACCESS: 4,
  EMPTY: 5,
  PARAM: 6,
};

const NUMBER_TYPE = /[lLdDnNsSyY]|[uU][lLsSyY]?/;
const HERE_HEADER_SPACE = /[ \t\v\f\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]*/;

// sloplint: a command-line word may hold quoted segments that contain spaces,
// pipes or parentheses: -x="a b", --format='%H||%P'. The segments are matched as
// a unit inside the word token. A double-quoted segment holds no nested quote,
// so "$($a.Replace("x","y"))" is not covered. -p:V="$($m.x)" lexes as the
// parameter -p, a colon, and then the word V="$($m.x)".
const WORD_SQ = /['\u2018-\u201B][^'\u2018-\u201B]*['\u2018-\u201B]/.source;
const WORD_DQ = /["\u201C-\u201E]([^"`\u201C-\u201E]|`.)*["\u201C-\u201E]/.source;
const GLOB_CHAR = /[^\[\]\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000$&(){}|;,"'\u2018-\u201E`]/;
const BRACKET_GLOB = new RegExp('\\[' + GLOB_CHAR.source + '*-' + GLOB_CHAR.source + '*\\]');
const UNICODE_ESC = /`u\{([0-9a-fA-F]{1,5}|0[0-9a-fA-F]{5}|10[0-9a-fA-F]{4})\}/.source;
const NAME_ESCAPE = '(' + UNICODE_ESC + '|' + /`[^u]/.source + ')';
const WORD_BRACED_VAR = new RegExp('\\$\\{(' + NAME_ESCAPE + '|' + /[^}`{]/.source + ')+\\}');
const WORD_ESC = '(' + UNICODE_ESC + '|' + /`[^\r\n]/.source + ')';
const ARGUMENT_ESC = '(' + UNICODE_ESC + '|' + /`[^\n]/.source + ')';
const COMMAND_WORD_TAIL = wordTail(/[^&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`]/.source);
const PARAMETER_WORD = /-+/.source +
  '(' + /[a-zA-Z_?\-]/.source + '|' + WORD_ESC + ')' +
  '(' + /[a-zA-Z0-9_?\-]/.source + '|' + WORD_ESC + ')*';

/**
 * The repeated tail of a command-line word.
 *
 * @param {string} plain regex source of one plain character
 */
function wordTail(plain) {
  return '(' + [WORD_BRACED_VAR.source, plain, WORD_SQ, WORD_DQ, ARGUMENT_ESC].join('|') + ')*';
}

function unaryPrefix(operand) {
  return seq(
    choice(
      reservedWord('-not'),
      '!',
      reservedWord('-bnot'),
      '+',
      '-',
      reservedWord('-split'),
      reservedWord('-isplit'),
      reservedWord('-csplit'),
      reservedWord('-join'),
    ),
    operand,
  );
}

function unaryArgument($) {
  return alias($._comma_free_unary_argument, $.unary_expression);
}

function argumentUnaryOperator($) {
  return alias($._argument_unary_operator, $.expression_with_unary_operator);
}

function primaryExpressions(inArgument) {
  const primary = inArgument ? '_argument_primary_expression' : '_primary_expression';
  const name = (kind) => inArgument ? `_argument_${kind}` : kind;
  const node = ($, kind) => inArgument ? alias($[name(kind)], $[kind]) : $[kind];
  const memberSelection = ($) =>
    seq($[primary], choice(token.immediate('.'), token.immediate('?.'), '::'), node($, 'member_name'));

  return {
    [primary]: ($) =>
      choice(
        $._value,
        node($, 'member_access'),
        node($, 'element_access'),
        node($, 'invokation_expression'),
        node($, 'post_increment_expression'),
        node($, 'post_decrement_expression'),
      ),

    [name('post_increment_expression')]: ($) =>
      prec(PREC.UNARY, seq($[primary], '++')),

    [name('post_decrement_expression')]: ($) =>
      prec(PREC.UNARY, seq($[primary], '--')),

    [name('member_access')]: memberSelection,

    [name('member_name')]: ($) =>
      choice(
        $.simple_name,
        $.string_literal,
        inArgument ? argumentUnaryOperator($) : $.expression_with_unary_operator,
        $._value,
      ),

    [name('element_access')]: ($) =>
      prec(PREC.ELEMENT_ACCESS, seq($[primary], choice(token.immediate('?['), '['), $._expression, ']')),

    [name('invokation_expression')]: ($) =>
      choice(
        prec.dynamic(
          1,
          seq(
            memberSelection($),
            optional(seq('[', $.generic_type_arguments, ']')),
            $.argument_list,
          ),
        ),
        node($, 'invokation_foreach_expression'),
      ),

    [name('invokation_foreach_expression')]: ($) =>
      seq($[primary], $._method_block_head, $.script_block_expression),
  };
}

export default grammar({
  name: 'powershell',
  word: ($) => $._command_identifier,
  reserved: { global: ($) => [$._using_keyword] },

  externals: ($) => [
    $._statement_terminator,
    $._bare_dashes,
    $._method_block_head,
    $._loose_dollar,
    $._here_string_newline,
    $._else_branch,
    $._elseif_branch,
    $._commented_argument,
    $._commented_redirect,
    $._command_list_gap,
    $._enter_interpolation,
    $._leave_interpolation,
    $._interpolation_quote,
    $._doubled_interpolation_open,
    $._doubled_interpolation_close,
    $._dash_command_name,
    $._dash_colon_name,
    $._option_head,
    $._decimal_point_number,
  ],

  extras: ($) => [
    $.comment,
    /\s/,
    /`\n/,
    /`\r\n/,
    /[\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]/,
    /[\uFEFF\u2060\u200B]/,
  ],

  conflicts: ($) => [
    [$.path_command_name, $._invocation_word],
    [$._class_base_type_spec, $._class_base_type_prefix],
    [$._class_base, $._class_base_type_identifier],
    [$._attached_member, $._attached_field],
    [$._attached_receiver, $._value],
    [$._attached_member, $._attached_method],
    [$.attributed_variable, $.attribute],
    [$._command_list_from_paren, $._value],
    [$._unary_without_comma, $.invokation_foreach_expression],
    [$.member_access, $.invokation_expression],
    [$._argument_member_access, $._argument_invokation_expression],
    [$._literal, $.member_name],
    [$._literal, $._argument_member_name],
    [$.path_command_name, $._value],
    [$._command_word_with_optional_pipeline],
    [$._adjacent_command_arguments, $._unary_without_comma],
    [$._adjacent_command_arguments, $.member_access, $.invokation_expression],
    [$._adjacent_command_arguments],
    [$._statement, $.attribute],
    // sloplint: `[T]` after a parameter comma may be the next
    // parameter's attribute or a cast inside the default's array literal.
    [$._unary_without_comma, $.member_access, $.invokation_expression],
  ],

  rules: {
    // sloplint: a script file body may be a list of named blocks
    // (begin/process/end/dynamicparam) after its param block, and an empty,
    // comment-only or param-only file is a valid script.
    program: ($) =>
      seq(
        repeat($.using_statement),
        optional($.param_block),
        optional(choice($.statement_list, $.named_block_list)),
      ),

    // Comments
    comment: ($) =>
      token(
        choice(
          /#[^\r\n]*/,
          seq('<#', repeat(choice(/[^#]+/, /#+[^>#]/)), /#+>/),
        ),
      ),

    // Literal
    _literal: ($) =>
      choice($.integer_literal, $.string_literal, $.real_literal, alias($._decimal_point_number, $.real_literal)),

    // Integer Literals
    integer_literal: ($) =>
      choice($.decimal_integer_literal, $.hexadecimal_integer_literal),

    // sloplint: numeric prefixes, exponents and multiplier suffixes are
    // case-insensitive in PowerShell (0XFF, 1E3, 1MB, 10Gb).
    decimal_integer_literal: ($) =>
      token(
        seq(
          choice(/[0-9]+/, /0[bB][01]+/),
          optional(NUMBER_TYPE),
          optional(/[kmgtpKMGTP][bB]/),
        ),
      ),

    hexadecimal_integer_literal: ($) =>
      token(
        seq(
          /0[xX][0-9a-fA-F]*/,
          optional(NUMBER_TYPE),
          optional(/[kmgtpKMGTP][bB]/),
        ),
      ),

    // Real Literals
    real_literal: ($) =>
      token(
        choice(
          seq(
            /[0-9]+\.[0-9]+/,
            optional(token(seq(/[eE]/, optional(choice('+', '-')), /[0-9]+/))),
            optional(NUMBER_TYPE),
            optional(/[kmgtpKMGTP][bB]/),
          ),
          seq(
            /\.[0-9]+/,
            optional(token(seq(/[eE]/, optional(choice('+', '-')), /[0-9]+/))),
            optional(NUMBER_TYPE),
            optional(/[kmgtpKMGTP][bB]/),
          ),
          seq(
            /[0-9]+/,
            token(seq(/[eE]/, optional(choice('+', '-')), /[0-9]+/)),
            optional(NUMBER_TYPE),
            optional(/[kmgtpKMGTP][bB]/),
          ),
        ),
      ),

    // String literal
    string_literal: ($) =>
      choice(
        $.expandable_string_literal,
        $.verbatim_string_characters,
        $.expandable_here_string_literal,
        $.verbatim_here_string_characters,
      ),

    _expandable_string_part: ($) =>
      choice(
        // sloplint: lexical precedence keeps a text run that starts at
        // white space or `#` after a variable or an escape ("`n## x",
        // "$a ## y") from being read as a comment extra.
        token.immediate(prec(1, /[^\$"`\u201C-\u201E]+/)),
        $.variable,
        alias($._interpolated_sub_expression, $.sub_expression),
        token.immediate(/\$(`.{1}|`\r?\n|[\s\\])/),
        token.immediate(/`.{1}|`\r?\n/),
        token.immediate(/["\u201C-\u201E]{2}/),
        $._loose_dollar,
      ),

    _doubled_interpolation_part: ($) =>
      choice(
        token.immediate(prec(1, /[^\$"`\u201C-\u201E]+/)),
        $.variable,
        alias($._interpolated_sub_expression, $.sub_expression),
        token.immediate(/\$(`.{1}|`\r?\n|[\s\\])/),
        token.immediate(/`[^"\r\n]|`\r?\n|`"`"/),
        token.immediate(/["\u201C-\u201E]{2}/),
        $._loose_dollar,
      ),

    _interpolated_sub_expression: ($) =>
      seq(
        '$(', $._enter_interpolation,
        field('statements', optional($.statement_list)),
        ')', $._leave_interpolation,
      ),

    expandable_string_literal: ($) =>
      choice(
        seq(
          choice(/["\u201C-\u201E](\s*\#*)*/, $._interpolation_quote),
          repeat($._expandable_string_part),
          choice(token.immediate(/(\s*\#*)*["\u201C-\u201E]/), $._interpolation_quote),
        ),
        seq(
          alias($._doubled_interpolation_open, '""'),
          repeat($._doubled_interpolation_part),
          alias($._doubled_interpolation_close, '""'),
        ),
      ),

    expandable_here_string_literal: ($) =>
      choice(
        token(seq(/@["\u201C-\u201E]/, HERE_HEADER_SPACE, /\r?\n["\u201C-\u201E]@/)),
        seq(
          token(seq(/@["\u201C-\u201E]/, HERE_HEADER_SPACE, /\r?\n/)),
          repeat(
            choice(
              token.immediate(prec(1, /[^\$\r\n`]+/)),
              $.variable,
              $.sub_expression,
              token.immediate(prec(1, /(\r?\n)+[^"\u201C-\u201E\$\r\n`]/)),
              token.immediate(prec(1, /(\r?\n)+(`.{1}|`\r?\n)/)),
              token.immediate(prec(1, /(\r?\n)+["\u201C-\u201E]/)),
              $._here_string_newline,
              $._loose_dollar,
              token.immediate(/`.{1}|`\r?\n/),
            ),
          ),
          token.immediate(prec(1, /(\r?\n)+["\u201C-\u201E]@/)),
        ),
      ),

    verbatim_string_characters: ($) =>
      token(seq(/['\u2018-\u201B]/, repeat(choice(/[^'\u2018-\u201B]+/, /['\u2018-\u201B]{2}/)), /['\u2018-\u201B]/)),

    verbatim_here_string_characters: ($) =>
      token(
        seq(
          /@['\u2018-\u201B]/,
          HERE_HEADER_SPACE,
          repeat(seq(/\r?\n/, optional(choice(
            /[^'\u2018-\u201B\r\n][^\r\n]*/,
            /['\u2018-\u201B][^@\r\n][^\r\n]*/,
            /['\u2018-\u201B]/,
          )))),
          /\r?\n['\u2018-\u201B]@/,
        ),
      ),

    // Simple names
    simple_name: ($) => new RustRegex(String.raw`[[\p{L}_]&&[\x00-\uFFFF]][[\p{L}\p{Nd}_]&&[\x00-\uFFFF]]*`),

    // Type names
    // sloplint: a type name may hold nested-type `+` and generic-arity
    // backtick parts: System.Environment+SpecialFolder, System.Func`1,
    // Dictionary`2+Enumerator.
    type_identifier: ($) => /[a-zA-Z0-9_]+([`+]+[a-zA-Z0-9_]+)*/,

    type_name: ($) =>
      choice($.type_identifier, seq($.type_name, '.', $.type_identifier)),

    array_type_name: ($) => seq($.type_name, '['),
    generic_type_name: ($) => seq($.type_name, '['),

    // Operators and punctuators
    assignement_operator: ($) =>
      choice('=', '!=', '+=', '*=', '/=', '%=', '-=', '??='),

    file_redirection_operator: ($) =>
      choice(
        ...['', '1', '2', '3', '4', '5', '6', '*'].flatMap((stream) => [
          token(prec(1, `${stream}>`)),
          token(prec(1, `${stream}>>`)),
        ]),
        '<',
      ),

    merging_redirection_operator: ($) =>
      choice(
        ...['*', '2', '3', '4', '5', '6'].map((stream) => token(prec(1, `${stream}>&1`))),
        ...['*', '1', '3', '4', '5', '6'].map((stream) => token(prec(1, `${stream}>&2`))),
      ),

    comparison_operator: ($) =>
      choice(
        reservedWord('-as'),
        reservedWord('-ccontains'),
        reservedWord('-ceq'),
        reservedWord('-cge'),
        reservedWord('-cgt'),
        reservedWord('-cle'),
        reservedWord('-clike'),
        reservedWord('-clt'),
        reservedWord('-cmatch'),
        reservedWord('-cne'),
        reservedWord('-cnotcontains'),
        reservedWord('-cnotlike'),
        reservedWord('-cnotmatch'),
        reservedWord('-contains'),
        reservedWord('-creplace'),
        reservedWord('-csplit'),
        reservedWord('-eq'),
        reservedWord('-ge'),
        reservedWord('-gt'),
        reservedWord('-icontains'),
        reservedWord('-ieq'),
        reservedWord('-ige'),
        reservedWord('-igt'),
        reservedWord('-ile'),
        reservedWord('-ilike'),
        reservedWord('-ilt'),
        reservedWord('-imatch'),
        // sloplint: -cin, -iin, -cnotin and -inotin complete the -in family.
        reservedWord('-cin'),
        reservedWord('-cnotin'),
        reservedWord('-iin'),
        reservedWord('-inotin'),
        reservedWord('-in'),
        reservedWord('-ine'),
        reservedWord('-inotcontains'),
        reservedWord('-inotlike'),
        reservedWord('-inotmatch'),
        reservedWord('-ireplace'),
        reservedWord('-is'),
        reservedWord('-isnot'),
        reservedWord('-isplit'),
        reservedWord('-join'),
        reservedWord('-le'),
        reservedWord('-like'),
        reservedWord('-lt'),
        reservedWord('-match'),
        reservedWord('-ne'),
        reservedWord('-notcontains'),
        reservedWord('-notin'),
        reservedWord('-notlike'),
        reservedWord('-notmatch'),
        reservedWord('-replace'),
        reservedWord('-shl'),
        reservedWord('-shr'),
        reservedWord('-split'),
      ),

    format_operator: ($) => reservedWord('-f'),

    // Variables
    variable: ($) =>
      choice(
        '$$',
        '$^',
        '$?',
        '$_',
        token(
          seq(
            '$',
            optional(
              seq(
                choice(
                  reservedWord('global:'),
                  reservedWord('local:'),
                  reservedWord('private:'),
                  reservedWord('script:'),
                  reservedWord('using:'),
                  reservedWord('workflow:'),
                  /[a-zA-Z0-9_][a-zA-Z0-9_?]*|\?/,
                ),
                ':',
              ),
            ),
            /[a-zA-Z0-9_][a-zA-Z0-9_?]*|\?/,
          ),
        ),
        token(
          seq(
            '@',
            optional(
              seq(
                choice(
                  reservedWord('global:'),
                  reservedWord('local:'),
                  reservedWord('private:'),
                  reservedWord('script:'),
                  reservedWord('using:'),
                  reservedWord('workflow:'),
                  /[a-zA-Z0-9_][a-zA-Z0-9_?]*|\?/,
                ),
                ':',
              ),
            ),
            /[a-zA-Z0-9_][a-zA-Z0-9_?]*|\?/,
          ),
        ),
        $.braced_variable,
      ),

    braced_variable: ($) => WORD_BRACED_VAR,

    // Commands
    generic_token: ($) =>
      choice(
        token(new RegExp(/-+#/.source + COMMAND_WORD_TAIL)),
        $._number_word,
        seq(token(prec(1, /[+!]/)), repeat($._command_word_tail)),
        token(new RegExp(/-[0-9]+-[0-9]/.source + COMMAND_WORD_TAIL)),
        token(new RegExp(/-[0-9]+[a-zA-Z_?.\/]/.source + COMMAND_WORD_TAIL)),
        seq($._option_head, alias($._command_word_sub_expression, $.sub_expression), repeat($._command_word_tail)),
        token(new RegExp(/--+[a-zA-Z_][a-zA-Z0-9_-]*/.source + '(' + WORD_BRACED_VAR.source + '|' + /\$[a-zA-Z0-9_?]+/.source + ')' + COMMAND_WORD_TAIL)),
        seq($._loose_dollar, repeat($._command_word_tail)),
        $._expandable_command_word,
        // A format mark after a dash-only prefix starts a literal word.
        // Prefer this token over attached options so an unescaped comma
        // keeps its native array boundary; protected segments stay inside.
        token(
          prec(
            1,
            new RegExp(
              /-+[\u200B\uFEFF\u2060]/.source +
                wordTail(/[^&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`]/.source),
            ),
          ),
        ),
        // A literal format mark before dashes starts a word as well, so a
        // spaced redirect keeps a mark-led dash filename instead of
        // reporting a syntax error. Same precedence as the dash-first form.
        token(
          prec(
            1,
            new RegExp(
              /[\u200B\uFEFF\u2060]+-+/.source +
                wordTail(/[^&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`]/.source),
            ),
          ),
        ),
        token(
          choice(
            // sloplint: option with an attached value, as in -I=dir,
            // --go_out=$dir or -buildmode=c-shared. A bare -Name or -Name:
            // stays a command_parameter. Commas belong to the value, as in
            // --format=csv,noheader: native commands receive one string
            // (about_Parsing, argument mode).
            new RegExp(
              PARAMETER_WORD +
                /[^a-zA-Z0-9_?\-`\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000:<>&(){}|;,"'\u2018-\u201E$@\[]/.source +
                wordTail(/[^&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;"'\u2018-\u201E`]/.source),
            ),
            // sloplint: dash-colon word, as in --:warning: the colon does not
            // delimit a standalone `--` token, so the whole word is one
            // generic token (see scanner.c: `:` is not a bare-dash delimiter).
            // Unquoted, unescaped commas end the word so `--:first,second` is a
            // list; quoted or escaped commas stay inside. A quoted or escaped
            // segment may follow the colon at once, as in `--:"warning text"`.
            new RegExp(
              /-+:/.source +
                '(' + WORD_BRACED_VAR.source + '|' + /[^&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`]/.source + '|' + WORD_SQ + '|' + WORD_DQ + '|' + ARGUMENT_ESC + ')' +
                wordTail(/[^&,\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;"'\u2018-\u201E`]/.source),
            ),
            // sloplint: bare escape sequence used as a word, as in
            // Write-Host `r`n — expandable-string content without quotes.
            new RegExp(WORD_ESC + wordTail(/[^&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`]/.source)),
          ),
        ),
      ),

    _expandable_command_word: ($) =>
      seq(
        choice(
          token(/[^()$"'\u2018-\u201E\-{}@|\[`&,;>\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000][^$&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`]*/),
          token(prec(1, BRACKET_GLOB)),
          token(/\[(?:\$[a-zA-Z_][a-zA-Z_0-9]*|[*?]+)\]/),
          $._variable_command_word,
        ),
        repeat($._command_word_tail),
      ),

    _variable_command_word: ($) =>
      seq(
        $.variable,
        choice(
          token.immediate(prec(1, /[+\\\/*-]/)),
          token.immediate(/\.[^&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`a-zA-Z0-9_$]/),
          token.immediate(prec(1, /[^$&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`\[.+\\\/*-][^$&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`]*/)),
          $._command_word_segment,
        ),
      ),

    _command_word_tail: ($) =>
      choice(
        token.immediate(prec(1, /[^$&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`]+/)),
        $._command_word_segment,
      ),

    _adjacent_command_word: ($) =>
      prec.right(seq(
        choice(
          token.immediate(/[^.$&\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000(){}|;,"'\u2018-\u201E`<>:\[\]@\-#0-9]+/),
          token.immediate(new RegExp(WORD_ESC)),
          $._variable_command_word,
        ),
        repeat($._command_word_tail),
      )),

    _adjacent_command_arguments: ($) =>
      prec.dynamic(-1, seq(
        repeat1($._primary_expression),
        choice(
          $._primary_expression,
          alias($._adjacent_command_word, $.generic_token),
          alias(token.immediate('.'), $.generic_token),
          alias($._adjacent_argument_list, $.array_literal_expression),
        ),
      )),

    _adjacent_argument_list: ($) =>
      seq(alias($._adjacent_command_word, $.generic_token), repeat1($._command_list_tail)),

    _command_word_segment: ($) =>
      choice(
        alias($._command_word_variable, $.variable),
        alias($._command_word_sub_expression, $.sub_expression),
        $._loose_dollar,
        token.immediate(new RegExp(ARGUMENT_ESC)),
        token.immediate(new RegExp(WORD_SQ)),
        seq(token.immediate(/["\u201C-\u201E]/), $._expandable_string_literal_immediate),
      ),

    _command_word_variable: ($) =>
      choice(
        token.immediate(/\$(\$|\^|([a-zA-Z0-9_]+:)?([a-zA-Z0-9_]+|\?))/),
        alias($._command_word_braced_variable, $.braced_variable),
      ),

    _command_word_braced_variable: ($) =>
      token.immediate(WORD_BRACED_VAR),

    _command_word_sub_expression: ($) =>
      seq(token.immediate('$('), field('statements', optional($.statement_list)), ')'),

    _command_token: ($) => token(/[^\(\)\{\}\s;\&]+/),

    // sloplint: a switch clause word may open with a double quote only when
    // it is a complete quoted word. Otherwise "^(a)$" is cut at the first
    // parenthesis, lexed as a word, and the clause fails to parse.
    _switch_clause_token: ($) =>
      token(
        choice(
          /[^\(\)\{\}\s;\&\"][^\(\)\{\}\s;\&]*/,
          /\"[^\(\)\{\}\s;\&\"]*\"/,
        ),
      ),

    // Parameters
    command_parameter: ($) =>
      choice(
        token(new RustRegex(String.raw`-[[\p{L}]&&[\x80-\uFFFF]][[\p{L}\p{Nd}_?\-]&&[\x00-\uFFFF]]*`)),
        token(/-[a-zA-Z_][a-zA-Z0-9_-]*\$[a-zA-Z0-9_?$#\/+\-]*/),
        seq(
          token(/-[a-zA-Z_][a-zA-Z0-9_-]*\$[a-zA-Z0-9_?$#\/+\-]*:/),
          choice($.generic_token, $._command_argument_list),
        ),
        token(
          choice(
            // `-Name`, `-Name1`, `--long-flag`, `-A5`
            new RegExp(PARAMETER_WORD),
            // `--format=%H`, `--pretty=format:"%B"`: a native option with an attached value
            /--?[a-zA-Z_][a-zA-Z0-9_\-]*=([^\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000"'\u2018-\u201E`;|&(){}]|"[^"\r\n]*"|'[^'\r\n]*')*/,
          ),
        ),
        // A bare `--` or `-` argument (see scanner.c).
        $._bare_dashes,
      ),

    _verbatim_command_argument_chars: ($) =>
      repeat1(choice(/"[^"]*"/, /&[^&]*/, /[^\|\r\n]+/)),

    // Grammar

    // Statements
    script_block: ($) =>
      choice(
        field('script_block_body', $.script_block_body),
        seq(
          seq($.param_block, $._statement_terminator, repeat(';')),
          field('script_block_body', optional($.script_block_body)),
        ),
      ),

    param_block: ($) =>
      seq(
        optional($.attribute_list),
        reservedWord('param'),
        '(',
        optional($.parameter_list),
        ')',
      ),

    using_statement: ($) =>
      prec.right(seq(
        alias($._using_keyword, 'using'),
        $._using_gap,
        choice(
          seq(reservedWord('namespace'), $._using_gap, field('namespace', choice($.using_namespace, alias($._using_string, $.string_literal)))),
          seq(reservedWord('assembly'), $._using_gap, field('assembly', choice($.using_path, alias($._using_string, $.string_literal)))),
          seq(
            reservedWord('module'),
            $._using_gap,
            field('module', choice($.using_path, alias($._using_string, $.string_literal), alias($._using_module_spec, $.hash_literal_expression))),
          ),
        ),
        $._statement_terminator,
        repeat(';'),
      )),

    _using_gap: ($) => seq(
      $._using_space,
      repeat(seq($.comment, $._using_space)),
    ),

    _using_module_spec: ($) => seq(token.immediate('@{'), $.hash_literal_body, '}'),
    _using_space: () => token.immediate(repeat1(choice(/[ \t]+/, /`\r?\n/))),
    _using_string: () => token.immediate(choice(/'([^']|'')*'/, /"([^"$\x00-\x1f]|"")*"/)),
    using_namespace: () => token.immediate(/[a-zA-Z_]\w*(\.[a-zA-Z_]\w*)*/),
    using_path: () => token.immediate(/[^\s;|&(){}<>"'`#$]+/),

    parameter_list: ($) =>
      seq($.script_parameter, repeat(seq(',', $.script_parameter))),

    script_parameter: ($) =>
      seq(
        optional($.attribute_list),
        $.variable,
        optional($.script_parameter_default),
      ),

    script_parameter_default: ($) => seq('=', $._expression),

    script_block_body: ($) =>
      choice(
        field('named_block_list', $.named_block_list),
        field('statement_list', $.statement_list),
      ),

    named_block_list: ($) => choice(
      repeat1($.named_block),
      seq(repeat($.named_block), alias($._clean_block, $.named_block), repeat($.named_block)),
    ),
    _clean_block: ($) => seq(alias(reserved(caseInsensitive('clean')), $.block_name), $.statement_block),

    named_block: ($) => seq($.block_name, $.statement_block),

    block_name: ($) =>
      choice(
        reservedWord('dynamicparam'),
        reservedWord('begin'),
        reservedWord('process'),
        reservedWord('end'),
      ),

    statement_block: ($) =>
      seq('{', field('statement_list', optional($.statement_list)), '}'),

    statement_list: ($) => repeat1($._statement),

    _statement: ($) =>
      prec.right(
        choice(
          $.if_statement,
          seq(optional($.label), $._labeled_statement),
          $.function_statement,
          $.class_statement,
          $.enum_statement,
          seq($.flow_control_statement, $._statement_terminator),
          $.trap_statement,
          $.try_statement,
          $.data_statement,
          $.inlinescript_statement,
          $.parallel_statement,
          $.sequence_statement,
          seq($.pipeline, $._statement_terminator),
          // `npm run dev &` (PowerShell 7): runs the pipeline as a background job
          seq($.pipeline, $.background_operator),
          $.empty_statement,
        ),
      ),

    empty_statement: ($) => prec(PREC.EMPTY, ';'),

    background_operator: ($) => '&',

    if_statement: ($) =>
      prec.left(
        seq(
          reservedWord('if'),
          '(',
          field('condition', $.pipeline),
          $._statement_terminator,
          ')',
          $.statement_block,
          optional(seq($._elseif_branch, field('elseif_clauses', $.elseif_clauses))),
          optional(seq($._else_branch, field('else_clause', $.else_clause))),
        ),
      ),

    elseif_clauses: ($) =>
      prec.left(seq($.elseif_clause, repeat(seq($._elseif_branch, $.elseif_clause)))),

    elseif_clause: ($) =>
      seq(
        reservedWord('elseif'),
        '(',
        field('condition', $.pipeline),
        $._statement_terminator,
        ')',
        $.statement_block,
      ),

    else_clause: ($) => seq(reservedWord('else'), $.statement_block),

    _labeled_statement: ($) =>
      choice(
        $.switch_statement,
        $.foreach_statement,
        $.for_statement,
        $.while_statement,
        $.do_statement,
      ),

    switch_statement: ($) =>
      seq(
        reservedWord('switch'),
        optional($.switch_parameters),
        $.switch_condition,
        $.switch_body,
      ),

    switch_parameters: ($) => repeat1($.switch_parameter),

    switch_parameter: ($) =>
      choice(
        reservedWord('-regex'),
        reservedWord('-wildcard'),
        reservedWord('-exact'),
        reservedWord('-casesensitive'),
        reservedWord('-parallel'),
      ),

    switch_condition: ($) =>
      choice(
        seq('(', $.pipeline, $._statement_terminator, ')'),
        seq(reservedWord('-file'), $.switch_filename),
      ),

    switch_filename: ($) => choice($._command_token, $._primary_expression),

    switch_body: ($) => seq('{', optional($.switch_clauses), '}'),

    switch_clauses: ($) => repeat1($.switch_clause),

    // sloplint: terminators between switch clauses are optional in
    // PowerShell, so clauses may share a line: { 1 { "a" } default { "b" } }.
    switch_clause: ($) =>
      seq(
        $.switch_clause_condition,
        $.statement_block,
        optional($._statement_terminator),
        repeat(';'),
      ),

    switch_clause_condition: ($) =>
      choice($._switch_clause_token, $._primary_expression),

    foreach_statement: ($) =>
      seq(
        reservedWord('foreach'),
        optional($.foreach_parameter),
        '(',
        $.variable,
        reservedWord('in'),
        $.pipeline,
        $._statement_terminator,
        ')',
        $.statement_block,
      ),

    foreach_parameter: ($) => choice(reservedWord('-parallel')),

    for_statement: ($) =>
      seq(
        reservedWord('for'),
        '(',
        optional(
          seq(
            optional(
              seq(
                field('for_initializer', $.for_initializer),
                $._statement_terminator,
              ),
            ),
            optional(
              seq(
                choice(';', token.immediate(/\r?\n/)),
                optional(
                  seq(
                    field('for_condition', $.for_condition),
                    $._statement_terminator,
                  ),
                ),
                optional(
                  seq(
                    choice(';', token.immediate(/\r?\n/)),
                    optional(
                      seq(
                        field('for_iterator', $.for_iterator),
                        $._statement_terminator,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
        ')',
        $.statement_block,
      ),

    for_initializer: ($) => $.pipeline,

    for_condition: ($) => $.pipeline,

    for_iterator: ($) => $.pipeline,

    while_statement: ($) =>
      seq(
        reservedWord('while'),
        '(',
        field('condition', $.while_condition),
        ')',
        $.statement_block,
      ),

    while_condition: ($) => seq($.pipeline, $._statement_terminator),

    do_statement: ($) =>
      seq(
        reservedWord('do'),
        $.statement_block,
        choice(reservedWord('while'), reservedWord('until')),
        '(',
        field('condition', $.while_condition),
        ')',
      ),

    // sloplint: attributes may precede a function definition, like they may
    // class and enum: [Alias('x')] function f {}, [OutputType([int])] f {}.
    function_statement: ($) =>
      seq(
        optional($.attribute_list),
        choice(
          reservedWord('function'),
          reservedWord('filter'),
          reservedWord('workflow'),
        ),
        $.function_name,
        optional($.function_parameter_declaration),
        '{',
        optional(
          choice($.script_block, alias($._param_then_body, $.script_block)),
        ),
        '}',
      ),

    // sloplint: a function body may put its first statement right after the
    // param block on the same line: function f { param($a) $a }. The hidden
    // rule is aliased to script_block, the kind a body with a line break after
    // the param block already has, and it keeps the param_block child.
    _param_then_body: ($) =>
      seq($.param_block, field('script_block_body', $.script_block_body)),

    function_name: () => token(repeat1(choice(/[^(){}\s;&`]+/, new RegExp(NAME_ESCAPE)))),

    function_parameter_declaration: ($) =>
      seq('(', optional($.parameter_list), ')'),

    flow_control_statement: ($) =>
      choice(
        seq(reservedWord('break'), optional($.label_expression)),
        seq(reservedWord('continue'), optional($.label_expression)),
        seq(reservedWord('throw'), optional($.pipeline)),
        seq(reservedWord('return'), optional($.pipeline)),
        seq(reservedWord('exit'), optional($.pipeline)),
      ),

    label: ($) => token(seq(':', /[a-zA-Z_][a-zA-Z0-9_]*/)),

    // sloplint: a loop label may be a bare name: break outer, continue top.
    label_expression: ($) =>
      choice($.label, $.simple_name, $.unary_expression),

    trap_statement: ($) =>
      seq(reservedWord('trap'), optional($.type_literal), $.statement_block),

    try_statement: ($) =>
      seq(
        reservedWord('try'),
        $.statement_block,
        choice(
          seq($.catch_clauses, optional($.finally_clause)),
          optional($.finally_clause),
        ),
      ),

    catch_clauses: ($) => repeat1($.catch_clause),

    catch_clause: ($) =>
      seq(
        reservedWord('catch'),
        optional($.catch_type_list),
        $.statement_block,
      ),

    catch_type_list: ($) =>
      seq($.type_literal, repeat(seq(',', $.type_literal))),

    finally_clause: ($) => seq(reservedWord('finally'), $.statement_block),

    data_statement: ($) =>
      seq(
        reservedWord('data'),
        optional($.data_name),
        optional($.data_commands_allowed),
        $.statement_block,
      ),

    data_name: ($) => $.simple_name,

    data_commands_allowed: ($) =>
      seq(reservedWord('-supportedcommand'), $.data_commands_list),

    data_commands_list: ($) =>
      seq($.data_command, repeat(seq(',', $.data_command))),

    data_command: ($) => $.command_name_expr,

    inlinescript_statement: ($) =>
      seq(reservedWord('inlinescript'), $.statement_block),

    parallel_statement: ($) => seq(reservedWord('parallel'), $.statement_block),

    sequence_statement: ($) => seq(reservedWord('sequence'), $.statement_block),

    pipeline: ($) =>
      choice(
        $.assignment_expression,
        seq(
          $.pipeline_chain,
          repeat(seq($.pipeline_chain_tail, $.pipeline_chain)),
        ),
      ),

    pipeline_chain: ($) =>
      choice(
        seq(
          $._expression,
          optional($.redirections),
          optional($._pipeline_tail),
        ),
        seq(
          $.command,
          optional($.verbatim_command_argument),
          optional($._pipeline_tail),
        ),
      ),

    pipeline_chain_tail: ($) => choice('&&', '||'),

    // Distinct a normal expression to a left assignement expession
    left_assignment_expression: ($) => $._expression,

    assignment_expression: ($) =>
      seq(
        $.left_assignment_expression,
        $.assignement_operator,
        field('value', $._statement),
      ),

    _pipeline_tail: ($) => repeat1(seq('|', $.command)),

    command: ($) =>
      choice(
        seq(
          field('command_name', $.command_name),
          field('command_elements', optional($.command_elements)),
        ),
        seq(
          field('command_name', alias($._dash_command_name, $.command_name)),
          field('command_elements', optional(alias($._dash_elements, $.command_elements))),
        ),
        seq(
          field('command_name', alias($._dash_colon_name, $.command_name)),
          field('command_elements', optional(alias($._colon_elements, $.command_elements))),
        ),
        seq(
          $.command_invokation_operator,
          // optional($.command_module),
          field('command_name', $.command_name_expr),
          field('command_elements', optional($.command_elements)),
        ),
      ),

    command_invokation_operator: ($) => choice('.', '&'),

    // This rule is ignored as it does not appear as a rule
    // command_module: $ => $.primary_expression,

    _expandable_string_literal_immediate: ($) =>
      seq(
        repeat($._expandable_string_part),
        token.immediate(/["\u201C-\u201E]/),
      ),

    _string_literal_immediate: ($) =>
      seq(
        /[^']+/,
        '\'',
      ),

    _literal_parens: ($) => seq(
      repeat(choice(token.immediate(/[^()]+/), seq(token.immediate('('), $._literal_parens))),
      token.immediate(')'),
    ),

    _command_identifier: () => /[^0-9\{\}\(\);,\|\&`"'\u2018-\u201E\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000\r\n\[\]\+\-\*\/\$@<\!][^\{\}\(\);,\|\&`"'\u2018-\u201E\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000\r\n\[\]\+\-\*\/\$@<\!]*/,

    _using_keyword: () => token(prec(PREC.KEYWORD, new RegExp(caseInsensitive('using')))),

    command_name: ($) =>
      seq(
        choice(
          '/',
          /`"/,
          $._command_identifier,
          token(new RegExp(/[a-zA-Z_][a-zA-Z_0-9-]*/.source + '(' + WORD_BRACED_VAR.source + '|' + /[+$][a-zA-Z0-9_?.:+-]+/.source + ')')),
          seq(token(/[a-zA-Z_][a-zA-Z_0-9-]*\$\(/), $._literal_parens),
          /[+*/%!-]=|\?\?=/,
          /[0-9]+\.?[a-zA-Z_][a-zA-Z0-9_]*/,
          // tree-sitter does not allow to control lexer
          // each start keyword into _statement rule must be present here
          // https://github.com/airbus-cert/tree-sitter-powershell/issues/24
          new RegExp(caseInsensitive('using-')),
          new RegExp(caseInsensitive('break-')),
          new RegExp(caseInsensitive('continue-')),
          new RegExp(caseInsensitive('throw-')),
          new RegExp(caseInsensitive('return-')),
          new RegExp(caseInsensitive('exit-')),
          new RegExp(caseInsensitive('try-')),
          new RegExp(caseInsensitive('trap-')),
          new RegExp(caseInsensitive('if-')),
          new RegExp(caseInsensitive('function-')),
          new RegExp(caseInsensitive('filter-')),
          new RegExp(caseInsensitive('workflow-')),
          new RegExp(caseInsensitive('class-')),
          new RegExp(caseInsensitive('enum-')),
          new RegExp(caseInsensitive('switch-')),
          new RegExp(caseInsensitive('for-')),
          new RegExp(caseInsensitive('while-')),
          new RegExp(caseInsensitive('parallel-')),
          // sloplint: the remaining statement keywords. ForEach-Object and
          // Do-Something start with a keyword too.
          new RegExp(caseInsensitive('foreach-')),
          new RegExp(caseInsensitive('do-')),
          new RegExp(caseInsensitive('data-')),
          new RegExp(caseInsensitive('inlinescript-')),
          new RegExp(caseInsensitive('sequence-')),
          new RegExp(caseInsensitive('param-')),
          new RegExp(caseInsensitive('begin-')),
          new RegExp(caseInsensitive('process-')),
          new RegExp(caseInsensitive('end-')),
          new RegExp(caseInsensitive('dynamicparam-')),
          new RegExp(caseInsensitive('clean-')),
        ),
        repeat(
          choice(
            token.immediate(/[^$\{\}\(\);,\|\&`"'\u2018-\u201E\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000\r\n]+/),
            token.immediate(/\$[a-zA-Z0-9_?.:+-]*/),
            seq(token.immediate('$('), $._literal_parens),
            $._command_word_braced_variable,
            // An attached backtick consumes CR inside the command token;
            // the following LF remains a statement boundary.
            token.immediate(new RegExp(ARGUMENT_ESC)),
            seq(token.immediate(/["\u201C-\u201E]/), $._expandable_string_literal_immediate),
            seq(token.immediate('\''), $._string_literal_immediate),
            token.immediate('""'),
            token.immediate('\'\''),
          ),
        ),
      ),

    // sloplint: `/` is a path separator too: . $PSScriptRoot/x.ps1, ./build.ps1.
    path_command_name_token: ($) => /[0-9a-zA-Z_?\-\\\/][0-9a-zA-Z_?\-.\\\/]*|\.[.\\\/][a-zA-Z_0-9?.\-\\\/]*/,

    // Use to parse command path
    path_command_name: ($) =>
      repeat1(choice($.variable, $.path_command_name_token)),

    command_name_expr: ($) =>
      choice(
        $.path_command_name,
        $._primary_expression,
        alias($._invocation_word, $.command_name),
      ),
    _invocation_word: ($) => seq(
      choice($.path_command_name_token, $._command_identifier),
      repeat($._command_word_tail),
    ),

    command_elements: ($) => prec.right(repeat1($._command_element)),
    _colon_elements: ($) => prec.right(choice(
      repeat1($._command_element),
      seq(choice($.generic_token, $._command_argument_list), repeat($._command_element)),
    )),
    _dash_elements: ($) => prec.right(choice(
      repeat1($._command_element),
      seq(alias($._dotted_word, $.generic_token), repeat($._command_element)),
    )),
    _dotted_word: () => token.immediate(/\.[a-zA-Z_][a-zA-Z0-9_-]*/),
    _dotted_word_list: ($) => seq(alias($._dotted_word, $.generic_token), repeat1($._command_list_tail)),

    _command_element: ($) =>
      prec.right(
        choice(
          $.command_parameter,
          seq($.command_parameter, alias($._dotted_word, $.generic_token)),
          seq($.command_parameter, alias($._dotted_word_list, $.array_literal_expression)),
          // Keep the separator and its comment guard in one command argument.
          // Comments remain extras before the existing parameter and word rules.
          seq($.command_argument_sep, $._commented_argument, $.command_parameter),
          seq(
            $.command_argument_sep,
            optional($._commented_argument),
            $._command_word_with_optional_pipeline,
          ),
          $._attached_member,
          seq(
            choice(
              seq($.command_argument_sep, $._adjacent_command_arguments),
              seq($.command_argument_sep, $._list_with_adjacent_argument),
              seq($.command_argument_sep, $._commented_argument, $._command_argument_list),
              $._command_argument,
            ),
            optional(seq($.argument_list, repeat($._argument_member_tail))),
          ),
          $.redirection,
          $.stop_parsing,
        ),
      ),

    _command_word_with_optional_pipeline: ($) =>
      choice(
        $.generic_token,
        prec.dynamic(
          -1,
          seq($.generic_token, $.parenthesized_expression, repeat($._argument_member_tail)),
        ),
      ),

    // sloplint: a call in an argument may be followed by more member access
    // and calls: foo $s.ToString().TrimEnd(). The pieces are siblings of the
    // argument, like the first argument_list.
    _argument_member_tail: ($) =>
      prec.right(
        seq(choice(token.immediate('.'), token.immediate('?.')), $.member_name, optional($.argument_list)),
      ),

    _attached_receiver: ($) => choice(
      $.parenthesized_expression,
      $._attached_member,
    ),
    _attached_member: ($) => prec.dynamic(-1, choice(
      alias($._attached_field, $.member_access),
      alias($._attached_method, $.invokation_expression),
      alias($._attached_index, $.element_access),
      seq($._attached_receiver, alias(token.immediate('.'), $.generic_token)),
    )),
    _attached_field: ($) => seq($._attached_receiver, token.immediate('.'), $.member_name),
    _attached_method: ($) => seq($._attached_field, $.argument_list),
    _attached_index: ($) => seq($._attached_receiver, token.immediate('['), $._expression, ']'),

    // Stop parsing is a token that end the parsing of command line
    stop_parsing: ($) => /--%[^\r\n]*/,

    // sloplint: command separators use PowerShell's whitespace set without
    // CR and LF, matching word boundaries and the external bare-dash scanner.
    // Format marks U+200B, U+FEFF and U+2060 remain word text.
    // Delimiter tokens outrank word alternatives that can otherwise absorb extras.
    command_argument_sep: ($) =>
      prec.right(
        choice(
          repeat1(
            choice(
              token(prec(2, ' ')),
              token(prec(2, '\t')),
              token(prec(2, '\u00A0')),
              token(prec(2, /[\v\f\u0085\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]/)),
            ),
          ),
          ':',
        ),
      ),

    // Adapt the grammar to have same behavior

    // sloplint: a parenthesized list may start at once after `--`, as in
    // `--(Get-Date), (Get-Date)`: the commas continue the array without an
    // intervening separator.
    _command_argument: ($) =>
      prec.right(
        PREC.PARAM,
        choice(
          $.command_argument_sep,
          seq($.command_argument_sep, $._command_argument_list),
          alias($._command_list_from_paren, $.array_literal_expression),
          $.parenthesized_expression,
          $.script_block_expression,
        ),
      ),

    // sloplint: in argument position a comma list may hold bare words as
    // well as expressions: Select-Object Name,Length. The hidden rules are
    // aliased so that the node keeps the array_literal_expression kind.
    _command_argument_list: ($) =>
      choice(
        alias($._command_list_from_expression, $.array_literal_expression),
        alias($._command_list_from_word, $.array_literal_expression),
      ),

    _list_with_adjacent_argument: ($) => seq(
      alias($._list_with_comma, $.array_literal_expression),
      choice(
        alias($._adjacent_numeric_list, $.array_literal_expression),
        alias($._adjacent_command_word, $.generic_token)
      )
    ),
    _list_with_comma: ($) => prec.left(seq(
      choice($.generic_token, alias($._unary_without_comma, $.unary_expression)),
      repeat1($._command_list_tail),
    )),
    _adjacent_numeric_list: ($) => seq($.integer_literal, repeat($._command_list_tail)),

    _command_list_from_expression: ($) =>
      prec.left(
        seq(alias($._unary_without_comma, $.unary_expression), repeat($._command_list_tail)),
      ),

    _command_list_from_word: ($) =>
      prec.left(seq($.generic_token, repeat1($._command_list_tail))),

    _command_list_from_paren: ($) =>
      prec.left(seq($.parenthesized_expression, repeat1($._command_list_tail))),

    _command_list_tail: ($) =>
      seq(
        optional($._command_list_gap),
        ',',
        choice(
          $.generic_token,
          alias($._unary_without_comma, $.unary_expression),
          alias($._command_list_parameter, $.generic_token),
        ),
      ),

    _number_word: () => token(prec(1, new RegExp(
      /[-+]?(?:[0-9]+(?:[.][0-9]+)?|[.][0-9]+)(?:[eE][-+]?[0-9]+)?/.source + '(' + WORD_DQ + '|' + WORD_SQ + ')' + COMMAND_WORD_TAIL,
    ))),

    _command_list_parameter: ($) =>
      token(new RegExp(PARAMETER_WORD)),


    verbatim_command_argument: ($) =>
      seq('--%', $._verbatim_command_argument_chars),

    redirections: ($) => repeat1($.redirection),

    redirection: ($) =>
      choice(
        $.merging_redirection_operator,
        seq($.file_redirection_operator, $.redirected_file_name),
      ),

    // sloplint: a redirect may follow its operator with no separator, as
    // in '/r'>null — a bare word target then lexes as generic_token.
    redirected_file_name: ($) =>
      choice(
        // Attached-option words keep the preceding comment outside the gap.
        seq($.command_argument_sep, optional($._commented_redirect), $.generic_token),
        $._command_argument,
        $._primary_expression,
        $.generic_token,
      ),

    // Class
    _class_hidden: ($) => token(reservedWord('hidden')),
    _class_static: ($) => token(reservedWord('static')),

    // sloplint: a consumed modifier is no longer a lexer candidate. Exclude
    // the exact spellings even then; at equal precedence the longer name wins.
    _class_method_name: ($) => {
      const start = String.raw`[[\p{L}_]&&[\x00-\uFFFF]--[hHsS]]`;
      const part = String.raw`[[\p{L}\p{Nd}_]&&[\x00-\uFFFF]]`;
      const except = (word) => {
        let tail = `${part}+`;
        for (let i = word.length - 1; i > 0; i--) {
          const letter = caseInsensitive(word[i]);
          tail = `(${letter}${tail}|[${part}--${letter}]${part}*)?`;
        }
        return caseInsensitive(word[0]) + tail;
      };
      return token(prec(PREC.KEYWORD, new RustRegex(
        `${start}${part}*|${except('hidden')}|${except('static')}`,
      )));
    },

    _class_member_prefix: ($) => {
      const attribute = alias($._parenthesized_attribute, $.attribute);
      const modifier = (keyword) =>
        seq(alias(keyword, $.class_attribute), repeat(attribute));
      const hidden = modifier($._class_hidden);
      const staticModifier = modifier($._class_static);
      const type = seq($.type_literal, repeat(attribute));
      const startingWith = (first, second, third) =>
        seq(first, optional(choice(
          seq(second, optional(third)),
          seq(third, optional(second)),
        )));
      return choice(
        repeat1(attribute),
        seq(repeat(attribute), choice(
          startingWith(type, hidden, staticModifier),
          startingWith(hidden, staticModifier, type),
          startingWith(staticModifier, type, hidden),
        )),
      );
    },

    class_property_definition: ($) =>
      seq(
        optional($._class_member_prefix),
        $.variable,
        optional(seq('=', $._expression)),
      ),

    class_method_parameter: ($) =>
      seq(optional($.type_literal), $.variable, optional($.script_parameter_default)),

    class_method_parameter_list: ($) =>
      seq($.class_method_parameter, repeat(seq(',', $.class_method_parameter))),

    class_method_definition: ($) =>
      seq(
        optional($._class_member_prefix),
        alias($._class_method_name, $.simple_name),
        '(',
        optional($.class_method_parameter_list),
        ')',
        // sloplint: constructor chaining, as in Dog([string]$n) : base($n) {}
        optional(
          seq(
            ':',
            choice(reservedWord('base'), reservedWord('this')),
            $.argument_list,
          ),
        ),
        '{',
        optional($.script_block),
        '}',
      ),

    // sloplint: pwsh reads each base type with its TypeNameRule, so a base
    // may be qualified or generic: class C : System.Collections.IEnumerable,
    // System.IEquatable[Object] {}. A plain base stays a simple_name. A
    // qualified or generic base takes the type_spec shape of a type literal;
    // its first segment lexes as the simple_name valid after `:` or `,`.
    _class_base: ($) =>
      choice($.simple_name, alias($._class_base_type_spec, $.type_spec)),

    _class_base_type_spec: ($) =>
      choice(
        alias($._class_base_type_name, $.type_name),
        seq(
          alias($._class_base_generic_type_name, $.generic_type_name),
          $.generic_type_arguments,
          ']',
        ),
      ),

    _class_base_type_name: ($) =>
      seq($._class_base_type_prefix, '.', $.type_identifier),

    _class_base_generic_type_name: ($) =>
      seq($._class_base_type_prefix, '['),

    _class_base_type_prefix: ($) =>
      alias(
        choice(
          $._class_base_type_identifier,
          $._class_base_type_name,
        ),
        $.type_name,
      ),

    _class_base_type_identifier: ($) =>
      alias($.simple_name, $.type_identifier),

    // sloplint: attributes may precede class and enum definitions:
    // [DscResource()] class R {}, [Flags()] enum E {}. pwsh also reports
    // CustomAttributeTypeNotFound for an unknown attribute type here, which
    // is a semantic error and not a syntax error, so the tree keeps it.
    class_statement: ($) =>
      seq(
        optional($.attribute_list),
        token(reservedWord('class')),
        $.simple_name,
        optional(seq(':', $._class_base, repeat(seq(',', $._class_base)))),
        '{',
        repeat(
          choice(
            seq(
              $.class_property_definition,
              alias($._statement_terminator, 'class_property_terminator'),
              repeat(';'),
            ),
            $.class_method_definition,
          ),
        ),
        '}',
      ),

    // Enums
    enum_statement: ($) =>
      seq(
        optional($.attribute_list),
        token(reservedWord('enum')),
        $.simple_name,
        optional(seq(':', $._class_base, repeat($._rank))),
        '{',
        repeat(seq($.enum_member, $._statement_terminator, repeat(';'))),
        '}',
      ),

    enum_member: ($) =>
      seq($.simple_name, optional(seq('=', $._expression))),

    // Expressions
    _expression: ($) => choice($.logical_expression, $.ternary_expression),

    ternary_expression: ($) =>
      prec.right(
        seq(
          $.logical_expression,
          '?',
          choice($.logical_expression, $.ternary_expression),
          ':',
          choice($.logical_expression, $.ternary_expression),
        ),
      ),

    logical_expression: ($) =>
      prec.left(
        choice(
          $.bitwise_expression,
          seq(
            $.logical_expression,
            choice(
              reservedWord('-and'),
              reservedWord('-or'),
              reservedWord('-xor'),
            ),
            $.bitwise_expression,
          ),
        ),
      ),

    bitwise_expression: ($) =>
      prec.left(
        choice(
          $.comparison_expression,
          seq(
            $.bitwise_expression,
            choice(
              reservedWord('-band'),
              reservedWord('-bor'),
              reservedWord('-bxor'),
            ),
            $.comparison_expression,
          ),
        ),
      ),

    comparison_expression: ($) =>
      prec.left(
        choice(
          $._comparison_operand,
          seq(
            $.comparison_expression,
            $.comparison_operator,
            $._comparison_operand,
          ),
        ),
      ),

    _comparison_operand: ($) =>
      choice($.additive_expression, $.null_coalescing_expression),

    null_coalescing_expression: ($) =>
      seq($._comparison_operand, '??', $.additive_expression),

    additive_expression: ($) =>
      prec.left(
        choice(
          $.multiplicative_expression,
          seq(
            $.additive_expression,
            choice('+', '-'),
            $.multiplicative_expression,
          ),
        ),
      ),

    multiplicative_expression: ($) =>
      prec.left(
        choice(
          $.format_expression,
          seq(
            $.multiplicative_expression,
            choice('/', '\\', '%', '*'),
            $.format_expression,
          ),
        ),
      ),

    format_expression: ($) =>
      prec.left(
        choice(
          $.range_expression,
          seq($.format_expression, $.format_operator, $.range_expression),
        ),
      ),

    range_expression: ($) =>
      prec.left(
        choice(
          $.array_literal_expression,
          seq($.range_expression, '..', $.array_literal_expression),
        ),
      ),

    array_literal_expression: ($) =>
      prec.left(seq($.unary_expression, repeat(seq(',', $.unary_expression)))),

    unary_expression: ($) =>
      prec.right(
        choice($._primary_expression, $.expression_with_unary_operator, $.attributed_variable),
      ),

    expression_with_unary_operator: ($) =>
      choice(
        seq(',', $.unary_expression),
        unaryPrefix($.unary_expression),
        $.pre_increment_expression,
        $.pre_decrement_expression,
        $.cast_expression,
      ),

    pre_increment_expression: ($) => seq('++', $.unary_expression),
    pre_decrement_expression: ($) => seq('--', $.unary_expression),

    cast_expression: ($) =>
      prec(
        PREC.CAST,
        seq($.type_literal, choice(
          alias($._unary_without_comma, $.unary_expression), $.attributed_variable,
        )),
      ),

    // Commas separate parameters after casts and elements in command arguments.
    _unary_without_comma: ($) =>
      choice(
        $._primary_expression,
        alias(
          $._expression_with_unary_operator_no_comma,
          $.expression_with_unary_operator,
        ),
      ),

    _expression_with_unary_operator_no_comma: ($) =>
      choice(
        unaryPrefix($.unary_expression),
        $.pre_increment_expression,
        $.pre_decrement_expression,
        $.cast_expression,
      ),

    attributed_variable: ($) => seq(
      alias($._parenthesized_attribute, $.attribute), repeat($.attribute), $.variable,
    ),

    ...primaryExpressions(false),

    _value: ($) =>
      choice(
        $.parenthesized_expression,
        $.sub_expression,
        $.array_expression,
        $.script_block_expression,
        $.hash_literal_expression,
        $._literal,
        $.type_literal,
        $.variable,
      ),

    parenthesized_expression: ($) => seq('(', $.pipeline, optional($.background_operator), $._statement_terminator, ')'),

    sub_expression: ($) =>
      seq('$(', field('statements', optional($.statement_list)), ')'),

    array_expression: ($) =>
      seq('@(', field('statements', optional($.statement_list)), ')'),

    // sloplint: an empty block is a valid script block expression: {} or { }.
    script_block_expression: ($) =>
      choice(
        seq('{', optional($.param_block), $.script_block, '}'),
        seq('{', '}'),
      ),

    hash_literal_expression: ($) =>
      seq('@{', optional($.hash_literal_body), '}'),

    hash_literal_body: ($) => repeat1($.hash_entry),

    hash_entry: ($) =>
      seq(
        $.key_expression,
        '=',
        $._statement,
        $._statement_terminator,
        repeat(';'),
      ),

    key_expression: ($) => choice($.simple_name, $.unary_expression),

    argument_list: ($) =>
      seq(
        '(',
        field('argument_expression_list', optional($.argument_expression_list)),
        ')',
      ),

    argument_expression_list: ($) =>
      prec.left(
        seq($.argument_expression, repeat(seq(',', $.argument_expression))),
      ),

    argument_expression: ($) => $._argument_operand,

    _argument_operand: ($) =>
      choice(
        $.logical_argument_expression,
        alias($._ternary_argument_expression, $.ternary_expression),
      ),

    _ternary_argument_expression: ($) =>
      prec.right(
        seq(
          $.logical_argument_expression,
          '?',
          $._argument_operand,
          ':',
          $._argument_operand,
        ),
      ),

    logical_argument_expression: ($) =>
      prec.left(
        choice(
          $.bitwise_argument_expression,
          seq(
            $.logical_argument_expression,
            choice(
              reservedWord('-and'),
              reservedWord('-or'),
              reservedWord('-xor'),
            ),
            $.bitwise_argument_expression,
          ),
        ),
      ),

    bitwise_argument_expression: ($) =>
      prec.left(
        choice(
          $.comparison_argument_expression,
          seq(
            $.bitwise_argument_expression,
            // sloplint: upstream repeated -and, -or and -xor here, so
            // `-bor` failed inside method arguments:
            // GetMethod('M', [A]::B -bor [A]::C).
            choice(
              reservedWord('-band'),
              reservedWord('-bor'),
              reservedWord('-bxor'),
            ),
            $.comparison_argument_expression,
          ),
        ),
      ),

    comparison_argument_expression: ($) =>
      prec.left(
        choice(
          $._comparison_argument_operand,
          seq(
            $.comparison_argument_expression,
            $.comparison_operator,
            $._comparison_argument_operand,
          ),
        ),
      ),

    _comparison_argument_operand: ($) =>
      choice($.additive_argument_expression, $.null_coalescing_argument_expression),

    null_coalescing_argument_expression: ($) =>
      seq($._comparison_argument_operand, '??', $.additive_argument_expression),

    additive_argument_expression: ($) =>
      prec.left(
        choice(
          $.multiplicative_argument_expression,
          seq(
            $.additive_argument_expression,
            choice('+', '-'),
            $.multiplicative_argument_expression,
          ),
        ),
      ),

    multiplicative_argument_expression: ($) =>
      prec.left(
        choice(
          $.format_argument_expression,
          seq(
            $.multiplicative_argument_expression,
            choice('/', '\\', '%', '*'),
            $.format_argument_expression,
          ),
        ),
      ),

    format_argument_expression: ($) =>
      prec.left(
        choice(
          $.range_argument_expression,
          seq(
            $.format_argument_expression,
            $.format_operator,
            $.range_argument_expression,
          ),
        ),
      ),

    range_argument_expression: ($) =>
      prec.left(
        choice(
          unaryArgument($),
          seq($.range_argument_expression, '..', unaryArgument($)),
        ),
      ),

    ...primaryExpressions(true),

    _comma_free_unary_argument: ($) =>
      prec.right(choice($._argument_primary_expression, argumentUnaryOperator($))),

    _argument_unary_operator: ($) =>
      choice(
        unaryPrefix(unaryArgument($)),
        alias($._argument_pre_increment, $.pre_increment_expression),
        alias($._argument_pre_decrement, $.pre_decrement_expression),
        alias($._argument_cast, $.cast_expression),
      ),

    _argument_pre_increment: ($) => seq('++', unaryArgument($)),
    _argument_pre_decrement: ($) => seq('--', unaryArgument($)),

    _argument_cast: ($) =>
      prec(PREC.CAST, seq($.type_literal, unaryArgument($))),

    type_literal: ($) => seq('[', $.type_spec, optional($._assembly_qualification), ']'),

    _assembly_qualification: ($) => seq(
      ',',
      choice($._assembly_component, seq(',', optional($._assembly_component))),
      repeat(seq(',', optional($._assembly_component))),
    ),

    _assembly_component: () => seq(/[a-zA-Z0-9_.+-]+/, optional(seq('=', /[a-zA-Z0-9_.+-]+/))),

    // sloplint: array ranks may repeat after an array or generic type
    // (int[][], List[int][]), and a generic argument may be wrapped in its
    // own brackets: Dictionary[[string], [int]].
    type_spec: ($) =>
      choice(
        seq($.array_type_name, optional($.dimension), ']', repeat($._rank)),
        seq(
          $.generic_type_name,
          $.generic_type_arguments,
          ']',
          repeat($._rank),
        ),
        $.type_name,
      ),

    _rank: ($) => seq('[', optional($.dimension), ']'),

    dimension: ($) => repeat1(','),

    generic_type_arguments: ($) =>
      seq(
        $._generic_type_argument,
        repeat(seq(',', $._generic_type_argument)),
      ),

    _generic_type_argument: ($) =>
      choice($.type_spec, seq('[', $.type_spec, optional($._assembly_qualification), ']')),

    // Attributes
    attribute_list: ($) => repeat1($.attribute),

    attribute: ($) =>
      choice($._parenthesized_attribute, $.type_literal),

    // sloplint: the `[Name(args)]` form may also stand before a statement.
    _parenthesized_attribute: ($) =>
      seq(
        '[',
        $.attribute_name,
        '(',
        optional($.attribute_arguments),
        ')',
        ']',
      ),

    attribute_name: ($) => $.type_spec,

    attribute_arguments: ($) =>
      seq($.attribute_argument, repeat(seq(',', $.attribute_argument))),

    attribute_argument: ($) =>
      choice(
        $._expression,
        seq($.simple_name, optional(seq('=', $._expression))),
      ),
  },
});

// inspired from https://github.com/tree-sitter/tree-sitter/issues/261
/**
 * Creates a rule to match a case insensitive reserved keyword
 *
 * @param {string} word
 */
function reservedWord(word) {
  // return word // when debuging
  return alias(reserved(caseInsensitive(word)), word);
}

/**
 * Create a reserved regex keyword
 *
 * @param {regex} regex
 */
function reserved(regex) {
  return prec(PREC.KEYWORD, new RegExp(regex));
}

/**
 * Return case insensitive regex for a word
 *
 * @param {string} word
 */
function caseInsensitive(word) {
  return word
    .split('')
    .map((letter) => `[${letter}${letter.toUpperCase()}]`)
    .join('');
}
