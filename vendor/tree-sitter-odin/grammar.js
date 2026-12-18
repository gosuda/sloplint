/**
 * @file Odin grammar for tree-sitter
 * @author Amaan Qureshi <amaanq12@gmail.com>
 * @license MIT
 * @see {@link https://odin-lang.org|Official website}
 * @see {@link https://odin-lang.org/docs/overview|Official documentation}
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

const PREC = {
  PARENTHESES: -1,
  ASSIGNMENT: 1,
  TERNARY: 2,
  LOGICAL_OR: 3,
  LOGICAL_AND: 4,
  COMPARE: 5,
  EQUALITY: 6,
  BITWISE_OR: 7,
  BITWISE_XOR: 8,
  BITWISE_AND: 9,
  BITWISE_AND_NOT: 10,
  SHIFT: 11,
  ADD: 12,
  MULTIPLY: 13,
  CAST: 14,
  IN: 15,
  UNARY: 16,
  CALL: 17,
  MEMBER: 18,
  MATRIX: 19,
  VARIADIC: 20,
};

module.exports = grammar({
  name: 'odin',

  conflicts: $ => [
    // because of optional($.tag)
    [$.array_type],
    // lol: size_of(Map_Cell(T){}.data) / size_of(T) when size_of(T) > 0 else 1
    [$._expression_no_tag, $.struct],
    [$.literal, $._matrix_operand],
    [$.call_expression, $._matrix_call],
    [$.call_expression, $.cast_expression, $._matrix_call],
    [$.call_expression, $.parenthesized_expression, $._matrix_call],
    [$._expression_no_tag, $._matrix_operand],
    [$._expression_no_tag, $.struct, $._matrix_operand],
    [$._expression_no_tag, $._inferred_name],
    [$.literal, $._inferred_name],
    // `do` bodies that consume their `;` may continue with an else clause;
    // the parser keeps both readings until the next clause decides
    [$.statement, $._terminated_statement],
    [$._terminated_statement, $._expression_no_tag],
    [$._if_continuation],
    [$._when_continuation],
    [$._if_continued_head, $._closed_if],
    [$._when_continued_head, $._closed_when],
    [$._terminated_else_if, $._do_statement],
    [$._terminated_else_when, $._do_statement],
    [$.else_when_clause, $._block_else_when],
    [$._closed_body, $.when_statement],
    [$._if_body, $._closed_body],
    [$._if_body, $._closed_body, $._closed_if],
    [$._closed_body, $.when_statement, $._closed_when],
    [$._continued_body, $._closed_body, $._closed_if],
    [$._closed_body, $._open_when, $._closed_when],
    [$._closed_body, $._do_statement],
    [$._if_continued_head, $._closed_if, $._do_statement],
    [$._when_continued_head, $._closed_when, $._do_statement],
    [$._terminated_else, $._do_statement],
    // `#simd[N]T` is both a type and an expression-position operand
    [$.simd_type, $.polymorphic_type],
    [$.simd_type, $.specialized_type],
    [$.simd_type, $.struct],
    // `#soa[N]T` / `#soa[]T` — same type-vs-expression ambiguity as #simd
    [$.soa_type, $.polymorphic_type],
    [$.soa_type, $.specialized_type],
    // `tag(args)` at declaration scope vs a call on a tag expression
    [$.tag_call, $.call_expression],
    // `X :: union #tag {..}` — container declaration vs an anonymous
    // container type heading a literal
    [$.union_declaration, $.union_type],
    // `struct{ a, b: T }` — field-name list vs member list shares a prefix
    [$.field, $.struct_member],
    // `#tag matrix[..]{..}` — a tag may lead a literal vs tag as expression
    [$.const_declaration, $.literal],
    // `#partial #sparse [T]{..}` — stacked tags make the prefix ambiguous
    [$.struct],
    // `#tag (expr)` operand vs a parenthesized type after a tag
    [$.type, $._tag_operand],
    [$._expression_no_tag, $.type, $.struct],
    [$._expression_no_tag, $.type],
    [$._expression_no_tag, $._procedure_type],
    // `x := proc(){}, ..` — proc literal in a `:=` RHS list vs expression
    [$.variable_declaration, $._expression_no_tag],
    [$.defer_statement, $._expression_no_tag],
    [$._expression_no_tag, $.call_expression],
    [$.assignment_statement, $._expression_no_tag],
    [$.tagged_call_expression, $._expression_no_tag],
    // `X :: #tag ^T` — tag-prefixed type in a const RHS vs tag as expression
    // operand followed by postfix `^`
    [$.const_declaration, $._expression_no_tag],
    // `#tag when ...` inside a block — tag leading a statement vs tag as an
    // expression operand
    [$.block, $._expression_no_tag],
    // `case: #tag when ...` — tag as case body expression vs tagged statement
    [$.switch_case, $._expression_no_tag],
  ],

  externals: $ => [
    $._newline,
    $._backslash,
    $._nl_comma,
    $.float,
    $.block_comment,
    '{',
    '"',
  ],

  extras: $ => [
    $.comment,
    $.block_comment,
    /\s/,
    $._backslash,
  ],

  supertypes: $ => [
    $.declaration,
    $.expression,
    $.literal,
    $.statement,
  ],

  reserved: {
    global: _ => [],
    inferred: _ => [
      'asm', 'auto_cast', 'bit_field', 'bit_set', 'break', 'case', 'cast', 'context', 'continue',
      'defer', 'distinct', 'do', 'dynamic', 'else', 'enum', 'fallthrough',
      'for', 'foreign', 'if', 'import', 'in', 'map', 'matrix', 'not_in',
      'or_break', 'or_continue', 'or_else', 'or_return', 'package', 'proc',
      'return', 'struct', 'switch', 'transmute', 'typeid', 'union', 'using', 'when', 'where',
    ],
  },

  word: $ => $.identifier,

  rules: {
    source_file: $ => seq(repeat(seq($.declaration, $._separator)), optional($.declaration)),

    block: $ => prec(2, seq(
      '{',
      sep(seq(optional($.tag), $.statement), $._separator),
      '}',
    )),

    tagged_block: $ => seq($.tag, $.block),

    declaration: $ => choice(
      $.build_tag,
      $.tag_call,
      $.package_declaration,
      $.import_declaration,
      $.procedure_declaration,
      $.overloaded_procedure_declaration,
      $.struct_declaration,
      $.enum_declaration,
      $.union_declaration,
      $.bit_field_declaration,
      $.variable_declaration,
      $.var_declaration,
      $.const_declaration,
      $.const_type_declaration,
      $.foreign_block,
      $.when_statement,
      $._expression_no_tag,
      $.shebang,
    ),

    // `#!/usr/bin/env -S odin-run` on line 1 of scripts
    shebang: _ => token(seq('#!', /[^\r\n]*/)),

    build_tag: $ => seq('#+', /.+/),

    // File-scope directives: `#assert(expr[, msg])`, `#config(name, default)`.
    tag_call: $ => seq(
      $.tag,
      '(',
      commaSep1($.expression),
      optional(','),
      ')',
    ),

    package_declaration: $ => seq('package', $.identifier),

    import_declaration: $ => seq(
      optional($.attributes),
      optional('foreign'),
      'import',
      optional(field('alias', $.identifier)),
      choice(
        $.string,
        seq(
          '{',
          commaSep1(choice(
            $.string,
            $.identifier,
            // `{ "a.so" when COND else "b.so" }` — conditional entries
            seq(
              choice($.string, $.identifier),
              'when',
              $.expression,
              'else',
              choice($.string, $.identifier),
            ),
          )),
          optional(','),
          '}',
        ),
      ),
    ),

    procedure_declaration: $ => prec(1, seq(
      optional($.attributes),
      $.expression,
      '::',
      // `X :: inline proc(..)` / `X :: #force_inline proc(..)`
      repeat(choice('inline', $.tag)),
      $.procedure,
    )),
    procedure: $ => prec.right(seq(
      'proc',
      optional($.calling_convention),
      $.parameters,
      optional(seq(
        '->',
        optional($.tag),
        choice($.type, $.named_type),
        optional($.tag),
      )),
      optional($.where_clause),
      optional($.tag),
      optional(choice($.block, $.uninitialized)),
    )),

    where_clause: $ => prec.right(seq('where', commaSep1(prec.right($.expression)))),

    calling_convention: _ => choice(
      '"odin"',
      '"contextless"',
      '"stdcall"',
      '"std"',
      '"cdecl"',
      '"c"',
      '"fastcall"',
      '"fast"',
      '"none"',
      '"system"',
    ),

    overloaded_procedure_declaration: $ => seq(
      optional($.attributes),
      $.expression,
      '::',
      'proc',
      '{',
      optional(seq(
        commaSep1($.expression),
        optional(','),
      )),
      '}',
    ),

    struct_declaration: $ => seq(
      optional($.attributes),
      $.expression,
      '::',
      'struct',
      optional($.polymorphic_parameters),
      repeat(seq($.tag, optional($._tag_operand))), // #align 16, #align (16)
      optional($.where_clause),
      '{',
      optional(seq(
        commaSep1($.field),
        optional(','),
      )),
      '}',
    ),

    enum_declaration: $ => seq(
      optional($.attributes),
      optional('using'),
      $.expression,
      '::',
      'enum',
      optional($.type),
      '{',
      optional(seq(
        commaSep1(seq($.identifier, optional(seq('=', $.expression)))),
        optional(','),
      )),
      '}',
    ),

    union_declaration: $ => seq(
      optional($.attributes),
      $.expression,
      '::',
      'union',
      optional($.polymorphic_parameters),
      repeat(seq($.tag, optional($._tag_operand))), // union #align 16, #align (16)
      '{',
      optional(seq(
        commaSep1($.type),
        optional(','),
      )),
      '}',
    ),

    bit_field_declaration: $ => seq(
      optional($.attributes),
      $.expression,
      '::',
      'bit_field',
      $.type,
      '{',
      optional(seq(
        commaSep1(seq($.identifier, ':', $.type, '|', $.expression)),
        optional(','),
      )),
      '}',
    ),

    variable_declaration: $ => seq(
      optional($.attributes),
      commaSep1($.expression),
      ':=',
      commaSep1(choice($.expression, $.procedure)),
      optional(','),
    ),

    const_declaration: $ => seq(
      optional($.attributes),
      commaSep1($.expression),
      '::',
      optional($.tag),
      commaSep1(
        choice(
          $.expression,
          seq('#type', $.type),
          // `#row_major matrix[..]T{..}` — a tag may lead a literal
          seq($.tag, $.matrix),
          $.array_type,
          $.bit_set_type,
          $.pointer_type,
        ),
      ),
      // `X :: [N]u8 when COND else [M]u8` — a `when`/`else` picks the value
      optional(seq(
        'when',
        $.expression,
        'else',
        choice($.expression, $.array_type, $.pointer_type, $._procedure_type),
      )),
    ),

    const_type_declaration: $ => prec(1, seq(
      optional($.attributes),
      $.expression,
      ':',
      $.type,
      ':',
      $.expression,
    )),

    foreign_block: $ => seq(
      optional($.attributes),
      'foreign',
      optional($.identifier),
      $.block,
    ),

    attributes: $ => repeat1($.attribute),

    attribute: $ => seq(
      '@',
      choice(
        $.identifier,
        seq(
          '(',
          commaSep1(seq($.identifier, optional(seq('=', $.expression)))),
          optional(','),
          ')',
        ),
      ),
    ),

    parameters: $ => seq(
      '(',
      optional(seq(
        commaSep1(choice($.parameter, $.default_parameter)),
        optional(','),
      )),
      ')',
    ),
    parameter: $ => prec.right(seq(
      commaSep1($._param_header),
      optional($._param_type),
    )),
    _param_header: $ => seq(
      optional($.tag),
      optional('using'),
      optional(choice('auto_cast', 'no_alias', 'no_broadcast')),
      optional('$'),
      choice(
        $.identifier,
        $.variadic_type,
        $.array_type,
        $.pointer_type,
        $.field_type,
        $._procedure_type,
      ),
    ),
    _param_type: $ => seq(
      ':',
      optional($.tag),
      $.type,
      optional($.identifier),
      optional(seq('=', $.expression)),
    ),


    default_parameter: $ => seq(
      optional($.tag),
      optional('using'),
      optional(choice('auto_cast', 'no_alias', 'no_broadcast')),
      $.identifier,
      ':=',
      $.expression,
    ),

    polymorphic_parameters: $ => seq(
      '(',
      commaSep1(seq(
        commaSep1(seq(optional('$'), $.identifier)),
        ':',
        $.type,
      )),
      ')',
    ),

    field: $ => prec.right(seq(
      commaSep1(seq(optional($.tag), optional('using'), $.identifier)),
      ':',
      optional($.tag),
      $.type,
      optional(seq('=', $.expression)),
      optional($.string),
    )),

    statement: $ => prec(1, choice(
      $.procedure_declaration,
      $.overloaded_procedure_declaration,
      $.struct_declaration,
      $.enum_declaration,
      $.union_declaration,
      $.bit_field_declaration,
      $.const_declaration,
      $.import_declaration,
      $.assignment_statement,
      $.update_statement,
      $.if_statement,
      $.when_statement,
      $.for_statement,
      $.switch_statement,
      $.defer_statement,
      $.break_statement,
      $.continue_statement,
      $.fallthrough_statement,
      $.label_statement,
      $.using_statement,
      $.return_statement,
      $._expression_no_tag,
      $.var_declaration,
      $.foreign_block,
      $.tagged_block,
      $.partial_switch_statement,
      $.block,
    )),

    // `#partial switch` opts a switch into non-exhaustive matching. `#partial`
    // is a dedicated token for struct literals, so a plain `tag` slot cannot
    // see it.
    partial_switch_statement: $ => seq(
      '#partial',
      // `#partial label: switch` — a label may sit between tag and switch
      optional(seq($.expression, ':')),
      $.switch_statement,
    ),

    assignment_statement: $ => prec(PREC.ASSIGNMENT, seq(
      optional(seq($.attributes, optional($.tag))),
      commaSep1($.expression),
      choice('=', ':='),
      optional($.tag),
      commaSep1(choice($.expression, $.procedure)),
    )),

    update_statement: $ => seq(
      commaSep1($.expression),
      choice('+=', '-=', '*=', '/=', '%=', '&=', '|=', '^=', '<<=', '>>=', '||=', '&&=', '&~='),
      commaSep1($.expression),
    ),

    if_statement: $ => choice(
      prec.right(seq($._if_header, $._if_body, repeat($.else_if_clause), optional($.else_clause))),
      $._continued_if,
    ),

    _do_separator: $ => choice($._separator, /\n/),

    _continued_if: $ => prec.dynamic(1, seq($._if_header, $._if_continued_head, $._do_separator, $._if_continuation)),

    // An if inside a continuation: like Odin, no `do` takes a bare block
    _open_if: $ => choice(
      prec.right(seq(
        $._if_header,
        $._continued_body,
        repeat(alias($._continued_else_if, $.else_if_clause)),
        optional(alias($._continued_else, $.else_clause)),
      )),
      $._continued_if,
    ),

    _if_header: $ => seq(
      'if',
      optional(seq(
        optional(field('initializer', choice($.assignment_statement, $.update_statement, $.var_declaration))),
        ';',
      )),
      optional($.tag),
      field('condition', $.expression),
    ),

    _if_body: $ => choice(
      field('consequence', $.block),
      seq('do', field('consequence', $.statement)),
    ),

    _if_continued_head: $ => choice(
      seq('do', field('consequence', $._terminated_statement)),
      seq($._closed_body, repeat(alias($._continued_else_if, $.else_if_clause)), alias($._terminated_else_if, $.else_if_clause)),
    ),

    _if_continuation: $ => choice(
      prec.dynamic(1, seq(
        repeat(alias($._continued_else_if, $.else_if_clause)),
        alias($._terminated_else_if, $.else_if_clause),
        $._do_separator,
        $._if_continuation,
      )),
      seq(repeat(alias($._continued_else_if, $.else_if_clause)), alias($._continued_else, $.else_clause)),
      repeat1(alias($._continued_else_if, $.else_if_clause)),
    ),

    _else_if_header: $ => seq(
      'else',
      'if',
      optional(seq(
        optional(field('initializer', $.assignment_statement)),
        ';',
      )),
      field('condition', $.expression),
    ),

    else_if_clause: $ => seq($._else_if_header, $._if_body),

    else_clause: $ => seq('else', $._if_body),

    _continued_else_if: $ => seq($._else_if_header, $._continued_body),

    _terminated_else_if: $ => seq($._else_if_header, 'do', field('consequence', $._terminated_statement)),

    _block_else_if: $ => seq($._else_if_header, field('consequence', $.block)),

    _continued_else: $ => seq('else', $._continued_body),

    _terminated_else: $ => seq('else', 'do', field('consequence', $._terminated_statement)),

    _continued_body: $ => choice(
      field('consequence', $.block),
      seq('do', field('consequence', $._do_statement)),
    ),

    // A first body that an else chain may follow on the same line
    _closed_body: $ => choice(
      field('consequence', $.block),
      seq('do', field('consequence', $._terminated_statement)),
    ),

    // An if that already took its final `else do` statement; as a do body it
    // consumes the `;` that follows, so a later else belongs to the outer one
    _closed_if: $ => prec.dynamic(1, seq(
      $._if_header,
      choice(seq('do', field('consequence', $._terminated_statement), $._do_separator), field('consequence', $.block)),
      repeat(choice(
        seq(alias($._terminated_else_if, $.else_if_clause), $._do_separator),
        alias($._block_else_if, $.else_if_clause),
      )),
      alias($._terminated_else, $.else_clause),
    )),

    when_statement: $ => prec.right(seq(
      'when',
      $.expression,
      choice(
        seq(
          choice($.block, seq('do', $.statement)),
          repeat($.else_when_clause),
          optional($.else_clause),
        ),
        $._continued_when,
      ),
    )),

    _continued_when: $ => prec.dynamic(1, seq($._when_continued_head, $._do_separator, $._when_continuation)),

    _open_when: $ => prec.right(seq(
      'when',
      $.expression,
      choice(
        seq(
          choice($.block, seq('do', $._do_statement)),
          repeat($.else_when_clause),
          optional(alias($._continued_else, $.else_clause)),
        ),
        $._continued_when,
      ),
    )),

    _when_continued_head: $ => choice(
      seq('do', $._terminated_statement),
      seq(
        $._closed_body,
        repeat($.else_when_clause),
        alias($._terminated_else_when, $.else_when_clause),
      ),
    ),

    _when_continuation: $ => choice(
      prec.dynamic(1, seq(
        repeat($.else_when_clause),
        alias($._terminated_else_when, $.else_when_clause),
        $._do_separator,
        $._when_continuation,
      )),
      seq(repeat($.else_when_clause), alias($._continued_else, $.else_clause)),
      repeat1($.else_when_clause),
    ),

    else_when_clause: $ => seq(
      'else',
      'when',
      $.expression,
      choice($.block, seq('do', $._do_statement)),
    ),

    _terminated_else_when: $ => seq('else', 'when', $.expression, 'do', $._terminated_statement),

    _block_else_when: $ => seq('else', 'when', $.expression, $.block),

    _closed_when: $ => prec.dynamic(1, seq(
      'when',
      $.expression,
      choice(seq('do', $._terminated_statement, $._do_separator), $.block),
      repeat(choice(
        seq(alias($._terminated_else_when, $.else_when_clause), $._do_separator),
        alias($._block_else_when, $.else_when_clause),
      )),
      alias($._terminated_else, $.else_clause),
    )),

    // A do body after which Odin consumes the `;` itself and leaves no
    // conditional open, so `; else` continues the enclosing statement.
    _terminated_statement: $ => choice(
      $.call_expression,
      $.selector_call_expression,
      $.tagged_call_expression,
      $.or_return_expression,
      $.or_break_expression,
      $.or_continue_expression,
      // the same precedence as `statement`, so both readings stay live
      prec(1, choice(
        $.assignment_statement,
        $.update_statement,
        $.var_declaration,
        $.overloaded_procedure_declaration,
        $.struct_declaration,
        $.enum_declaration,
        $.union_declaration,
        $.bit_field_declaration,
        $.const_declaration,
        $.import_declaration,
        $.using_statement,
        $.return_statement,
        $.break_statement,
        $.continue_statement,
        $.fallthrough_statement,
        alias($._terminated_defer, $.defer_statement),
        alias($._terminated_for, $.for_statement),
        alias($._closed_if, $.if_statement),
        alias($._closed_when, $.when_statement),
        alias($._terminated_label, $.label_statement),
      )),
    ),

    _terminated_defer: $ => seq('defer', $._terminated_statement),

    _terminated_for: $ => seq('for', forHeader($), 'do', field('consequence', $._terminated_statement)),

    // The final do body after a continuation: Odin rejects a bare block here
    _do_statement: $ => choice(
      $._terminated_statement,
      $._open_control,
      alias($._open_defer, $.defer_statement),
    ),

    _open_control: $ => choice(
      alias($._open_if, $.if_statement),
      alias($._open_when, $.when_statement),
      $.switch_statement,
      $.partial_switch_statement,
      alias($._block_for, $.for_statement),
      alias($._open_for, $.for_statement),
      alias($._open_label, $.label_statement),
    ),

    _terminated_label: $ => seq($.expression, ':', choice(
      alias($._terminated_for, $.for_statement),
      alias($._closed_if, $.if_statement),
    )),

    _open_label: $ => seq($.expression, ':', choice(
      alias($._open_if, $.if_statement),
      $.switch_statement,
      $.partial_switch_statement,
      alias($._block_for, $.for_statement),
      alias($._open_for, $.for_statement),
    )),

    _open_defer: $ => seq('defer', choice($.block, $._open_control)),

    _open_for: $ => seq('for', forHeader($), 'do', field('consequence', choice(
      $._open_control,
      alias($._open_defer, $.defer_statement),
    ))),

    _block_for: $ => seq('for', forHeader($), field('consequence', $.block)),

    for_statement: $ => seq(
      'for',
      forHeader($),
      field('consequence', choice($.block, seq('do', $.statement))),
    ),

    _for_in_expression: $ => seq(
      commaSep($.expression),
      'in',
      $.expression,
    ),

    _simple_assignment_statement: $ => seq(
      optional($.attributes),
      commaSep1($.expression),
      choice('=', ':='),
      commaSep1(choice($.expression)),
    ),

    switch_statement: $ => seq(
      'switch',
      optional(seq(
        optional('in'),
        field('condition', choice(
          $.expression,
          seq($.assignment_statement, $._separator, optional($.expression)),
        )),
      )),
      '{',
      repeat($.switch_case),
      '}',
    ),

    switch_case: $ => seq(
      'case',
      commaSep(field('condition', choice($.expression, $.array_type, $.pointer_type))),
      ':',
      sep(seq(optional($.tag), $.statement), $._separator),
    ),

    // `defer proc(...) { ... }` defers an anonymous procedure, optionally
    // called immediately as `defer proc(...) { ... }(args)`.
    defer_statement: $ => seq(
      'defer',
      choice(
        $.statement,
        $.procedure,
        seq(
          $.procedure,
          '(',
          optional(seq(commaSep1($.expression), optional(','))),
          ')',
        ),
      ),
    ),

    break_statement: $ => seq('break', optional($.identifier)),

    continue_statement: $ => seq('continue', optional($.identifier)),

    fallthrough_statement: _ => 'fallthrough',

    var_declaration: $ => prec.right(seq(
      optional($.attributes),
      choice(
        seq(
          commaSep1($.expression),
          ':',
          optional($.tag),
          $.type,
          optional(seq(choice('=', ':'), commaSep1($.expression))),
        ),
        prec.dynamic(-1, seq(
          $._inferred_name,
          choice(
            seq(':', '=', $._inferred_value),
            seq(
              ',', commaSep1($._inferred_name), ':', '=',
              choice(
                seq($._inferred_value, ',', commaSep1($._inferred_value)),
                $._inferred_results,
              ),
            ),
          ),
        )),
      ),
    )),

    _inferred_name: $ => choice(
      reserved('inferred', $.identifier),
      alias($.boolean, $.identifier),
      alias($.nil, $.identifier),
    ),

    _inferred_value: $ => choice($._expression_no_tag, $.tagged_call_expression),

    _inferred_results: $ => choice(
      $.call_expression,
      $.selector_call_expression,
      $.tagged_call_expression,
      $.index_expression,
      $.member_expression,
      $.parenthesized_expression,
      alias($._inferred_expansion, $.unary_expression),
      $.or_return_expression,
      $.or_break_expression,
      $.or_continue_expression,
      alias($._inferred_fallback, $.binary_expression),
      alias($._inferred_cast, $.cast_expression),
    ),

    _inferred_fallback: $ => prec.left(PREC.LOGICAL_OR, seq(
      field('left', $.expression),
      field('operator', 'or_else'),
      field('right', $._inferred_results),
    )),

    _inferred_cast: $ => prec.left(PREC.CAST, seq('auto_cast', $._inferred_results)),

    _inferred_expansion: $ => prec.right(PREC.UNARY, seq(
      field('operator', '**'),
      field('argument', $.expression),
    )),

    return_statement: $ => prec.right(1, seq(
      'return',
      optional($.tag),
      optional(seq(
        commaExternalSep1(choice($.expression, $._procedure_type), $),
        optional(','),
      )),
    )),

    label_statement: $ => seq(
      $.expression,
      ':',
      choice($.if_statement, $.for_statement, $.switch_statement, $.partial_switch_statement, $.block),
    ),

    // `using strings, fmt` — several names may be bound in one statement
    using_statement: $ => seq(
      'using',
      choice(
        commaSep1($.expression),
        // `using state := get(..)` — the modifier may prefix a declaration
        $.var_declaration,
        $.assignment_statement,
      ),
    ),

    expression: $ => prec.left(choice(
      $._expression_no_tag,
      $.tagged_call_expression,
      '?',
    )),

    // `#force_inline call(..)` — a directive may lead a call operand
    tagged_call_expression: $ => seq($.tag, choice($.call_expression, $.selector_call_expression)),

    _expression_no_tag: $ => choice(
      alias($._value_directive, $.tag),
      $.tag,
      $.unary_expression,
      $.binary_expression,
      $.ternary_expression,
      $.call_expression,
      $.selector_call_expression,
      $.member_expression,
      $.procedure,
      $.index_expression,
      $.slice_expression,
      $.range_expression,
      $.cast_expression,
      $.parenthesized_expression,
      $.in_expression,
      $.variadic_expression,
      $.or_return_expression,
      $.or_continue_expression,
      $.or_break_expression,
      $.identifier,
      alias('asm', $.identifier),
      alias('context', $.identifier),
      alias('typeid', $.identifier),
      $.address,
      $.map_type,
      $.distinct_type,
      $.matrix_type,
      $.simd_type,
      $.literal,
    ),

    unary_expression: $ => prec.right(PREC.UNARY, seq(
      field('operator', choice('+', '-', '~', '!', '&', '**')),
      field('argument', $.expression),
    )),

    binary_expression: $ => {
      const table = [
        ['||', PREC.LOGICAL_OR],
        ['or_else', PREC.LOGICAL_OR],
        ['&&', PREC.LOGICAL_AND],
        ['>', PREC.COMPARE],
        ['>=', PREC.COMPARE],
        ['<=', PREC.COMPARE],
        ['<', PREC.COMPARE],
        ['==', PREC.EQUALITY],
        ['!=', PREC.EQUALITY],
        ['~=', PREC.EQUALITY],
        ['|', PREC.BITWISE_OR],
        ['~', PREC.BITWISE_XOR],
        ['&', PREC.BITWISE_AND],
        ['&~', PREC.BITWISE_AND_NOT],
        ['<<', PREC.SHIFT],
        ['>>', PREC.SHIFT],
        ['+', PREC.ADD],
        ['-', PREC.ADD],
        ['*', PREC.MULTIPLY],
        ['/', PREC.MULTIPLY],
        ['%', PREC.MULTIPLY],
        ['%%', PREC.MULTIPLY],
      ];

      return choice(...table.map(([operator, precedence]) => {
        return prec.left(precedence, seq(
          field('left', $.expression),
          // @ts-ignore
          field('operator', operator),
          field('right', $.expression),
        ));
      }));
    },

    ternary_expression: $ => prec.right(seq(
      field('condition', choice($._expression_no_tag, $.struct)),
      choice(
        prec(PREC.TERNARY, seq(
          '?',
          field('consequence', $.expression),
          ':',
          field('alternative', $.expression),
        )),
        seq(
          choice('if', 'when'),
          field('consequence', $.expression),
          'else',
          field('alternative', $.expression),
        ),
      ),
    )),

    call_expression: $ => prec.left(PREC.CALL, seq(
      field('function', choice(seq($.tag, choice($.identifier, $.member_expression)), $._expression_no_tag, $.tag)),
      '(',
      optional(seq(
        // `f(, x)` — an empty first argument (ObjC runtime calls)
        optional(','),
        commaSep1(seq(
          field('argument', choice($.expression, $.array_type, $.bit_set_type, $.struct_type, $.pointer_type, $.procedure)),
          optional(seq('=', choice($.expression))),
        )),
        optional(','),
      )),
      ')',
    )),

    selector_call_expression: $ => prec.left(PREC.CALL, seq(
      field('function', $.expression),
      '->',
      $.call_expression,
    )),

    member_expression: $ => prec.left(PREC.MEMBER, seq(
      optional($.expression),
      '.',
      $.expression,
    )),

    index_expression: $ => prec.left(PREC.MEMBER, seq(
      $.expression,
      '[',
      $.expression,
      optional(seq(',', $.expression)),
      ']',
    )),

    slice_expression: $ => prec.left(PREC.MEMBER, seq(
      $.expression,
      '[',
      optional(field('start', $.expression)),
      ':',
      optional(field('end', $.expression)),
      ']',
    )),

    range_expression: $ => prec.left(PREC.MEMBER, seq(
      $.expression,
      choice('..=', '..<'),
      $.expression,
    )),

    cast_expression: $ => prec.left(PREC.CAST, seq(
      choice(
        seq('(', choice($.pointer_type, $.array_type, $._procedure_type), ')', optional($.expression)),
        // `cast(type_of(x))v` — the operand may also be an expression
        seq(choice('cast', 'transmute'), '(', choice($.type, $.call_expression), ')', $.expression),
        seq('auto_cast', $.expression),
      ),
    )),

    in_expression: $ => prec.right(-1, seq($.expression, choice('in', 'not_in'), $.expression)),

    variadic_expression: $ => prec.left(PREC.VARIADIC, seq('..', $.expression)),

    parenthesized_expression: $ => seq('(', $.expression, ')'),

    or_return_expression: $ => seq($.expression, 'or_return'),

    or_continue_expression: $ => prec.right(seq(
      $.expression,
      'or_continue',
      field('label', optional($.identifier)),
    )),

    or_break_expression: $ => prec.right(seq($.expression, 'or_break', optional($.expression))),

    address: $ => seq($.expression, '^'),

    type: $ => prec.right(choice(
      $.identifier,
      alias('typeid', $.identifier),
      $.pointer_type,
      $.variadic_type,
      $.array_type,
      $.map_type,
      $.union_type,
      $.bit_set_type,
      $.matrix_type,
      $.field_type,
      $.tuple_type,
      $.struct_type,
      $.enum_type,
      $.bit_field_type,
      $.constant_type,
      $.specialized_type,
      $._procedure_type,
      $.distinct_type,
      $.empty_type,
      $.polymorphic_type,
      $.conditional_type,
      $.simd_type,
      $.soa_type,
      '...',
    )),

    simd_type: $ => seq('#simd', '[', optional('$'), $.expression, ']', $.type),

    // `#soa[N]T` / `#soa[]T` / `#soa^#soa[N]T` — SoA layout tag on any type
    soa_type: $ => seq('#soa', $.type),

    // Operand of a struct tag: `#align 16`, `#align (16)` (space before parens
    // defeats the contiguous `tag` token).
    _tag_operand: $ => choice(
      $.identifier,
      $.number,
      // `#align (8)` / `#align(size_of(T))` — an expression in parens
      $.parenthesized_expression,
    ),

    pointer_type: $ => prec.left(choice(
      seq('^', $.type),
      // `#soa^/Soa_Array(..)` — the #soa pointer-collection form
      seq('^', '/', $.type),
    )),

    variadic_type: $ => prec.left(seq('..', $.type)),

    array_type: $ => prec(1, seq(
      optional($.tag),
      '[',
      optional(seq(optional('$'), choice(
        'dynamic',
        '^',
        '?',
        $.expression,
        // `[dynamic; N]T` — dynamic array with an explicit capacity bound
        seq('dynamic', ';', optional('$'), $.expression),
      ))),
      ']',
      optional($.type),
    )),

    map_type: $ => prec.right(seq('map', '[', $.type, ']', $.type)),

    union_type: $ => prec.right(seq(
      'union',
      // `union #no_nil { .. }` / `union #shared_nil { .. }`
      repeat(seq($.tag, optional($._tag_operand))),
      '{',
      commaSep1(choice($.named_type, $.type)),
      optional(','),
      '}',
    )),

    _bit_set_element: $ => choice($.constant_type, $.expression, $.enum_type),

    bit_set_type: $ => seq(
      'bit_set',
      '[',
      $._bit_set_element,
      optional(seq(';', $.type)),
      ']',
    ),

    matrix_type: $ => prec.left(seq(
      'matrix',
      '[',
      choice($.constant_type, $.expression),
      ',',
      choice($.constant_type, $.expression),
      ']',
      $.type,
    )),

    field_type: $ => seq($.identifier, repeat1(seq(token.immediate('.'), $.identifier))),

    tuple_type: $ => seq(
      '(',
      optional(seq(
        commaSep1(choice($.type, $.named_type, $.default_type)),
        optional(','),
      )),
      ')',
    ),

    struct_type: $ => prec(1, seq(
      'struct',
      optional($.polymorphic_parameters),
      repeat(seq($.tag, optional($._tag_operand))), // #align 16, #align (16)
      repeat1(seq(
        '{',
        optional($._struct_members),
        '}',
      )),
    )),

    _struct_members: $ => seq(
      commaSep1($.struct_member),
      optional(','),
    ),

    struct_member: $ => seq(
      commaSep1(seq(optional('using'), $.identifier)),
      ':',
      // `#relative(i16)` / `#align n` operands may ride the member tag
      optional(seq($.tag, optional($._tag_operand))),
      $.type,
      optional($.string),
      // `x: int = 3` — a struct member may carry a default value
      optional(seq('=', $.expression)),

    ),

    enum_type: $ => seq(
      'enum',
      optional(field('underlying_type', $.type)),
      '{',
      optional(seq(
        commaSep1(seq($.identifier, optional(seq('=', $.expression)))),
        optional(','),
      )),
      '}',
    ),

    bit_field_type: $ => seq(
      'bit_field',
      $.type,
      '{',
      commaSep1(seq($.identifier, ':', $.type, '|', $.expression)),
      optional(','),
      '}',
    ),

    named_type: $ => prec.right(seq($.identifier, ':', $.type, optional(seq('=', $.literal)))),

    default_type: $ => seq($.identifier, ':=', $.expression),

    constant_type: $ => prec.right(seq('$', $.type)),

    specialized_type: $ => prec.right(seq($.type, '/', $.type)),

    _procedure_type: $ => alias($.procedure, $.procedure_type),

    distinct_type: $ => prec.right(seq('distinct', optional($.tag), $.type)),

    empty_type: _ => '!',

    polymorphic_type: $ => seq($.type, '(', commaSep1(choice($.type, $.literal)), ')'),

    conditional_type: $ => seq('(', $.type, 'when', $.expression, 'else', $.type, ')'),

    literal: $ => prec.right(choice(
      $.struct,
      $.map,
      $.bit_set,
      $.matrix,
      $.float,
      $.number,
      $.string,
      $.character,
      $.boolean,
      $.nil,
      $.uninitialized,
    )),

    struct: $ => seq(
      optional(choice(
        seq('[', optional(choice('dynamic', '^', '?', $.expression)), ']', $.type),
        seq(choice($.identifier, $.field_identifier), optional(seq('(', commaSep(choice($.identifier, $.field_identifier)), ')'))),
        seq('#simd', '[', $.expression, ']', $.type),
        seq(optional(choice(
          seq('[', optional(choice('dynamic', '^', '?', $.expression)), ']', $.type),
          seq(choice($.identifier, $.field_identifier), optional(seq('(', commaSep(choice($.identifier, $.field_identifier)), ')'))),
        )), '#partial'),
        // `#partial [V]T { ... }` — the tag also leads the type; more tags
        // (`#sparse`, `#no_bounds_check`, ...) may stack after it
        seq('#partial', repeat($.tag), choice(
          seq('[', optional(choice('dynamic', '^', '?', $.expression)), ']', $.type),
          seq(choice($.identifier, $.field_identifier), optional(seq('(', commaSep(choice($.identifier, $.field_identifier)), ')'))),
        )),
        // `struct{ a: int }{1}` / `union{A,B}{v}` — an anonymous container
        // type heading a literal
        $.struct_type,
        $.union_type,
        $.enum_type,
        $.bit_field_type,
      )),
      // $.type,
      '{',
      optional(seq(
        commaSep1($.struct_field),
        optional(','),
      )),
      '}',
    ),

    map: $ => seq(
      'map',
      '[',
      $.type,
      ']',
      $.type,
      '{',
      optional(seq(
        commaSep1(seq($.expression, '=', $.expression)),
        optional(','),
      )),
      '}',
    ),

    bit_set: $ => seq(
      'bit_set',
      '[',
      $._bit_set_element,
      optional(seq(
        ';',
        field('underlying_type', $.type),
      )),
      ']',
      '{',
      optional(seq(
        commaSep1($.expression),
        optional(','),
      )),
      '}',
    ),

    matrix: $ => seq(
      'matrix',
      '[',
      $.expression,
      ',',
      $.expression,
      ']',
      $.type,
      '{',
      optional(seq(
        commaSep1(choice(
          $.expression,
          seq(choice($._matrix_key, alias($._matrix_range, $.range_expression)), '=', $.expression),
        )),
        optional(','),
      )),
      '}',
    ),

    // Matrix keys use their own small grammar with Odin's operator levels
    // (`<<` binds like `*`, `|` like `+`): a range binds weaker than the
    // arithmetic in its bounds (`0 ..< 1 + 2` is 0 ..< 3), which the shared
    // expression precedence gets wrong, and `..` is not a range operator.
    _matrix_range: $ => seq($._matrix_arithmetic, choice('..=', '..<'), $._matrix_arithmetic),

    _matrix_key: $ => choice(
      $._matrix_arithmetic,
      alias($._matrix_when, $.ternary_expression),
    ),

    _matrix_when: $ => seq(
      field('consequence', $._matrix_arithmetic),
      'when',
      field('condition', $.expression),
      'else',
      field('alternative', $._matrix_key),
    ),

    _matrix_arithmetic: $ => choice(
      $._matrix_operand,
      alias($._matrix_key_unary, $.unary_expression),
      alias($._matrix_key_binary, $.binary_expression),
    ),

    _matrix_operand: $ => choice(
      $.number,
      $.identifier,
      $.tag,
      $.character,
      $.string,
      $.boolean,
      alias($._matrix_index, $.index_expression),
      alias($._matrix_cast, $.cast_expression),
      alias($._matrix_group, $.parenthesized_expression),
      alias($._matrix_member, $.member_expression),
      alias($._matrix_call, $.call_expression),
    ),

    _matrix_group: $ => seq('(', $._matrix_key, ')'),

    _matrix_index: $ => prec.left(PREC.MEMBER, seq($._matrix_operand, '[', $._matrix_key, optional(seq(',', $._matrix_key)), ']')),

    _matrix_cast: $ => prec.left(PREC.CAST, seq(
      choice(
        seq(choice('cast', 'transmute'), '(', choice($.type, $.call_expression), ')'),
        'auto_cast',
      ),
      $._matrix_arithmetic,
    )),

    _matrix_member: $ => prec.left(PREC.MEMBER, seq($._matrix_operand, '.', $.identifier)),

    _matrix_call: $ => prec.left(PREC.CALL, seq(
      field('function', choice($._matrix_operand, $.tag)),
      '(',
      optional(seq(
        commaSep1(field('argument', choice(
          prec.dynamic(1, $._matrix_key),
          $.expression,
          $.array_type,
          $.bit_set_type,
          $.struct_type,
          $.pointer_type,
        ))),
        optional(','),
      )),
      ')',
    )),

    _matrix_key_unary: $ => prec.right(PREC.UNARY, seq(
      field('operator', choice('+', '-', '~')),
      field('argument', $._matrix_arithmetic),
    )),

    _matrix_key_binary: $ => choice(
      prec.left(PREC.ADD, seq(field('left', $._matrix_arithmetic), field('operator', choice('+', '-', '|', '~')), field('right', $._matrix_arithmetic))),
      prec.left(PREC.MULTIPLY, seq(field('left', $._matrix_arithmetic), field('operator', choice('*', '/', '%', '%%', '&', '&~', '<<', '>>')), field('right', $._matrix_arithmetic))),
    ),

    struct_field: $ => prec.right(seq(
      $.expression,
      optional(seq(
        '=',
        choice($.expression, $._procedure_type),
      )),
    )),

    number: _ => {
      const decimal = /[0-9][0-9_]*[ijk]?/;
      const hex = /0[xh][0-9a-fA-F_]+[ijk]?/;
      const octal = /0o[0-7][0-7]*[ijk]?/;
      const binary = /0b[01][01_]*[ijk]?/;
      // no float

      return token(choice(
        seq(optional('-'), decimal),
        seq(optional('-'), hex),
        seq(optional('-'), octal),
        seq(optional('-'), binary),
      ));
    },

    string: $ => choice($._string_literal, $._raw_string_literal),

    _string_literal: $ => seq(
      '"',
      repeat(choice(
        $.string_content,
        $.escape_sequence,
      )),
      '"',
    ),

    _raw_string_literal: $ => seq(
      '`',
      repeat(alias($._raw_string_content, $.string_content)),
      '`',
    ),

    character: $ => seq(
      '\'',
      choice(
        /[^'\\]/,
        $.escape_sequence,
      ),
      '\'',
    ),

    string_content: _ => token.immediate(prec(1, /[^"\\]+/)),

    _raw_string_content: _ => token.immediate(prec(1, /[^`]+/)),

    _escape_sequence: $ => choice(
      prec(2, token.immediate(seq('\\', /[^abfnrtvxu'\"\\\?]/))),
      prec(1, $.escape_sequence),
    ),

    escape_sequence: _ => token.immediate(seq(
      '\\',
      choice(
        /[^xu0-7]/,
        /[0-7]{1,3}/,
        /x[0-9a-fA-F]{2}/,
        /u[0-9a-fA-F]{4}/,
        /u\{[0-9a-fA-F]+\}/,
        /U[0-9a-fA-F]{8}/,
      ),
    )),

    boolean: _ => choice('true', 'false'),

    nil: _ => 'nil',

    uninitialized: _ => '---',

    _value_directive: _ => token(/#(procedure|file|line|caller_location|caller_expression|directory)/),
    // The parenthesized part lives in the grammar rules, not the token, so
    // `#assert(...)`/`#config(...)` at declaration scope and `#align (8)` with
    // whitespace all reach real argument lists instead of one opaque token.
    tag: _ => token(/#[a-zA-Z_][a-zA-Z0-9_]*/),

    identifier: _ => /[_\p{XID_Start}][_\p{XID_Continue}]*/u,

    field_identifier: $ => prec(-1, seq($.identifier, repeat1(seq('.', $.identifier)))),

    keyword_identifier: _ => prec(-3, choice(
      'nil',
      'false',
      'true',
    )),

    _separator: $ => choice(
      $._newline,
      ';',
    ),

    comment: _ => token(seq('//', /[^\r\n]*/)),
  },
});

module.exports.PREC = PREC;

/**
 * Creates a rule to optionally match one or more of the rules separated by a comma
 *
 * @param {Rule} rule
 *
 * @returns {ChoiceRule}
 */
function commaSep(rule) {
  return optional(commaSep1(rule));
}

/**
 * Creates a rule to match one or more of the rules separated by a comma
 *
 * @param {Rule} rule
 *
 * @returns {SeqRule}
 */
function commaSep1(rule) {
  return sep1(rule, ',');
}

/**
 * Creates a rule to match one or more of the rules separated by a comma
 *
 * @param {Rule} rule
 *
 * @param {GrammarSymbols<any>} $
 *
 * @returns {SeqRule}
 */
function commaExternalSep1(rule, $) {
  return sep1(rule, choice(',', alias($._nl_comma, ',')));
}

/**
 * Creates a rule to match zero or more occurrences of `rule` separated by `sep`
 *
 * @param {RegExp | Rule | string} rule
 *
 * @param {RegExp | Rule | string} sep
 *
 * @returns {ChoiceRule}
 */
function sep(rule, sep) {
  return optional(seq(rule, repeat(seq(sep, optional(rule)))));
}

/**
 * Creates a rule to match one or more occurrences of `rule` separated by `sep`
 *
 * @param {RegExp | Rule | string} rule
 *
 * @param {RegExp | Rule | string} sep
 *
 * @returns {SeqRule}
 */
function sep1(rule, sep) {
  return seq(rule, repeat(seq(sep, rule)));
}

/**
 * The optional header between `for` and the loop body
 *
 * @param {GrammarSymbols<string>} $
 *
 * @returns {ChoiceRule}
 */
function forHeader($) {
  return optional(choice(
    seq(
      optional(seq(
        optional(field('initializer', choice($.assignment_statement, $.update_statement, $.var_declaration))),
        ';',
      )),
      optional(field('condition', $.expression)),
      optional(seq(
        ';',
        optional(
          field('post', choice(
            $.update_statement,
            alias($._simple_assignment_statement, $.assignment_statement),
            // $.assignment_statement,
          )),
        ),
      )),
    ),
    // `for it := make(&x); vo, _ in next(&it) { }` — the init sets up a
    // manual iterator and the in-clause must carry at least two names,
    // otherwise a lone `v in e` is just a C-style condition.
    seq(
      field('initializer', choice($.assignment_statement, $.var_declaration)),
      ';',
      $.expression,
      ',',
      commaSep1($.expression),
      'in',
      $.expression,
    ),
    $._for_in_expression,
  ));
}
