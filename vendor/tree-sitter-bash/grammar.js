/**
 * @file Bash grammar for tree-sitter
 * @author Max Brunsfeld <maxbrunsfeld@gmail.com>
 * @author Amaan Qureshi <amaanq12@gmail.com>
 * @license MIT
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

const SPECIAL_CHARACTERS = [
  '\'', '"',
  '<', '>',
  '{', '}',
  '\\[', '\\]',
  '(', ')',
  '`', '$',
  '|', '&', ';',
  '\\',
  '\\s',
];

const NEWLINE = token(prec(1, /\n/));
const SINGLE_HEREDOC_NEWLINE = token(prec(2, choice(prec(1, '\n'), prec(1, '\r\n'))));

const LIST_SEPARATOR = choice(';', '&');
const LIST_OPERATOR = choice('&&', '||');
const PIPE_OPERATOR = choice('|', '|&');
const FILE_OPERATOR = choice('<', '>', '>>', '&>', '&>>', '<&', '>&', '>|', '<>');
const CLOSE_DESCRIPTOR = choice('<&-', '>&-');

const ESCAPED_CHARACTER = seq('\\', choice(noneOf('\\s'), ' ', '\t'));

const WORD_CHARACTER = seq(
  repeat(/\\\r?\n/),
  choice(noneOf(...SPECIAL_CHARACTERS), ESCAPED_CHARACTER),
);

const PREC = {
  UPDATE: 0,
  ASSIGN: 1,
  TERNARY: 2,
  LOGICAL_OR: 3,
  LOGICAL_AND: 4,
  BITWISE_OR: 5,
  BITWISE_XOR: 6,
  BITWISE_AND: 7,
  TEST_NEGATION: 7,
  EQUALITY: 8,
  COMPARE: 9,
  TEST: 10,
  UNARY: 11,
  SHIFT: 12,
  ADD: 13,
  MULTIPLY: 14,
  EXPONENT: 15,
  NEGATE: 16,
  PREFIX: 17,
  POSTFIX: 18,
};

module.exports = grammar({
  name: 'bash',

  conflicts: $ => [
    [$._expression, $.command_name],
    [$.command, $.variable_assignments],
    [$.redirected_statement],
    [$.redirected_statement, $.command],
    [$.redirected_statement, $._continued_redirected_statement],
    [$.redirected_statement, $._continued_redirected_statement, $.command],
    [$.redirected_statement, $.command, $.command_substitution],
    [$.redirected_statement, $.command, $._immediate_command_substitution],
    [$.function_definition, $.command_name],
    [$.pipeline],
    [$._backtick_body],
    [$._extglob_blob],
  ],

  inline: $ => [
    $._statement,
    $._terminator,
    $._literal,
    $._terminated_statement,
    $._complete_statement,
    $._primary_expression,
    $._test_literal,
    $._test_primary_expression,
    $._substitution,
    $._simple_variable_name,
    $._multiline_variable_name,
    $._special_variable_name,
    $._c_word,
    $._statement_not_subshell,
    $._redirect,
    $._redirect_list,
    $._prefix_assignment,
    $._heredoc_opener,
    $._heredoc_expression,
  ],

  externals: $ => [
    $.heredoc_start,
    $.simple_heredoc_body,
    $._heredoc_body_beginning,
    $.heredoc_content,
    $.heredoc_end,
    $.file_descriptor,
    $._empty_value,
    $._concat,
    $.variable_name, // Variable name followed by an operator like '=' or '+='
    $.test_unary_operator,
    $.test_binary_operator,
    $.regex,
    $._regex_no_slash,
    $._regex_no_space,
    $._expansion_word,
    $.extglob_pattern,
    $._bare_dollar,
    $._brace_start,
    $._immediate_double_hash,
    $._external_expansion_sym_hash,
    $._external_expansion_sym_bang,
    $._external_expansion_sym_equal,
    '}',
    ']',
    ']]',
    '<<',
    '<<-',
    $._herestring_arrow,
    NEWLINE,
    '(',
    $._arithmetic_open,
    $._expansion_open,
    'esac',
    $._file_destination,
    $._enter_backticks,
    $._leave_backticks,
    $.__error_recovery,
  ],

  extras: $ => [
    $.comment,
    /\s/,
    $._line_continuation,
    /\\( |\t|\v|\f)/,
  ],

  supertypes: $ => [
    $._statement,
    $._expression,
    $._primary_expression,
  ],

  word: $ => $.word,

  rules: {
    program: $ => optional($._statements),

    _statements: $ => prec(1, seq(
      repeat(seq(
        $._complete_statement,
        $._terminator,
      )),
      $._complete_statement,
      optional($._terminator),
    )),

    _terminated_statement: $ => repeat1(seq(
      $._complete_statement,
      $._terminator,
    )),

    // Statements

    _statement: $ => choice(
      $._statement_not_subshell,
      $.subshell,
    ),

    _statement_not_subshell: $ => choice(
      $.redirected_statement,
      $.variable_assignment,
      $.variable_assignments,
      $.command,
      $.declaration_command,
      $.unset_command,
      $.test_command,
      $.negated_command,
      $.for_statement,
      $.c_style_for_statement,
      $.while_statement,
      $.if_statement,
      $.case_statement,
      $.pipeline,
      $.list,
      $.compound_statement,
      $.function_definition,
    ),

    _statement_not_pipeline: $ => prec(1, choice(
      $.redirected_statement,
      $.variable_assignment,
      $.variable_assignments,
      $.command,
      $.declaration_command,
      $.unset_command,
      $.test_command,
      $.negated_command,
      $.for_statement,
      $.c_style_for_statement,
      $.while_statement,
      $.if_statement,
      $.case_statement,
      $.list,
      $.compound_statement,
      $.function_definition,
      $.subshell,
    )),

    redirected_statement: $ => prec.dynamic(-1, prec.right(-1, choice(
      seq(
        field('body', $._statement),
        field('redirect', $._redirect_list),
      ),
      seq(
        field('body', choice(
          $.if_statement,
          $.while_statement,
          $.for_statement,
          $.c_style_for_statement,
          $.case_statement,
          $.compound_statement,
          $.subshell,
        )),
        $.herestring_redirect,
      ),
      seq(
        field('body', choice($.variable_assignment, $.variable_assignments)),
        field('redirect', repeat1($._redirect)),
        repeat($._prefix_assignment),
      ),
      seq(
        field('redirect', repeat1($._redirect)),
        optional(seq($._prefix_assignment, repeat($._prefix_assignment))),
      ),
      $.herestring_redirect,
    ))),

    _prefix_assignment: $ => seq(
      $.variable_assignment,
      field('redirect', repeat($._redirect)),
    ),

    _redirect_list: $ => seq(
      choice($.file_redirect, $.heredoc_redirect),
      repeat(choice($._redirect, $.heredoc_redirect)),
    ),

    _complete_statement: $ => seq(
      repeat(seq(
        alias($._continued_redirected_statement, $.redirected_statement),
        NEWLINE,
      )),
      $._statement,
    ),

    _continued_redirected_statement: $ => prec.dynamic(-1, prec.right(-1, seq(
      field('body', $._statement),
      field('redirect', seq(
        optional($._redirect_list),
        alias($._continued_heredoc_redirect, $.heredoc_redirect),
      )),
    ))),

    // Without an `in` list, `do` may follow the variable directly: `for x do`.
    for_statement: $ => seq(
      choice('for', 'select'),
      field('variable', $._simple_variable_name),
      choice(
        seq(
          'in',
          field('value', repeat1($._literal)),
          $._terminator,
        ),
        optional($._terminator),
      ),
      field('body', $.do_group),
    ),

    c_style_for_statement: $ => seq(
      'for',
      '((',
      choice($._for_body),
      '))',
      optional(';'),
      field('body', choice(
        $.do_group,
        $.compound_statement,
      )),
    ),
    _for_body: $ => seq(
      field('initializer', commaSep($._c_expression)),
      $._c_terminator,
      field('condition', commaSep($._c_expression)),
      $._c_terminator,
      field('update', commaSep($._c_expression)),
    ),

    _c_expression: $ => choice(
      $._c_expression_not_assignment,
      alias($._c_variable_assignment, $.variable_assignment),
    ),
    _c_expression_not_assignment: $ => choice(
      $._c_word,
      alias($._c_subscript, $.subscript),
      $.simple_expansion,
      $.expansion,
      $.number,
      $.string,
      alias($._c_unary_expression, $.unary_expression),
      alias($._c_binary_expression, $.binary_expression),
      alias($._c_postfix_expression, $.postfix_expression),
      alias($._c_parenthesized_expression, $.parenthesized_expression),
      $._substitution,
    ),

    _c_subscript: $ => seq(
      field('name', alias($._c_word, $.variable_name)),
      '[',
      field('index', $._c_expression),
      ']',
    ),

    _c_variable_assignment: $ => seq(
      field('name', choice(alias($._c_word, $.variable_name), alias($._c_subscript, $.subscript))),
      '=',
      field('value', $._c_expression),
    ),
    _c_unary_expression: $ => prec(PREC.PREFIX, seq(
      field('operator', choice('++', '--')),
      $._c_expression_not_assignment,
    )),
    _c_binary_expression: $ => {
      const table = [
        [choice('+=', '-=', '*=', '/=', '%=', '**=', '<<=', '>>=', '&=', '^=', '|='), PREC.UPDATE],
        [choice('||', '-o'), PREC.LOGICAL_OR],
        [choice('&&', '-a'), PREC.LOGICAL_AND],
        ['|', PREC.BITWISE_OR],
        ['^', PREC.BITWISE_XOR],
        ['&', PREC.BITWISE_AND],
        [choice('==', '!='), PREC.EQUALITY],
        [choice('<', '>', '<=', '>='), PREC.COMPARE],
        [choice('<<', '>>'), PREC.SHIFT],
        [choice('+', '-'), PREC.ADD],
        [choice('*', '/', '%'), PREC.MULTIPLY],
        ['**', PREC.EXPONENT],
      ];

      return choice(...table.map(([operator, precedence]) => {
        // @ts-ignore
        return prec[operator === '**' ? 'right' : 'left'](precedence, seq(
          field('left', $._c_expression_not_assignment),
          // @ts-ignore
          field('operator', operator),
          field('right', $._c_expression_not_assignment),
        ));
      }));
    },
    _c_postfix_expression: $ => prec(PREC.POSTFIX, seq(
      $._c_expression_not_assignment,
      field('operator', choice('++', '--')),
    )),
    _c_parenthesized_expression: $ => seq(
      '(',
      commaSep1($._c_expression),
      ')',
    ),
    _c_word: $ => alias(/[a-zA-Z_][a-zA-Z0-9_]*/, $.word),

    while_statement: $ => seq(
      choice('while', 'until'),
      field('condition', $._terminated_statement),
      field('body', $.do_group),
    ),

    do_group: $ => seq(
      'do',
      optional($._terminated_statement),
      'done',
    ),

    if_statement: $ => seq(
      'if',
      field('condition', $._terminated_statement),
      'then',
      optional($._terminated_statement),
      repeat($.elif_clause),
      optional($.else_clause),
      'fi',
    ),

    elif_clause: $ => seq(
      'elif',
      $._terminated_statement,
      'then',
      optional($._terminated_statement),
    ),

    else_clause: $ => seq(
      'else',
      optional($._terminated_statement),
    ),

    case_statement: $ => seq(
      'case',
      field('value', $._literal),
      optional($._terminator),
      'in',
      optional($._terminator),
      optional(seq(
        repeat($.case_item),
        alias($.last_case_item, $.case_item),
      )),
      'esac',
    ),

    case_item: $ => seq(
      choice(
        seq(
          optional('('),
          field('value', choice($._literal, $._extglob_blob)),
          repeat(seq('|', field('value', choice($._literal, $._extglob_blob)))),
          ')',
        ),
      ),
      optional($._statements),
      prec(1, choice(
        field('termination', ';;'),
        field('fallthrough', choice(';&', ';;&')),
      )),
    ),

    last_case_item: $ => seq(
      optional('('),
      field('value', choice($._literal, $._extglob_blob)),
      repeat(seq('|', field('value', choice($._literal, $._extglob_blob)))),
      ')',
      optional($._statements),
      optional(prec(1, ';;')),
    ),

    function_definition: $ => prec.right(seq(
      choice(
        seq(
          'function',
          field('name', $.word),
          optional(seq('(', ')')),
        ),
        seq(
          field('name', $.word),
          '(', ')',
        ),
      ),
      field(
        'body',
        choice(
          $.compound_statement,
          $.subshell,
          $.test_command,
          $.if_statement,
        ),
      ),
      field('redirect', repeat($._redirect)),
    )),

    compound_statement: $ => choice(
      seq(
        '{',
        choice(
          seq(
            $._terminated_statement,
            optional(choice(
              $.compound_statement,
              $.subshell,
              alias($._group_ending_pipeline, $.pipeline),
            )),
          ),
          choice(
            $.compound_statement,
            $.subshell,
            alias($._group_ending_pipeline, $.pipeline),
          ),
        ),
        token(prec(-1, '}')),
      ),
      seq('(', alias($._arithmetic_open, '('), $._arithmetic_body),
    ),

    _group_ending_pipeline: $ => seq(
      $._statement_not_pipeline,
      repeat(seq(PIPE_OPERATOR, $._statement_not_pipeline)),
      PIPE_OPERATOR,
      choice($.compound_statement, $.subshell),
    ),

    subshell: $ => seq(
      '(',
      $._statements,
      ')',
    ),

    pipeline: $ => prec.right(seq(
      $._statement_not_pipeline,
      repeat1(seq(
        PIPE_OPERATOR,
        $._statement_not_pipeline,
      )),
    )),

    list: $ => prec.left(-1, seq(
      $._statement,
      LIST_OPERATOR,
      $._statement,
    )),

    // Commands

    negated_command: $ => seq(
      '!',
      choice(
        prec(2, $.command),
        prec(1, $.variable_assignment),
        $.test_command,
        $.subshell,
        $.compound_statement,
        $.case_statement,
        $.if_statement,
        $.while_statement,
        $.for_statement,
        $.c_style_for_statement,
        $.function_definition,
      ),
    ),

    test_command: $ => choice(
      seq(
        '[',
        optional(choice(
          seq(
            $._expression,
            prec(-1, repeat(field('argument', $._literal))),
          ),
          $.redirected_statement,
        )),
        ']',
      ),
      seq('[[', $._test_expression, ']]'),
    ),

    declaration_command: $ => prec.left(seq(
      choice('declare', 'typeset', 'export', 'readonly', 'local'),
      repeat(choice(
        $._literal,
        $._simple_variable_name,
        alias($._declaration_word, $.concatenation),
        $.variable_assignment,
      )),
    )),

    _declaration_word: $ => seq(
      alias($.variable_name, $.word),
      alias(token.immediate(seq(':', repeat(WORD_CHARACTER))), $.word),
    ),

    unset_command: $ => prec.left(seq(
      choice('unset', 'unsetenv'),
      repeat(choice(
        $._literal,
        $._simple_variable_name,
      )),
    )),

    command: $ => prec.left(seq(
      field('redirect', repeat($._redirect)),
      optional(seq($._prefix_assignment, repeat($._prefix_assignment))),
      field('name', $.command_name),
      choice(
        repeat(choice(
          field('argument', $._literal),
          field('argument', alias($._bare_dollar, '$')),
          field('argument', seq(
            choice('=~', '=='),
            choice($._literal, $.regex),
          )),
          field('redirect', $.herestring_redirect),
        )),
        $.subshell,
      ),
    )),

    command_name: $ => $._literal,

    variable_assignment: $ => seq(
      field('name', choice(
        $.variable_name,
        $.subscript,
      )),
      choice(
        '=',
        '+=',
      ),
      field('value', choice(
        $._literal,
        $.array,
        $._empty_value,
        alias($._comment_word, $.word),
      )),
    ),

    variable_assignments: $ => seq($.variable_assignment, repeat1($.variable_assignment)),

    subscript: $ => seq(
      field('name', $.variable_name),
      '[',
      field('index', choice($._literal, $.binary_expression, $.unary_expression, $.compound_statement, $.subshell)),
      optional($._concat),
      ']',
      optional($._concat),
    ),

    file_redirect: $ => prec.left(seq(
      field('descriptor', optional($.file_descriptor)),
      choice(
        seq(
          FILE_OPERATOR,
          $._file_destination,
          field('destination', repeat1($._literal)),
        ),
        seq(
          CLOSE_DESCRIPTOR,
          optional(field('destination', $._literal)),
        ),
      ),
    )),

    _single_destination_file_redirect: $ => seq(
      field('descriptor', optional($.file_descriptor)),
      choice(
        seq(FILE_OPERATOR, $._file_destination, field('destination', $._literal)),
        CLOSE_DESCRIPTOR,
      ),
    ),

    _heredoc_opener: $ => seq(
      field('descriptor', optional($.file_descriptor)),
      choice('<<', '<<-'),
      $.heredoc_start,
      repeat(choice(
        field('argument', $._literal),
        field('argument', alias($._bare_dollar, '$')),
        field('redirect', choice(
          alias($._single_destination_file_redirect, $.file_redirect),
          $.herestring_redirect,
        )),
      )),
    ),

    heredoc_redirect: $ => $._heredoc_group,

    _heredoc_group: $ => seq(
      $._heredoc_opener,
      choice(
        $._heredoc_group,
        seq(
          optional($._heredoc_tail),
          repeat(seq(LIST_SEPARATOR, $._statement)),
          optional(LIST_SEPARATOR),
        ),
      ),
      $._heredoc_document,
    ),

    _continued_heredoc_redirect: $ => seq(
      $._heredoc_opener,
      choice(
        $._continued_heredoc_redirect,
        field('operator', choice(LIST_OPERATOR, PIPE_OPERATOR)),
        seq($._heredoc_expression, field('operator', LIST_OPERATOR)),
        alias($._continued_heredoc_pipeline, $.pipeline),
        seq(
          optional($._heredoc_tail),
          repeat(seq(LIST_SEPARATOR, $._statement)),
          LIST_SEPARATOR,
          $._statement,
          field('operator', LIST_OPERATOR),
        ),
      ),
      $._heredoc_document,
    ),

    _heredoc_tail: $ => choice(
      alias($._heredoc_pipeline, $.pipeline),
      $._heredoc_expression,
    ),

    _heredoc_pipeline: $ => seq(PIPE_OPERATOR, $._statement),

    _continued_heredoc_pipeline: $ => seq(
      PIPE_OPERATOR,
      $._statement,
      LIST_OPERATOR,
    ),

    _heredoc_expression: $ => seq(
      field('operator', LIST_OPERATOR),
      field('right', $._statement),
    ),

    _heredoc_document: $ => seq(
      choice(SINGLE_HEREDOC_NEWLINE, NEWLINE),
      choice($.heredoc_body, alias($.simple_heredoc_body, $.heredoc_body)),
      $.heredoc_end,
    ),

    heredoc_body: $ => seq(
      $._heredoc_body_beginning,
      repeat(choice(
        $.expansion,
        $.simple_expansion,
        $._substitution,
        $.heredoc_content,
      )),
    ),

    herestring_redirect: $ => prec.left(seq(
      field('descriptor', optional($.file_descriptor)),
      alias($._herestring_arrow, '<<<'),
      $._literal,
    )),

    _redirect: $ => choice($.file_redirect, $.herestring_redirect),

    // Expressions

    _expression: $ => choice(
      $._literal,
      alias(tokenLiterals(1, '-'), $.word),
      $.unary_expression,
      $.ternary_expression,
      $.binary_expression,
      $.postfix_expression,
      $.parenthesized_expression,
    ),

    // https://tldp.org/LDP/abs/html/opprecedence.html
    binary_expression: $ => {
      const table = [
        [choice('+=', '-=', '*=', '/=', '%=', '**=', '<<=', '>>=', '&=', '^=', '|='), PREC.UPDATE],
        [choice('=', '=~'), PREC.EQUALITY],
        ['||', PREC.LOGICAL_OR],
        ['&&', PREC.LOGICAL_AND],
        ['|', PREC.BITWISE_OR],
        ['^', PREC.BITWISE_XOR],
        ['&', PREC.BITWISE_AND],
        [choice('==', '!='), PREC.EQUALITY],
        [choice('<', '>', '<=', '>=', '\\<', '\\>'), PREC.COMPARE],
        [choice(
          alias($.test_unary_operator, $.test_operator),
          alias($.test_binary_operator, $.test_operator),
        ), PREC.TEST],
        [choice('<<', '>>'), PREC.SHIFT],
        [choice('+', '-'), PREC.ADD],
        [choice('*', '/', '%'), PREC.MULTIPLY],
        ['**', PREC.EXPONENT],
      ];

      return choice(
        choice(...table.map(([operator, precedence]) => {
          // @ts-ignore
          return prec[operator === '**' ? 'right' : 'left'](precedence, seq(
            field('left', $._expression),
            // @ts-ignore
            field('operator', operator),
            field('right', $._expression),
          ));
        })),
        prec(PREC.EQUALITY, seq(
          field('left', $._expression),
          field('operator', choice('=', '=~')),
          field('right', alias($._regex_no_space, $.regex)),
        )),
        prec(PREC.EQUALITY, seq(
          field('left', $._expression),
          field('operator', choice('==', '!=')),
          field('right', $._extglob_blob),
        )),
      );
    },

    ternary_expression: $ => prec.left(PREC.TERNARY, seq(
      field('condition', $._expression),
      '?',
      field('consequence', $._expression),
      ':',
      field('alternative', $._expression),
    )),

    unary_expression: $ => choice(
      prec(PREC.PREFIX, seq(
        field('operator', tokenLiterals(1, '++', '--')),
        $._expression,
      )),
      prec(PREC.UNARY, seq(
        field('operator', tokenLiterals(1, '-', '+', '~')),
        $._expression,
      )),
      prec.right(PREC.UNARY, seq(
        field('operator', '!'),
        $._expression,
      )),
      prec.right(PREC.TEST, seq(
        field('operator', choice(
          alias($.test_unary_operator, $.test_operator),
          alias($.test_binary_operator, $.test_operator),
        )),
        $._expression,
      )),
    ),

    postfix_expression: $ => prec(PREC.POSTFIX, seq(
      $._expression,
      field('operator', choice('++', '--')),
    )),

    parenthesized_expression: $ => seq(
      '(',
      $._expression,
      ')',
    ),

    _test_expression: $ => choice(
      alias($._test_binary_expression, $.binary_expression),
      alias($._test_comparison_expression, $.binary_expression),
      alias($._test_unary_expression, $.unary_expression),
      alias($._test_parenthesized_expression, $.parenthesized_expression),
      $._test_literal,
    ),

    _test_binary_expression: $ => choice(
      prec.left(PREC.LOGICAL_OR, seq(
        field('left', $._test_expression),
        field('operator', '||'),
        field('right', $._test_expression),
      )),
      prec.left(PREC.LOGICAL_AND, seq(
        field('left', $._test_expression),
        field('operator', '&&'),
        field('right', $._test_expression),
      )),
    ),

    _test_comparison_expression: $ => choice(
      prec.left(PREC.EQUALITY, seq(
        field('left', $._test_literal),
        field('operator', choice('=', '==', '!=', '=~')),
        field('right', $._test_operand),
      )),
      prec.left(PREC.EQUALITY, seq(
        field('left', $._test_literal),
        field('operator', choice('=', '=~')),
        field('right', alias($._regex_no_space, $.regex)),
      )),
      prec.left(PREC.EQUALITY, seq(
        field('left', $._test_literal),
        field('operator', choice('==', '!=')),
        field('right', $._extglob_blob),
      )),
      prec.left(PREC.COMPARE, seq(
        field('left', $._test_literal),
        field('operator', choice('<', '>', '\\<', '\\>')),
        field('right', $._test_operand),
      )),
      prec.left(PREC.TEST, seq(
        field('left', $._test_literal),
        field('operator', alias($.test_binary_operator, $.test_operator)),
        field('right', $._test_operand),
      )),
    ),

    _test_unary_expression: $ => choice(
      prec.right(PREC.TEST_NEGATION, seq(
        field('operator', '!'),
        $._test_expression,
      )),
      prec.right(PREC.TEST, seq(
        field('operator', alias($.test_unary_operator, $.test_operator)),
        $._test_operand,
      )),
    ),

    _test_parenthesized_expression: $ => seq(
      '(',
      $._test_expression,
      ')',
    ),

    _test_operand: $ => choice(
      alias($._test_sign_expression, $.unary_expression),
      $._test_literal,
      alias(tokenLiterals(1, '-'), $.word),
      alias($.test_unary_operator, $.word),
      alias($.test_binary_operator, $.word),
    ),

    _test_sign_expression: $ => prec(PREC.UNARY, seq(
      field('operator', tokenLiterals(1, '-', '+')),
      $._test_literal,
    )),

    _test_literal: $ => choice(
      alias($._test_concatenation, $.concatenation),
      $._test_primary_expression,
      alias($._bare_dollar, '$'),
      alias(prec(-2, repeat1($._special_character)), $.word),
    ),

    _test_primary_expression: $ => choice(
      $.word,
      alias(token(prec(-9, '\\')), $.word),
      $.string,
      $.raw_string,
      $.translated_string,
      $.ansi_c_string,
      $.number,
      $.expansion,
      $.simple_expansion,
      $._substitution,
      $.process_substitution,
      $.brace_expression,
    ),

    _test_concatenation: $ => prec(-1, seq(
      choice(
        $._test_primary_expression,
        alias($._special_character, $.word),
        alias($._bare_dollar, '$'),
      ),
      repeat1(seq(
        $._concat,
        choice(
          $._test_primary_expression,
          alias($._special_character, $.word),
          alias($._comment_word, $.word),
          alias($._bare_dollar, '$'),
        ),
      )),
    )),

    // Literals

    _literal: $ => choice(
      $.concatenation,
      $._primary_expression,
      alias(prec(-2, repeat1($._special_character)), $.word),
    ),

    _primary_expression: $ => choice(
      $.word,
      // A lone backslash at EOF must lose to escapes and line continuations.
      alias(token(prec(-9, '\\')), $.word),
      alias($.test_unary_operator, $.word),
      alias($.test_binary_operator, $.word),
      $.string,
      $.raw_string,
      $.translated_string,
      $.ansi_c_string,
      $.number,
      $.expansion,
      $.simple_expansion,
      $._substitution,
      $.process_substitution,
      $.brace_expression,
    ),

    _substitution: $ => choice($.command_substitution, $.arithmetic_expansion),

    arithmetic_expansion: $ => choice(
      seq('$(', alias($._expansion_open, '('), $._arithmetic_body),
      seq('$[', $._arithmetic_expression, ']'),
    ),

    _arithmetic_body: $ => seq(
      optional(commaSep1($._arithmetic_expression)),
      choice('))', alias(token(seq(')', repeat1(/\\\r?\n/), ')')), '))')),
    ),

    brace_expression: $ => seq(
      alias($._brace_start, '{'),
      alias(token.immediate(/\d+/), $.number),
      token.immediate('..'),
      alias(token.immediate(/\d+/), $.number),
      token.immediate('}'),
    ),

    _arithmetic_expression: $ => prec(1, choice(
      $._arithmetic_literal,
      alias($._arithmetic_unary_expression, $.unary_expression),
      alias($._arithmetic_ternary_expression, $.ternary_expression),
      alias($._arithmetic_binary_expression, $.binary_expression),
      alias($._arithmetic_postfix_expression, $.postfix_expression),
      alias($._arithmetic_parenthesized_expression, $.parenthesized_expression),
      $._substitution,
    )),

    _arithmetic_literal: $ => prec(1, choice(
      $.number,
      $.subscript,
      $.simple_expansion,
      $.expansion,
      alias($._arithmetic_concatenation, $.concatenation),
      $._simple_variable_name,
      $.variable_name,
      $.string,
      $.raw_string,
    )),

    _arithmetic_concatenation: $ => seq(
      choice(
        $.number,
        $.simple_expansion,
        $.expansion,
        $._substitution,
        alias(choice('0x', '0X'), $.number),
      ),
      repeat1(choice(
        alias($._immediate_simple_expansion, $.simple_expansion),
        alias($._immediate_expansion, $.expansion),
        alias($._immediate_command_substitution, $.command_substitution),
        alias($._immediate_arithmetic_expansion, $.arithmetic_expansion),
        alias(token.immediate(/\d+/), $.number),
      )),
    ),

    _immediate_command_substitution: $ => choice(
      seq(token.immediate('$('), $._statements, ')'),
      seq(token.immediate('$('), field('redirect', $.file_redirect), ')'),
      prec(1, seq(token.immediate('`'), $._backtick_command)),
      seq(token.immediate('$`'), $._backtick_command),
    ),

    _immediate_arithmetic_expansion: $ => choice(
      seq(token.immediate('$('), alias($._expansion_open, '('), $._arithmetic_body),
      seq(token.immediate('$['), $._arithmetic_expression, ']'),
    ),

    _arithmetic_binary_expression: $ => {
      const table = [
        [choice('+=', '-=', '*=', '/=', '%=', '**=', '<<=', '>>=', '&=', '^=', '|='), PREC.UPDATE],
        [choice('=', '=~'), PREC.ASSIGN],
        ['||', PREC.LOGICAL_OR],
        ['&&', PREC.LOGICAL_AND],
        ['|', PREC.BITWISE_OR],
        ['^', PREC.BITWISE_XOR],
        ['&', PREC.BITWISE_AND],
        [choice('==', '!='), PREC.EQUALITY],
        [choice('<', '>', '<=', '>='), PREC.COMPARE],
        [choice('<<', '>>'), PREC.SHIFT],
        [choice('+', '-'), PREC.ADD],
        [choice('*', '/', '%'), PREC.MULTIPLY],
        ['**', PREC.EXPONENT],
      ];

      return choice(...table.map(([operator, precedence]) => {
        // @ts-ignore
        return prec.left(precedence, seq(
          field('left', $._arithmetic_expression),
          // @ts-ignore
          field('operator', operator),
          field('right', $._arithmetic_expression),
        ));
      }));
    },

    _arithmetic_ternary_expression: $ => prec.left(PREC.TERNARY, seq(
      field('condition', $._arithmetic_expression),
      '?',
      field('consequence', $._arithmetic_expression),
      ':',
      field('alternative', $._arithmetic_expression),
    )),

    _arithmetic_unary_expression: $ => choice(
      prec(PREC.PREFIX, seq(
        field('operator', tokenLiterals(1, '++', '--')),
        $._arithmetic_expression,
      )),
      prec(PREC.UNARY, seq(
        field('operator', tokenLiterals(1, '-', '+', '~')),
        $._arithmetic_expression,
      )),
      prec.right(PREC.UNARY, seq(
        field('operator', '!'),
        $._arithmetic_expression,
      )),
    ),

    _arithmetic_postfix_expression: $ => prec(PREC.POSTFIX, seq(
      $._arithmetic_expression,
      field('operator', choice('++', '--')),
    )),

    _arithmetic_parenthesized_expression: $ => seq(
      '(',
      $._arithmetic_expression,
      ')',
    ),


    concatenation: $ => prec(-1, seq(
      choice(
        $._primary_expression,
        alias($._special_character, $.word),
        alias($._bare_dollar, '$'),
      ),
      repeat1(seq(
        $._concat,
        choice(
          $._primary_expression,
          alias($._special_character, $.word),
          alias($._comment_word, $.word),
          alias($._bare_dollar, '$'),
        ),
      )),
    )),

    _special_character: _ => token(prec(-1, choice('{', '}', '[', ']'))),

    string: $ => seq(
      '"',
      repeat(seq(
        choice(
          seq(optional('$'), $.string_content),
          $.expansion,
          $.simple_expansion,
          $._substitution,
        ),
        optional($._concat),
      )),
      optional('$'),
      '"',
    ),

    string_content: _ => token(prec(-1, /([^"`$\\\r\n]|\\(.|\r?\n))+/)),

    translated_string: $ => seq('$', $.string),

    array: $ => seq(
      '(',
      repeat($._literal),
      ')',
    ),

    raw_string: _ => /'[^']*'/,

    ansi_c_string: _ => /\$'([^']|\\')*'/,

    number: $ => choice(
      /-?(0x)?[0-9]+(#[0-9A-Za-z@_]+)?/,
      seq(/-?(0x)?[0-9]+#/, choice(
        alias($._immediate_expansion, $.expansion),
        alias($._immediate_command_substitution, $.command_substitution),
        alias($._immediate_arithmetic_expansion, $.arithmetic_expansion),
        alias($._immediate_simple_expansion, $.simple_expansion),
      )),
    ),

    simple_expansion: $ => seq(
      '$',
      choice(
        $._simple_variable_name,
        $._multiline_variable_name,
        $._special_variable_name,
        $.variable_name,
        alias('!', $.special_variable_name),
        alias('#', $.special_variable_name),
      ),
    ),

    _immediate_simple_expansion: $ => seq(
      token.immediate('$'),
      choice(
        $._simple_variable_name,
        $._multiline_variable_name,
        $._special_variable_name,
        $.variable_name,
        alias('!', $.special_variable_name),
        alias('#', $.special_variable_name),
      ),
    ),

    string_expansion: $ => seq('$', $.string),

    _immediate_expansion: $ => seq(
      token.immediate('${'),
      optional($._expansion_body),
      '}',
    ),

    expansion: $ => seq(
      '${',
      optional($._expansion_body),
      '}',
    ),
    _expansion_body: $ => choice(
      // ${!##} ${!#}
      repeat1(field(
        'operator',
        choice(
          alias($._external_expansion_sym_hash, '#'),
          alias($._external_expansion_sym_bang, '!'),
          alias($._external_expansion_sym_equal, '='),
        ),
      )),
      seq(
        alias(choice($._external_expansion_sym_bang, $._external_expansion_sym_hash), $.special_variable_name),
        $._expansion_expression,
      ),
      seq(
        optional(field('operator', token.immediate('!'))),
        choice($.variable_name, $._simple_variable_name, $._special_variable_name, $.subscript),
        choice(
          $._expansion_expression,
          $._expansion_regex,
          $._expansion_regex_replacement,
          $._expansion_regex_removal,
          $._expansion_max_length,
          $._expansion_operator,
        ),
      ),
      seq(
        field('operator', token.immediate('!')),
        choice($._simple_variable_name, $.variable_name),
        optional(field('operator', choice(
          token.immediate('@'),
          token.immediate('*'),
        ))),
      ),
      seq(
        optional(field('operator', immediateLiterals('#', '!', '='))),
        choice(
          $.subscript,
          $._simple_variable_name,
          $._special_variable_name,
          $._substitution,
        ),
        repeat(field(
          'operator',
          choice(
            alias($._external_expansion_sym_hash, '#'),
            alias($._external_expansion_sym_bang, '!'),
            alias($._external_expansion_sym_equal, '='),
          ),
        )),
      ),
    ),

    _expansion_expression: $ => prec(1, seq(
      field('operator', immediateLiterals('=', ':=', '-', ':-', '+', ':+', '?', ':?')),
      optional(seq(
        choice(
          alias($._concatenation_in_expansion, $.concatenation),
          $._substitution,
          $.word,
          $.expansion,
          $.simple_expansion,
          $.array,
          $.string,
          $.raw_string,
          $.ansi_c_string,
          alias($._expansion_word, $.word),
        ),
      )),
    )),

    _expansion_regex: $ => seq(
      field('operator', choice('#', alias($._immediate_double_hash, '##'), '%', '%%')),
      repeat(choice(
        $.regex,
        alias(')', $.regex),
        $.string,
        $.raw_string,
        alias(/\s+/, $.regex),
      )),
    ),

    _expansion_regex_replacement: $ => seq(
      field('operator', choice('/', '//', '/#', '/%')),
      optional(choice(
        alias($._regex_no_slash, $.regex),
        $.string,
        $.raw_string,
        $._substitution,
        seq(choice($.string, $.raw_string), alias($._regex_no_slash, $.regex)),
      )),
      // This can be elided
      optional(seq(
        field('operator', '/'),
        optional(seq(
          choice(
            $._primary_expression,
            alias(prec(-2, repeat1($._special_character)), $.word),
            seq($._substitution, alias($._expansion_word, $.word)),
            alias($._expansion_word, $.word),
            alias($._concatenation_in_expansion, $.concatenation),
            $.array,
          ),
          field('operator', optional('/')),
        )),
      )),
    ),

    _expansion_regex_removal: $ => seq(
      field('operator', choice(',', ',,', '^', '^^')),
      optional($.regex),
    ),

    _expansion_max_length: $ => seq(
      field('operator', ':'),
      optional(choice($._arithmetic_expression, NEWLINE)),
      optional(seq(
        field('operator', ':'),
        optional(choice($._arithmetic_expression, NEWLINE)),
      )),
    ),

    _expansion_operator: _ => seq(
      field('operator', token.immediate('@')),
      field('operator', immediateLiterals('U', 'u', 'L', 'Q', 'E', 'P', 'A', 'K', 'a', 'k')),
    ),

    _concatenation_in_expansion: $ => prec(-2, seq(
      choice(
        $.word,
        $.variable_name,
        $.simple_expansion,
        $.expansion,
        $.string,
        $.raw_string,
        $.ansi_c_string,
        $._substitution,
        alias($._expansion_word, $.word),
        $.array,
        $.process_substitution,
      ),
      repeat1(seq(
        $._concat,
        choice(
          $.word,
          $.variable_name,
          $.simple_expansion,
          $.expansion,
          $.string,
          $.raw_string,
          $.ansi_c_string,
          $._substitution,
          alias($._expansion_word, $.word),
          $.array,
          $.process_substitution,
        ),
      )),
    )),

    command_substitution: $ => choice(
      seq('$(', $._statements, ')'),
      seq('$(', field('redirect', $.file_redirect), ')'),
      prec(1, seq('`', $._backtick_command)),
      seq('$`', $._backtick_command),
    ),

    _backtick_command: $ => prec.dynamic(1, seq(
      $._enter_backticks,
      optional($._backtick_body),
      '`',
      $._leave_backticks,
    )),

    _backtick_body: $ => choice(
      $._statements,
      seq(
        alias(token(prec(-9, /#([^`\\\r\n]|\\.)*/)), $.comment),
        optional($._statements),
      ),
    ),

    process_substitution: $ => seq(
      choice('<(', '>('),
      $._statements,
      ')',
    ),

    _extglob_blob: $ => seq(
      $.extglob_pattern,
      repeat(seq(
        $._concat,
        choice(
          $.extglob_pattern,
          $.word,
          $.string,
          $.raw_string,
          $.ansi_c_string,
          $.simple_expansion,
          $.expansion,
          $._substitution,
        ),
      )),
    ),

    _line_continuation: _ => /\\\r?\n/,

    comment: _ => token(prec(-10, /#.*/)),

    _comment_word: _ => token(prec(-8, seq(
      choice(
        noneOf(...SPECIAL_CHARACTERS),
        ESCAPED_CHARACTER,
      ),
      repeat(WORD_CHARACTER),
    ))),

    _simple_variable_name: $ => alias(/\w+/, $.variable_name),
    _multiline_variable_name: $ => alias(
      token(prec(-1, /(\w|\\\r?\n)+/)),
      $.variable_name,
    ),

    _special_variable_name: $ => alias(choice('*', '@', '?', '!', '#', '-', '$', '_'), $.special_variable_name),

    word: _ => token(seq(
      choice(
        seq(choice('[[', '{'), '='),
        noneOf('#', ...SPECIAL_CHARACTERS),
        ESCAPED_CHARACTER,
      ),
      repeat(WORD_CHARACTER),
    )),

    _c_terminator: _ => choice(';', NEWLINE, '&'),
    _terminator: _ => choice(';', ';;', NEWLINE, '&'),
  },
});

/**
 * Returns a regular expression that matches any character except the ones
 * provided.
 *
 * @param  {...string} characters
 *
 * @returns {RegExp}
 */
function noneOf(...characters) {
  const negatedString = characters.map(c => c == '\\' ? '\\\\' : c).join('');
  return new RegExp('[^' + negatedString + ']');
}

/**
 * Creates a rule to optionally match one or more of the rules separated by a comma
 *
 * @param {RuleOrLiteral} rule
 *
 * @returns {ChoiceRule}
 */
function commaSep(rule) {
  return optional(commaSep1(rule));
}

/**
 * Creates a rule to match one or more of the rules separated by a comma
 *
 * @param {RuleOrLiteral} rule
 *
 * @returns {SeqRule}
 */
function commaSep1(rule) {
  return seq(rule, repeat(seq(',', rule)));
}

/**
 *
 * Turns a list of rules into a choice of immediate rule
 *
 * @param {(RegExp | string)[]} literals
 *
 * @returns {ChoiceRule}
 */
function immediateLiterals(...literals) {
  return choice(...literals.map(l => token.immediate(l)));
}

/**
 *
 * Turns a list of rules into a choice of aliased token rules
 *
 * @param {number} precedence
 *
 * @param {(RegExp | string)[]} literals
 *
 * @returns {ChoiceRule}
 */
function tokenLiterals(precedence, ...literals) {
  return choice(...literals.map(l => token(prec(precedence, l))));
}
