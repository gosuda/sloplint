/**
 * @file Objective-C grammar for tree-sitter
 * @author Amaan Qureshi <amaanq12@gmail.com>
 * @license MIT
 */


/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

const C = require('tree-sitter-c/grammar');

// Welcome to Hell
module.exports = grammar(C, {
  name: 'objc',

  extras: $ => [
    /\u00A0|\s|\\\r?\n/,
    $.comment,
  ],

  externals: $ => [
    $._directive_blank_end,
    $._error_sentinel,
  ],

  conflicts: ($, original) => original.filter(
    (e) => !(e.length == 2 && e[0].name == 'type_qualifier' && e[1].name == 'extension_expression')
      && !(e.length == 2
        && e.map((x) => x.name).sort().join(',') == '_top_level_expression_statement,type_specifier'),
  ).concat([
    [$._separator_arguments, $.enum_specifier],
    [$._separator_arguments, $.union_specifier],
    [$._separator_arguments, $.struct_specifier],
    [$._macro_declaration_stmt, $._separator_block_item, $.type_specifier, $.expression, $.macro_type_specifier],
    [$._macro_declaration_stmt, $._separator_block_item, $.type_specifier, $.statement, $.expression, $.macro_type_specifier],
    [$.macro_argument_list, $._separator_arguments, $.generic_specifier],
    [$._separator_arguments, $.type_qualifier],
    [$._separator_arguments, $.block_literal],
    [$.macro_argument_list, $._separator_arguments, $.block_literal],
    [$.macro_argument_list, $._separator_arguments],
    [$._macro_declaration_stmt, $._separator_block_item, $.type_specifier, $.case_statement, $.expression, $.macro_type_specifier],
    [$._macro_declaration_stmt, $._separator_block_item, $.statement, $.expression],
    [$.macro_qualifier, $._macro_declaration_stmt, $._separator_block_item, $.type_specifier, $.statement, $.expression, $.macro_type_specifier],
    [$._declaration_modifiers, $._old_style_pointer],
    [$.init_declarator, $.binary_expression],
    [$._linkage_guard, $.preproc_if_in_interface_declaration],
    [$.binary_expression, $._message_argument],
    [$._message_segment, $._message_argument],
    [$.expression, $.message_call_head, $._closed_call_head],
    [$.preproc_if_in_parameter_list, $._linkage_guard, $.guarded_parameter_tail],
    [$.preproc_ifdef_in_parameter_list, $._linkage_guard, $.guarded_parameter_tail],
    [$._declaration_modifiers, $.attributed_declarator],
    [$.preproc_if_in_statement, $._linkage_guard, $._guarded_if_test],
    [$.preproc_ifdef_in_statement, $._linkage_guard, $._guarded_if_test],
    [$.preproc_if, $._selected_function, $.guarded_return_type, $._linkage_guard],
    [$.preproc_if, $._selected_function, $._linkage_guard],
    [$._selected_function, $.guarded_return_type, $._linkage_guard, $._preproc_macro_name],
    [$._selected_function, $._linkage_guard, $._preproc_macro_name],
    [$._selected_function, $.guarded_return_type, $._preproc_macro_name],
    [$._selected_function, $._preproc_macro_name],
    [$.preproc_elif_in_statement, $.preproc_elif_in_instance_variables],
    [$.type_specifier, $.labeled_statement, $.dangling_label],
    [$.preproc_if_in_statement, $.type_definition, $.type_qualifier],
    [$.preproc_if_in_statement, $.type_qualifier],
    [$.preproc_if_in_statement, $.type_definition],
    [$.preproc_if_in_statement, $.type_qualifier, $.extension_expression],
    [$.preproc_if_in_statement, $.extension_expression],
    [$.preproc_else_in_statement, $.preproc_else_in_instance_variables],
    [$.preproc_if_in_statement, $.preproc_if_in_instance_variables],
    [$.preproc_if_in_statement, $._linkage_guard, $.preproc_if_in_instance_variables],
    [$.instance_variables],
    [$.preproc_ifdef_in_statement, $._linkage_guard, $._preproc_macro_name],
    [$.preproc_ifdef_in_statement, $._preproc_macro_name],
    [$.type_specifier, $.instance_variable],
    [$._declaration_specifiers, $.specifier_qualifier],
    [$._declaration_modifiers, $.specifier_qualifier],
    [$._declaration_modifiers, $._storage_macro_declaration, $.specifier_qualifier],
    [$._declaration_modifiers, $.attributed_statement, $.instance_variables],
    [$.attributed_statement, $.instance_variables],
    [$._declaration_modifiers, $.instance_variables],
    [$.type_specifier, $.sized_type_specifier, $.statement],
    [$.type_specifier, $.labeled_statement],
    [$.compound_statement, $.instance_variables],
    [$._linkage_guard, $.preproc_if_in_dictionary_literal],
    [$.message_call_head, $._complete_message],
    [$.preproc_if_in_parameter_list, $._linkage_guard],
    [$.preproc_else_in_initializer_list, $.binary_expression],
    [$.preproc_ifdef_in_parameter_list, $._linkage_guard],
    [$.preproc_ifdef_in_initializer_list, $.binary_expression],
    [$.preproc_if_in_initializer_list, $._linkage_guard],
    [$._declaration_specifiers, $.type_descriptor, $.array_type_specifier],
    [$.preproc_ifdef_in_initializer_list, $._linkage_guard],
    [$.preproc_else_in_argument_list, $.binary_expression],
    [$.embed_parameter_list, $.binary_expression],
    [$.preproc_if_in_argument_list, $._linkage_guard],
    [$.binary_expression, $._message_segment],
    [$._linkage_guard, $.preproc_if_in_implementation_definition],
    [$.preproc_ifdef_in_argument_list, $.binary_expression],
    [$.preproc_ifdef_in_argument_list, $._linkage_guard],
    [$._declaration_specifiers, $.array_type_specifier],
    // `IDENT [` — subscript/message vs a specifier-starting macro before
    // `[` (parameterized decl shapes).
    [$.macro_qualifier, $.type_specifier, $.expression],
    // A specifier run can head a plain declaration or a `@`-header after
    // `__extension__`/modifier macros.
    [$._declaration_specifiers, $.protocol_forward_declaration, $._class_interface_header, $._class_implementation_header, $.protocol_declaration],
    [$.macro_qualifier, $.type_specifier, $.statement],
    [$.macro_qualifier, $._macro_declaration_stmt, $.type_specifier, $.statement, $.expression, $.macro_type_specifier],
    [$.macro_qualifier, $.type_specifier, $.statement, $.expression],
    [$.macro_qualifier, $.statement],
    [$.enum_specifier],
    [$.enumerator],
    [$._preproc_expression, $.preproc_argument_list],
    [$.expression, $.generic_specifier],
    [$._declarator, $.type_specifier, $.generic_specifier],
    [$._declarator, $.type_specifier, $.sized_type_specifier],
    [$.attribute, $.expression],
    [$.parameterized_arguments],
    [$.string_literal],
    [$.extension_expression, $.range_expression],
    [$.abstract_array_declarator, $.array_type_specifier],
    [$._type_definition_type],
    [$.type_definition, $._declaration_modifiers],
    [$.function_definition, $._declaration_modifiers],
    // `#if…` / `#ifdef NAME` at the head of a `guarded_linkage` vs the
    // standalone preproc rules (and, for ifdef, `_preproc_macro_name` vs
    // the guard's `field('name', $.identifier)`).
    [$._linkage_guard, $.preproc_if],
    [$._preproc_macro_name, $._linkage_guard],
    // `NAME(args)`/`NAME;` top-level macro vs type-specifier,
    // expression-statement and macro_type_specifier reads of the same
    // prefix — mirrors the C grammar's `_macro_declaration_top` set.
    [$.type_specifier, $.expression, $.macro_type_specifier, $._macro_declaration_top],
    [$.type_specifier, $._top_level_expression_statement, $._macro_declaration_top],
    [$._top_level_expression_statement, $._macro_declaration_top],
    [$.type_qualifier, $.macro_argument_list],
    [$.type_specifier, $.macro_argument_list],
    [$.sized_type_specifier, $.macro_argument_list],
    [$.type_specifier, $.macro_type_specifier, $.macro_argument_list],
    [$.macro_argument_list, $.generic_specifier],
    [$.expression, $.concatenated_string],
    [$.concatenated_string, $.message_expression],
    [$._macro_declaration_top],
    // `__weak`/`__extension__`-shaped macros in modifier position are
    // simultaneously macro_attribute literals and type_qualifiers once
    // macro_qualifier joins the modifier repeat.
    [$.macro_attribute, $.type_qualifier],
    [$.macro_attribute, $.storage_class_specifier],
    // `^NAME(args)` in member position is a block declarator returning
    // `NAME` vs a macro-type-specifier / plain-type read of `NAME(args)`.
    [$._declarator, $.type_specifier, $.macro_type_specifier],
    // `{ NAME` inside a block is a bare statement macro vs an expression
    // or a declaration type start, e.g. followed by a `^` block or an
    // `__extension__`-shaped modifier.
    [$.statement, $.expression, $.type_specifier],
    [$.statement, $.expression],
    [$.statement, $.type_specifier],
    // `{ NAME(args)` competes as a statement macro, a call expression, a
    // declaration (`NAME` type + parenthesized declarator), and a
    // macro-type-specifier.
    [$._macro_declaration_stmt, $.type_specifier, $.statement, $.expression, $.macro_type_specifier],
    // `{ NAME signed` is a bare statement macro vs a sized type specifier
    // (`NAME signed int x` style declarations).
    [$.sized_type_specifier, $.statement],
    // `{ NAME @"str"` concatenated string vs bare statement macro.
    [$.statement, $.concatenated_string],
    // `NAME(args)` right after `@interface H` is a member macro vs a
    // method type-specifier read.
    [$.macro_declaration, $.type_specifier, $.macro_type_specifier],
    // `NAME(args)` as the first member after an attributed ivar block is
    // a member macro vs a method call/type read.
    [$._macro_declaration_stmt, $.statement, $.expression],
    // `default: NAME` — bare statement macro vs expression before a
    // `#if` continuation.
    // `default: NAME` / `case x: NAME` — bare statement macro vs
    // declaration or expression arms inside switch bodies.
    [$.case_statement, $.expression],
    [$.case_statement, $.type_specifier],
    [$.case_statement, $.sized_type_specifier],
    [$.case_statement, $.concatenated_string],
    [$.case_statement, $._macro_declaration_stmt],
    [$.case_statement, $.type_specifier, $.expression],
    [$.case_statement, $._macro_declaration_stmt, $.type_specifier, $.expression, $.macro_type_specifier],
    // `API_DEPRECATED_WITH_REPLACEMENT(...)` in the method-modifier
    // repeat is the availability specifier vs a macro_qualifier
    // argument list.
    [$.expression, $.availability_attribute_specifier],
    // `#ifdef X __extension__` inside a block is a preproc arm around
    // statement macros vs an __extension__ typedef/qualifier chain.
    [$.preproc_ifdef_in_statement, $.type_definition, $.type_qualifier],
    // `_Atomic(T) __extension__` keeps two macro_type_specifier reads
    // alive through the new modifier repeat.
    [$.macro_type_specifier],
    // After a `label:` a `NAME(args)` is a statement macro vs call /
    // type-specifier reads.
    [$._macro_declaration_stmt, $.type_specifier, $.expression, $.macro_type_specifier],
    [$._macro_declaration_stmt, $.type_specifier, $.macro_type_specifier],
    // `#ifdef` arm inside an argument list followed by a `^{ }` block
    // literal vs the same tokens as a preproc-in-args continuation.
    [$.preproc_ifdef_in_argument_list, $.block_literal],
    // `MACRO(^ret(args){...})` — `^` in the macro-argument token stream
    // vs the start of a block literal argument.
    [$.macro_argument_list, $.block_literal],
    // After a `+`/`(` selector, `NAME __extension__` keeps two
    // macro_qualifier reductions alive in the method modifier repeat.
    [$.macro_qualifier],
    // `+ NAME;` is a macro_qualifier ending the method modifiers vs a
    // one-segment keyword selector.
    [$.macro_qualifier, $.keyword_declarator],
    // `TYPE name __unused = v;` — a macro_attribute after the declarator
    // belongs to either init_declarator's own repeat or the trailing
    // _declaration_modifiers repeat (both accept it until '=' resolves).
    [$._declaration_modifiers, $.init_declarator],
    // `+ NAME <modifier> __extension__` in @implementation — the
    // pre-body declaration repeat vs the modifier repeat overlap.
    [$._declaration_specifiers, $.method_definition],
    // `#ifdef X ... #else __extension__` arm inside a block vs an
    // __extension__ typedef/qualifier chain.
    [$.preproc_else_in_statement, $.type_definition, $.type_qualifier],
    // `enum { A = expr #ifdef` — the enumerator ends before the
    // preproc arm vs the expression extending into it.
    [$.enumerator, $.binary_expression],
    // `#else` arm inside an argument list followed by a `^{ }` block
    // literal.
    [$.preproc_else_in_argument_list, $.block_literal],
    // `expr #ifdef X ^id` — block declarator vs expression/type reads
    // inside a preproc arm of an argument list.
    [$._declarator, $.type_specifier, $.expression],
    // `expr #ifdef X ^id<` — same reads plus `id<...>` generics.
    [$._declarator, $.type_specifier, $.expression, $.generic_specifier],
    // `expr #ifdef X ^id(` — same reads plus `id(...)` macro types.
    [$._declarator, $.type_specifier, $.expression, $.macro_type_specifier],
    // `expr #ifdef X ^^d` — nested block pointer vs type name inside a
    // preproc arm.
    [$.block_pointer_declarator, $.type_name],
    // `expr #ifdef X ^^const` — same nested block pointer ambiguity
    // through specifier_qualifier.
    [$.specifier_qualifier, $.block_pointer_declarator],
    // `expr #ifdef X ^*id` — block pointer declarator vs expression
    // inside a preproc arm.
    [$._declarator, $.expression],
    // `expr #ifdef X ^(const` — block type-name modifiers vs typedef
    // internals inside a preproc arm.
    [$._declaration_modifiers, $.type_descriptor],
    // `expr #ifdef X ^(type)` — same position one token later.
    [$._declaration_specifiers, $.type_descriptor],
    // `expr #ifdef X ^({...})` — GCC statement-expression vs block
    // parameter list inside a preproc arm.
    [$.parameter_list, $.parenthesized_expression],
  ]),

  inline: ($, original) => original.concat([
    $.method_selector,
    $.method_selector_no_list,
    $.keyword_selector,
    $.interface_declaration,
    $.typedefed_identifier,
    $.keyword_identifier,
  ]),

  supertypes: ($, original) => original.concat([
    $.specifier_qualifier,
  ]),

  rules: {
    // Same as the C rule minus the `call_expression call_expression`
    // first pair: adjacent `NAME(args)` lines at file scope
    // (`DEBUG_OPTION_DECLARE_*` runs, member macro generators) otherwise
    // merge into one fake concatenated_string at prec.dynamic(2),
    // outranking the macro_declaration read and emitting phantom calls.
    concatenated_string: $ => prec.dynamic(2, seq(
      choice(
        seq($.identifier, $.string_literal),
        seq($.string_literal, $.string_literal),
        seq($.string_literal, $.identifier),
        seq($.call_expression, $.string_literal),
        seq($.string_literal, $.call_expression),
        // `call call` opens the concatenation only when a literal
        // follows (`XSTR(a) XSTR(b) "x"`); a bare run of NAME(args)
        // lines still cannot merge. Same as the C rule, PR #25.
        seq($.call_expression, $.call_expression, $.string_literal),
      ),
      repeat(choice($.string_literal, $.identifier, $.call_expression)),
    )),

    _top_level_item: ($, original) => choice(
      original,
      $.class_declaration,
      $.class_interface,
      $.class_implementation,
      $.protocol_declaration,
      $.protocol_forward_declaration,
      $.module_import,
      $.compatibility_alias_declaration,
      $._standalone_annotation,
      $.preproc_undef,
      $.preproc_linemarker,
      $.preproc_null,
      $.guarded_linkage,
    ),

    // Macro arguments that are not expressions (types, member names, DSL
    // keywords, operators) accepted as a permissive token list.
    macro_argument_list: $ => seq(
      '(',
      repeat(choice(
        $.identifier,
        $.primitive_type,
        $.sized_type_specifier,
        $.number_literal,
        $.pointer_expression,
        $.unary_expression,
        $.sizeof_expression,
        $.string_literal,
        $.char_literal,
        ',',
        '<',
        '>',
        '*',
        '&',
        '&&',
        '|',
        '=',
        '!',
        '?',
        ':',
        '.',
        '->',
        '~',
        '+',
        '-',
        '/',
        '%',
        '==',
        '!=',
        '<<',
        '>>',
        '<=',
        '>=',
        '||',
        '^',
        '<<=',
        '>>=',
        '%=',
        '&=',
        '|=',
        '^=',
        '++',
        '--',
        '[',
        ']',
        'const',
        '{',
        '}',
        ';',
        // `__kindof` keyword used as an argument token, the `@selector`
        // keyword (its `(...)` rides the nested argument-list rule),
        // and `^type(args){body}` block literals
        // (`ExtendImplementationOf*` in QMUI). Without them the
        // `NAME(...)` read falls back to `call_expression` and dies on
        // the type tokens.
        '__kindof',
        '@selector',
        $.block_literal,
        $.macro_argument_list,
      )),
      ')',
    ),

    _block_item: ($, original) => choice(
      original,
      $.class_declaration,
      $.class_interface,
      $.class_implementation,
      $.protocol_declaration,
      $.protocol_forward_declaration,
      $.module_import,
      $.compatibility_alias_declaration,
      $._standalone_annotation,
      $.preproc_undef,
      $.preproc_linemarker,
      $.preproc_null,
      $.guarded_linkage,
    ),

    // A bare Apple annotation macro on its own line: `NS_ASSUME_NONNULL_BEGIN`
    // and `NS_ASSUME_NONNULL_END` bracket whole regions, while
    // `NS_SWIFT_NONISOLATED` and `NS_SWIFT_UI_ACTOR` prefix an `@interface`.
    // None takes a semicolon, so they cannot be declarations. The rule is
    // hidden and holds only anonymous tokens, so it adds no node kind.
    _standalone_annotation: _ => choice(
      'NS_ASSUME_NONNULL_BEGIN',
      'NS_ASSUME_NONNULL_END',
      'NS_SWIFT_NONISOLATED',
      'NS_SWIFT_UI_ACTOR',
    ),

    // A preprocessor macro name: a plain identifier, or one of the annotation
    // keywords this grammar introduces. The keywords beat `identifier` in the
    // lexer, so without this the `#ifndef NS_ENUM` / `#define NS_ENUM(...)`
    // fallback in SDWebImageCompat.h would stop parsing.
    _preproc_macro_name: $ => choice(
      $.identifier,
      'NS_ENUM',
      'NS_OPTIONS',
      'NS_ERROR_ENUM',
      'CF_ENUM',
      'CF_OPTIONS',
      'NS_CLOSED_ENUM',
      'NS_STRING_ENUM',
      'NS_EXTENSIBLE_STRING_ENUM',
      'NS_TYPED_ENUM',
      'NS_TYPED_EXTENSIBLE_ENUM',
      'NS_ASSUME_NONNULL_BEGIN',
      'NS_ASSUME_NONNULL_END',
      'NS_SWIFT_NONISOLATED',
      'NS_SWIFT_UI_ACTOR',
      'API_DEPRECATED_WITH_REPLACEMENT',
    ),

    function_definition: $ => seq(
      optional($.ms_call_modifier),
      optional($.guarded_storage),
      $._declaration_specifiers,
      field('declarator', $._definition_declarator),
      repeat($.availability_attribute_specifier),
      field('body', $.compound_statement),
    ),

    guarded_function_header: $ => seq(
      optional($.ms_call_modifier),
      $._declaration_specifiers,
      field('declarator', $._definition_declarator),
      repeat($.availability_attribute_specifier),
    ),

    guarded_storage: $ => guardedHeads($, $.storage_class_specifier, optional),

    declaration: $ => seq(
      optional($.guarded_storage),
      $._declaration_specifiers,
      commaSep1(prec.right(field('declarator', choice(
        seq($._declarator, optional($.gnu_asm_expression)),
        $.init_declarator,
        seq($.type_qualifier, $.identifier),
      )))),
      // Several availability attributes may stack after one declaration, as in
      // `... API_UNAVAILABLE(ios, tvos, watchos) API_DEPRECATED("...", ...)`.
      repeat($._declaration_modifiers),
      ';',
    ),

    type_definition: $ => choice(
      seq(
        repeat($.availability_attribute_specifier),
        optional('__extension__'),
        optional($.ms_declspec_modifier),
        'typedef',
        optional($.attribute_specifier),
        optional($.ms_declspec_modifier),
        $._type_definition_type,
        $._type_definition_declarators,
        ';',
      ),
      // `typedef NS_ENUM(UIntegerType, Name) { ... };` and its siblings
      // (`NS_OPTIONS`, `NS_ERROR_ENUM`, `CF_ENUM`, `CF_OPTIONS`,
      // `NS_CLOSED_ENUM`). After preprocessing this is a fixed-underlying-type
      // enum, so the macro call is parsed by a hidden rule aliased to
      // `enum_specifier` with the same `name`, `underlying_type` and `body`
      // fields, and adapters keep working. (The rule must be named: aliasing
      // an inline `seq` renames each child instead of wrapping them.)
      seq(
        repeat($.availability_attribute_specifier),
        'typedef',
        alias($._ns_enum_specifier, $.enum_specifier),
        ';',
      ),
    ),

    _ns_enum_specifier: $ => seq(
      field('macro', choice(
        'NS_ENUM',
        'NS_OPTIONS',
        'NS_ERROR_ENUM',
        'CF_ENUM',
        'CF_OPTIONS',
        'NS_CLOSED_ENUM',
      )),
      '(',
      field('underlying_type', choice($._type_identifier, $.primitive_type)),
      ',',
      field('name', $._type_identifier),
      ')',
      field('body', $.enumerator_list),
    ),

    _type_definition_type: $ => seq(
      repeat($.type_qualifier),
      optional($.attribute_specifier),
      field('type', $.type_specifier),
      optional($.ms_declspec_modifier),
      repeat($.type_qualifier),
    ),

    _type_definition_declarators: $ => seq(
      commaSep1(seq(
        repeat(choice($.ms_call_modifier, $.macro_attribute)),
        field('declarator', $._type_declarator),
      )),
      optional($._declaration_modifiers),
      // One trailing Apple string-enum annotation: `typedef NSString * Name
      // NS_STRING_ENUM;` (also `NS_EXTENSIBLE_STRING_ENUM`, `NS_TYPED_ENUM`,
      // `NS_TYPED_EXTENSIBLE_ENUM`). Anonymous tokens add no node kind.
      optional(choice(
        'NS_STRING_ENUM',
        'NS_EXTENSIBLE_STRING_ENUM',
        'NS_TYPED_ENUM',
        'NS_TYPED_EXTENSIBLE_ENUM',
      )),
    ),

    _declaration_modifiers: ($, original) => choice(
      original,
      $.availability_attribute_specifier,
      $.attribute_declaration,
    ),

    _declaration_specifiers: $ => seq(
      repeat($._declaration_modifiers),
      field('type', $.type_specifier),
      repeat($._declaration_modifiers),
    ),

    parameter_declaration: $ => seq(
      $._declaration_specifiers,
      optional(field('declarator', choice(
        seq($._declarator, optional($._declaration_modifiers)),
        $._abstract_declarator,
      ))),
    ),

    if_statement: ($, original) => choice(
      original,
      prec.right(seq(
        guardedHeads($, seq('if', field('condition', $.parenthesized_expression)), optional),
        field('consequence', $._statement_or_preproc),
        optional(field('alternative', $.else_clause)),
      )),
    ),

    guarded_message_call: $ => choice(
      prec(C.PREC.CALL, seq(
        guardedHeads($, $.message_call_head),
        field('arguments', alias($._message_call_tail, $.argument_list)),
      )),
      prec(C.PREC.CALL, seq(
        guardedHeads($, alias($._closed_call_head, $.message_call_head)),
        field('arguments', alias($._closed_message_call, $.argument_list)),
      )),
    ),

    message_call_head: $ => seq(field('function', $.identifier), '(', $.message_prefix),
    _closed_call_head: $ => seq(field('function', $.identifier), '(', $._complete_message),

    message_tail: $ => seq(repeat($._message_argument), ']'),

    _closed_message_call: $ => seq(
      alias(']', $.message_tail),
      repeat(seq(',', $.expression)),
      ')',
    ),

    _message_call_tail: $ => seq(
      $.message_tail,
      repeat(seq(',', $.expression)),
      ')',
    ),

    _non_case_statement: ($, original) => choice(
      ...original.members.filter(member => member.name !== 'seh_try_statement' && member.name !== 'seh_leave_statement'),
      $.try_statement,
      $.throw_statement,
      $.synchronized_statement,
      $.ms_asm_block,
      // sloplint: a bare `NAME` on its own line in statement position is a
      // no-arg/no-semicolon statement macro (MJRefreshCheckState,
      // BeginIgnorePerformSelectorLeaksWarning). It is unreachable as an
      // expression_statement (no `;`) and loses to a declaration whenever
      // a declarator can follow, so dynamic -2 is safe.
      alias(prec.dynamic(-2, $.identifier), $.macro_declaration),
    ),

    attribute: $ => seq(
      optional(seq(field('prefix', $.identifier), '::')),
      field('name', $.identifier),
      optional(seq('(', commaSep($.expression), ')')),
    ),

    attribute_declaration: $ => seq(
      '[',
      '[',
      commaSep1($.attribute),
      ']',
      ']',
    ),

    _expression_not_binary: ($, original) => choice(
      original,
      $.message_expression,
      $.guarded_message_call,
      $.selector_expression,
      $.available_expression,
      $.range_expression,
      $.block_literal,
      $.dictionary_literal,
      $.array_literal,
      $.at_expression,
      $.encode_expression,
      $.va_arg_expression,
      $.keyword_identifier,
    ),

    cast_expression: $ => prec(C.PREC.CAST, choice(
      seq(
        '(',
        field('type', choice($.type_descriptor, $.typeof_specifier, $.parameterized_arguments)),
        ')',
        field('value', $.expression),
      ),
      seq(choice('__real', '__imag'), field('value', $.expression)),
    )),

    argument_list: $ => seq(
      '(',
      choice(
        commaSep(choice($._argument_list_item, $.selector_argument)),
        seq($._type_identifier, token.immediate('<'), commaSep1($.type_name), '>'),
        $.objc_bridge,
        $.availability,
      ),
      ')',
    ),

    _argument_list_item: $ => choice(seq(optional($.type_qualifier), choice($.expression, $.typeof_specifier)), $.compound_statement),

    selector_argument: $ => seq($.identifier, ':'),

    objc_bridge: $ => seq(
      'objc_bridge_related',
      '(',
      $.expression,
      ',',
      optional(seq($.expression, ':')),
      ',',
      optional($.expression),
      ')',
    ),

    typeof_specifier: $ => seq(
      choice('__typeof__', '__typeof', 'typeof'),
      '(',
      choice($.expression, $.type_descriptor),
      ')',
    ),

    compound_statement: $ => seq(
      optional('@autoreleasepool'),
      '{',
      repeat($._block_item),
      '}',
    ),

    availability: $ => seq(
      'availability',
      '(',
      commaSep1(seq(
        $.identifier,
        optional(seq(
          '=',
          choice($.version, $.expression),
        )),
      )),
      ')',
    ),
    version: $ => prec.right(choice(
      $.platform,
      $.version_number,
      seq(
        $.platform,
        '(',
        commaSep1(choice($.number_literal, $.identifier)),
        ')',
      ),
    )),
    version_number: _ => /\d+([\._]\d+)*/,
    platform: _ => choice('ios', 'tvos', 'macos', 'macosx', 'watchos'),

    _declarator: ($, original) => prec.right(choice(
      ...original.members.filter(member => member.name !== 'attributed_declarator'),
      $.block_pointer_declarator,
    )),

    _abstract_declarator: ($, original) => choice(
      original,
      $.abstract_block_pointer_declarator,
    ),

    _field_declarator: ($, original) => choice(
      original,
      alias($.block_pointer_field_declarator, $.block_pointer_declarator),
    ),

    _type_declarator: $ => choice(
      prec.dynamic(1, alias(choice('WINAPI', 'CALLBACK'), $.type_identifier)),
      alias($.pointer_type_declarator, $.pointer_declarator),
      alias($.function_type_declarator, $.function_declarator),
      alias($.array_type_declarator, $.array_declarator),
      alias($.parenthesized_type_declarator, $.parenthesized_declarator),
      alias($.block_pointer_type_declarator, $.block_pointer_declarator),
      $._type_identifier,
      alias(choice('signed', 'unsigned', 'long', 'short'), $.primitive_type),
      $.primitive_type,
    ),

    for_statement: ($, original) => choice(
      original,
      prec(1, seq(
        'for',
        '(',
        choice(
          seq($._declaration_specifiers, $._declarator),
          $.identifier,
        ),
        'in',
        $.expression,
        ')',
        $._non_case_statement,
      )),
    ),

    type_qualifier: (_, original) => prec.right(choice(
      original,
      'nullable',
      'NS_NOESCAPE',
      '_Complex',
      '_Nonnull',
      '_Nullable',
      '_Nullable_result',
      '_Null_unspecified',
      '__autoreleasing',
      '__block',
      '__bridge',
      '__bridge_retained',
      '__bridge_transfer',
      '__complex',
      '__const',
      '__imag',
      '__kindof',
      '__nonnull',
      '__nullable',
      '__ptrauth_objc_class_ro',
      '__ptrauth_objc_isa_pointer',
      '__ptrauth_objc_super_pointer',
      '__real',
      '__strong',
      '__unsafe_unretained',
      '__unused',
      '__weak',
    )),

    storage_class_specifier: (_, original) => choice(
      original,
      '__inline__',
      'CG_EXTERN',
      'CG_INLINE',
      'FOUNDATION_EXPORT',
      'FOUNDATION_EXTERN',
      'FOUNDATION_STATIC_INLINE',
      'IBOutlet',
      'IBInspectable',
      'IB_DESIGNABLE',
      'NS_INLINE',
      'NS_VALID_UNTIL_END_OF_SCOPE',
      'OBJC_EXPORT',
      'OBJC_ROOT_CLASS',
      'UIKIT_EXTERN',
    ),

    preproc_include: $ => seq(
      field('directive', choice(preprocessor('include'), preprocessor('import'))),
      field('path', choice(
        $.string_literal,
        $.system_lib_string,
        $.identifier,
        alias($.preproc_call_expression, $.call_expression),
      )),
      token.immediate(/\r?\n/),
    ),

    module_import: $ => seq(
      '@import',
      field('path', seq($.identifier, repeat(seq('.', $.identifier)))),
      ';',
    ),

    ...preprocIf('', preprocItem),
    ...preprocIf('_in_implementation_definition', $ => choice($.instance_variables, $.implementation_definition)),
    ...preprocIf('_in_interface_declaration', $ => choice($.instance_variables, $.interface_declaration)),
    ...preprocIf('_in_interface_guard', $ => choice($.instance_variables, preprocItem($), alias($._guarded_property, $.property_declaration))),
    ...preprocIf('_in_implementation_guard', $ => choice($.instance_variables, preprocItem($), $.method_definition)),
    ...preprocIf('_in_enumerator', $ => seq($.enumerator, ',')),
    // `#if` between the selector parts of a method signature
    // (`- (void)a:(T)x\n#if F\n b:(T)y\n#endif c:(T)z;`).
    ...preprocIf('_in_method_signature', $ => repeat1(choice(seq(optional($.method_selector), $.method_parameter), seq(',', '...')))),
    ...preprocIf('_in_message', $ => $._message_argument),
    ...preprocIf('_in_instance_variables', $ => seq(optional(choice($.attribute_specifier, $.attribute_declaration)), $.instance_variable)),
    ...preprocIf('_in_dictionary_literal', $ => seq($.dictionary_pair, ',')),

    // A `#` line that carries no directive name: the null directive (`#`
    // alone or `#` + trailing space) and the pre-ANSI `# comment` banner
    // idiom (`# /*`, `# *`, `# */`, `#---`). One token eats the whole line —
    // a `preproc_arg` run here would let a trailing `*/` glue the *next*
    // directive line into the argument stream (`\/[^*]` matches `/\n`).
    // The text after `#` must start with a non-word, non-`#`, non-space
    // char, so `#foo`/`# foo`/`#123` keep their existing reads.
    // A `#` line that carries no directive name: the null directive (`#`
    // alone or `#` + trailing blanks) and the pre-ANSI `# comment` banner
    // idiom (`# /*`, `# *`, `# */`, `#---`). The banner arm is a single
    // token eating the whole line - a `preproc_arg` run here would let a
    // trailing `*/` glue the *next* directive line into the argument stream
    // (`\/[^*]` matches `/\n`). The text after `#` must start with a
    // non-word, non-`#`, non-space char, so `#foo`/`# foo`/`#123` keep their
    // existing reads; a bare `#` goes through the `'#'` + newline arm so it
    // never competes with `#`-starting tokens at lex time.
    preproc_null: $ => choice(
      token(/#[ \t]*[^a-zA-Z0-9#\s][^\n]*/),
      seq('#', token.immediate(/\r?\n/)),
      seq(token(/#[ \t]+/), token.immediate(/\r?\n/)),
    ),

    preproc_call: $ => seq(
      field('directive', $.preproc_directive),
      field('argument', repeat(choice($.preproc_arg, $.comment))),
      choice(token.immediate(/\r?\n/), $._directive_blank_end),
    ),

    preproc_undef: $ => seq(
      preprocessor('undef'),
      field('name', $._preproc_macro_name),
      token.immediate(/\r?\n/),
    ),

    preproc_def: $ => seq(
      preprocessor('define'),
      field('name', $._preproc_macro_name),
      field('value', optional($.preproc_arg)),
      token.immediate(/\r?\n/),
    ),

    preproc_function_def: $ => seq(
      preprocessor('define'),
      field('name', $._preproc_macro_name),
      field('parameters', $.preproc_params),
      field('value', optional($.preproc_arg)),
      token.immediate(/\r?\n/),
    ),

    _method_directive: $ => choice(
      alias($._method_pragma, $.preproc_call),
      $.preproc_function_def,
      alias($._method_object_define, $.preproc_def),
    ),

    _method_pragma: $ => seq(
      field('directive', alias(token(prec(1, /#[ \t]*pragma/)), $.preproc_directive)),
      field('argument', repeat(choice($.preproc_arg, $.comment))),
      choice(token.immediate(/\r?\n/), $._directive_blank_end),
    ),

    _method_object_define: $ => seq(
      preprocessor('define'),
      field('name', $._preproc_macro_name),
      optional(seq(token.immediate(/[ \t]+/), field('value', $.preproc_arg))),
      choice(token.immediate(/\r?\n/), $._directive_blank_end),
    ),

    // The generic `#ifdef` / `#elifdef` with the macro-name rule above, so
    // `#ifndef NS_ENUM` keeps parsing once `NS_ENUM` is a keyword. Their items
    // match `preprocIf('')`; an `#elifdef` may follow another `#elifdef`.
    preproc_ifdef: $ => seq(
      choice(preprocessor('ifdef'), preprocessor('ifndef')),
      field('name', $._preproc_macro_name),
      repeat(prec(2, preprocItem($))),
      field('alternative', optional(choice($.preproc_else, $.preproc_elif, $.preproc_elifdef))),
      preprocessor('endif'),
    ),

    preproc_elifdef: $ => seq(
      choice(preprocessor('elifdef'), preprocessor('elifndef')),
      field('name', $._preproc_macro_name),
      repeat(prec(2, preprocItem($))),
      field('alternative', optional(choice($.preproc_else, $.preproc_elif, $.preproc_elifdef))),
    ),

    // `#if __has_warning("...")`, like the other `__has_*` checks with
    // string or angle-bracket operands.
    preproc_argument_list: $ => seq(
      '(',
      commaSep(choice(
        $._preproc_expression,
        $.string_literal,
                $.system_lib_string,
        // Operator-with-optional-operand item, for workaround/assertion
        // macros: `BOOST_WORKAROUND(BOOST_MSVC, < 1300)`, `CHECK(x, ==, y)`.
        seq(
          choice('==', '!=', '<=', '>=', '<', '>'),
          optional($._preproc_expression),
        ),
      )),
      ')',
    ),

    preproc_linemarker: $ => seq(
      '#',
      $.number_literal,
      field('filename', $.string_literal),
      optional(seq(
        field('row', $.number_literal),
        optional(field('column', $.number_literal)),
      )),
      token.immediate(/\r?\n/),
    ),

    _preproc_expression: ($, original) => choice(
      original,
      $.system_lib_string,
    ),

    preproc_params: $ => seq(
      token.immediate('('), commaSep(choice($.identifier, '...')), optional('...'), ')',
    ),

    attribute_specifier: $ => seq(
      choice('__attribute__', '__attribute'),
      '(',
      choice($.argument_list, seq('(', commaSep1(choice('noreturn', 'nothrow')), ')')),
      ')',
    ),

    availability_attribute_specifier: $ => choice(
      'NS_AUTOMATED_REFCOUNT_UNAVAILABLE',
      'NS_ROOT_CLASS',
      'NS_UNAVAILABLE',
      'NS_REQUIRES_NIL_TERMINATION',
      'CF_RETURNS_RETAINED',
      'CF_RETURNS_NOT_RETAINED',
      'DEPRECATED_ATTRIBUTE',
      'UI_APPEARANCE_SELECTOR',
      'UNAVAILABLE_ATTRIBUTE',
      seq(
        choice(
          'CF_FORMAT_FUNCTION',
          'NS_AVAILABLE',
          '__IOS_AVAILABLE',
          'NS_AVAILABLE_IOS',
          'API_AVAILABLE',
          'API_UNAVAILABLE',
          'API_DEPRECATED',
          'NS_ENUM_AVAILABLE_IOS',
          'NS_DEPRECATED_IOS',
          'NS_ENUM_DEPRECATED_IOS',
          'NS_FORMAT_FUNCTION',
          'DEPRECATED_MSG_ATTRIBUTE',
          '__deprecated_msg',
          '__deprecated_enum_msg',
          'NS_SWIFT_NAME',
          'NS_SWIFT_UNAVAILABLE',
          'NS_EXTENSION_UNAVAILABLE',
          'NS_EXTENSION_UNAVAILABLE_IOS',
          'NS_CLASS_AVAILABLE_IOS',
          'NS_CLASS_DEPRECATED_IOS',
          'API_DEPRECATED_WITH_REPLACEMENT',
          '__OSX_AVAILABLE_STARTING',
        ),
        '(',
        commaSep1(choice(
          $.string_literal,
          $.concatenated_string,
          $.version,
          $.number_literal,
          $.method_identifier,
          $.identifier,
          seq($.identifier, '(', optional($.method_identifier), ')'),
        )),
        ')',
      ),
    ),

    struct_specifier: $ => prec.right(seq(
      'struct',
      optional($.attribute_specifier),
      optional($.ms_declspec_modifier),
      choice(
        seq(
          field('name', $._type_identifier),
          field('body', optional($.field_declaration_list)),
        ),
        field('body', $.field_declaration_list),
      ),
      optional($.attribute_specifier),
    )),

    enum_specifier: $ => seq(
      'enum',
      optional($.attribute_specifier),
      optional($.ms_declspec_modifier),
      choice(
        seq(
          field('name', $._type_identifier),
          optional(seq(':', field('underlying_type', choice($._type_identifier, $.primitive_type)))),
          field('body', optional($.enumerator_list)),
        ),
        seq(
          optional(seq(':', field('base', $._type_identifier))),
          field('body', $.enumerator_list),
        ),
      ),
      optional($.attribute_specifier),
    ),

    enumerator_list: $ => seq(
      '{',
      optionalCommaSep(choice(
        seq($.enumerator, optional($._declaration_modifiers)),
        alias($.preproc_ifdef_in_enumerator, $.preproc_ifdef),
      )),
      optional(','),
      '}',
    ),

    enumerator: $ => seq(
      field('name', $.identifier),
      // An availability attribute may sit between the name and the value, as
      // in `Foo API_DEPRECATED("...", ...) = 1 << 3,`.
      repeat($._declaration_modifiers),
      optional(seq('=', field('value', $.expression))),
    ),

    union_specifier: $ => prec.right(seq(
      'union',
      optional($.attribute_specifier),
      optional($.ms_declspec_modifier),
      choice(
        seq(
          field('name', $._type_identifier),
          field('body', optional($.field_declaration_list)),
        ),
        field('body', $.field_declaration_list),
      ),
      optional($.attribute_specifier),
    )),

    protocol_forward_declaration: $ => seq(
      // A bare marker macro may prefix the declaration: `FOO @protocol A;`
      // and `SPU_OBJC_DIRECT_MEMBERS @interface`. `@` right after the name
      // keeps it unambiguous.
      repeat(choice($._declaration_modifiers, $.macro_qualifier)),
      '@protocol',
      commaSep1($.identifier),
      ';',
    ),

    class_declaration: $ => seq(
      '@',
      'class',
      commaSep1(seq($.identifier, optional($.parameterized_arguments))),
      ';',
    ),

    class_interface: $ => seq(
      $._class_interface_header,
      optional($._type_params),
      optional($._class_interface_inheritance),
      optional($.parameterized_arguments),
      optional($.instance_variables),
      repeat($.interface_declaration),
      '@end',
    ),

    _class_interface_header: $ => seq(
      repeat(choice($._declaration_modifiers, $.macro_qualifier)),
      '@interface',
      $.identifier,
      optional(';'),
    ),

    _type_params: $ => prec.right(choice(
      seq($.generic_arguments, optional($.parameterized_arguments)),
      $.parameterized_arguments,
    )),

    _class_interface_inheritance: $ => prec.right(1, choice(
      seq(':', field('superclass', $.identifier), optional($.parameterized_arguments)),
      seq('(', field('category', optional($.identifier)), ')'),
    )),

    class_implementation: $ => seq(
      $._class_implementation_header,
      optional($._type_params),
      optional($._class_implementation_inheritance),
      optional($.instance_variables),
      repeat($.implementation_definition),
      '@end',
    ),

    _class_implementation_header: $ => seq(
      repeat(choice($._declaration_modifiers, $.macro_qualifier)),
      '@implementation',
      $.identifier,
      optional(';'),
    ),

    _class_implementation_inheritance: $ => prec(1, choice(
      seq(':', field('superclass', $.identifier)),
      seq('(', field('category', $.identifier), ')'),
    )),

    protocol_reference_list: $ => seq('<', commaSep1($.identifier), '>'),

    parameterized_arguments: $ => prec(-1, seq(
      '<',
      choice(
        commaSep1(seq(
          commaSep1(seq(optional(choice('__covariant', '__contravariant')), $._type_identifier)),
          optional(seq(':', $.type_name)),
        )),
        // commaSep1($._type_identifier),
        commaSep1($.type_name),
      ),
      '>',
    )),

    generic_arguments: $ => prec.right(seq('(', commaSep1($._type_identifier), ')')),

    instance_variables: $ => seq(
      '{',
      repeat(seq(
        optional(choice($.attribute_specifier, $.attribute_declaration)),
        $.instance_variable,
      )),
      '}',
      optional(';'),
    ),

    instance_variable: $ => choice(
      $.visibility_specification,
      $.struct_declaration,
      // sloplint: class-dump ivar blocks also carry anonymous enums and
      // forward struct decls (`enum { kMax = 100, };`, `struct q_s;`)
      // that have no declarator for struct_declaration to claim.
      seq(choice($.enum_specifier, $.union_specifier, $.struct_specifier), ';'),
      alias($.preproc_ifdef_in_instance_variables, $.preproc_ifdef),
      alias($.preproc_if_in_instance_variables, $.preproc_if),
    ),

    visibility_specification: _ => choice(
      '@private',
      '@protected',
      '@package',
      '@public',
    ),

    protocol_declaration: $ => seq(
      repeat(choice($._declaration_modifiers, $.macro_qualifier)),
      '@protocol',
      $.identifier,
      optional($.protocol_reference_list),
      repeat($.interface_declaration),
      repeat($.qualified_protocol_interface_declaration),
      '@end',
    ),

    compatibility_alias_declaration: $ => seq(
      '@compatibility_alias',
      field('class', $.identifier),
      field('alias', $.identifier),
    ),

    interface_declaration: $ => choice(
      $.declaration,
      $.property_declaration,
      $.method_declaration,
      $.function_definition,
      $.type_definition,
      alias($.preproc_if_in_interface_declaration, $.preproc_if),
      $._standalone_annotation,
      $.preproc_def,
      alias($.preproc_ifdef_in_interface_guard, $.preproc_ifdef),
      $.preproc_undef,
      $.preproc_call,
      $.preproc_null,
      // sloplint: member-position macro generators
      // (`QMUISynthesizeBOOLProperty(...)`, `AAPropSetFuncImplementation(...)`)
      // and bare annotation lines between declarations.
      $.macro_declaration,
      seq($.struct_specifier, ';'),
    ),

    qualified_protocol_interface_declaration: $ => choice(
      seq('@optional', repeat($.interface_declaration)),
      seq('@required', repeat($.interface_declaration)),
    ),

    implementation_definition: $ => prec(1, choice(
      seq($.function_definition, repeat(';')),
      $.declaration,
      $.property_implementation,
      seq($.struct_specifier, ';'),
      $.method_definition,
      $.preproc_function_def,
      $.macro_type_specifier,
      $.type_definition,
      alias($.preproc_if_in_implementation_definition, $.preproc_if),
      alias($.preproc_ifdef_in_implementation_guard, $.preproc_ifdef),
      $.preproc_undef,
      $.preproc_def,
      $.preproc_call,
      $.preproc_null,
      // sloplint: member-position macro generators and bare annotation
      // lines inside @implementation bodies.
      $.macro_declaration,
    ),),

    property_implementation: $ => choice(
      seq(
        '@synthesize',
        commaSep1(seq($.identifier, optional(seq('=', $.identifier)))),
        ';',
      ),
      seq('@dynamic', optional('(class)'), commaSep1($.identifier), ';'),
    ),

    // In an implementation guard, reduce the existing sign before C's
    // unary expression (precedence 14) can shift the return type.
    _method_definition_sign: _ => prec(15, choice('+', '-')),

    method_definition: $ => choice(
      seq($._method_header, prec.right(seq($.compound_statement, optional(';')))),
      seq(guardedHeads($, $.method_signature), repeat($._method_directive), $.compound_statement),
      seq(guardedHeads($, seq($.method_signature, '{')), alias($._method_body_tail, $.compound_statement)),
    ),

    method_signature: $ => $._method_header,

    _method_body_tail: $ => seq(repeat($._block_item), '}'),

    _method_header: $ => seq(
      $._method_definition_sign,
      optional($.method_type),
      optional($.attribute_specifier),
      choice(
        seq(
          $.method_selector_no_list,
          optional(seq(
            $.method_parameter,
            repeat(choice(seq(optional($.method_selector), $.method_parameter), alias($.preproc_if_in_method_signature, $.preproc_if), alias($.preproc_ifdef_in_method_signature, $.preproc_ifdef))),
          )),
        ),
        seq(
          $.method_parameter,
          repeat(choice(seq(optional($.method_selector), $.method_parameter), alias($.preproc_if_in_method_signature, $.preproc_if), alias($.preproc_ifdef_in_method_signature, $.preproc_ifdef))),
        ),
      ),
      optional(seq(',', choice('...', commaSep1(alias($.c_method_parameter, $.method_parameter))))),
      // sloplint: annotation macros trailing the signature
      // (`- (void)m SPU_OBJC_DIRECT`, `API_AVAILABLE(...)`) are
      // identifier-shaped and land in macro_qualifier, not macro_attribute's
      // literal list.
      repeat(choice($._declaration_modifiers, $.macro_qualifier)),
      choice(
        optional(';'),
        repeat1(seq($._method_directive, repeat(choice($._declaration_modifiers, $.macro_qualifier)))),
      ),
    ),

    method_type: $ => seq(
      '(',
      commaSep1(seq(optional($.attribute_specifier), choice($.type_name, $.parameterized_arguments))),
      ')',
    ),

    method_selector: $ => prec.left(choice(
      $.method_selector_no_list,
      seq($.keyword_selector, ','),
    )),

    method_selector_no_list: $ => choice(
      $.identifier,
      // sloplint: class-dump headers declare clang's synthesized
      // `.cxx_destruct` selector, which literally starts with a dot.
      seq('.', $.identifier),
      $.keyword_selector,
      seq($.keyword_selector, ',', '...'),
    ),

    keyword_selector: $ => repeat1($.keyword_declarator),

    keyword_declarator: $ => seq(
      optional($.identifier),
      ';',
      optional($.method_type),
      $.identifier,
    ),

    property_declaration: $ => seq(optional($._declaration_modifiers), '@property', $._property_body),

    _guarded_property: $ => seq('@', token.immediate('property'), $._property_body),

    _property_body: $ => seq(
      optional($.property_attributes_declaration),
      optional(choice($.attribute_specifier, $.attribute_declaration)),
      $.struct_declaration,
    ),

    property_attributes_declaration: $ => seq(
      '(',
      commaSep($.property_attribute),
      ')',
    ),

    property_attribute: $ => choice(
      $.identifier,
      seq($.identifier, '=', $.identifier, optional(':')),
    ),

    method_declaration: $ => seq(
      choice('+', '-'), // class = '+', instance = '-'
      optional($.method_type),
      optional(choice($.attribute_specifier, $.attribute_declaration)),
      repeat1(choice(
        seq(
          $.method_selector,
          optional($.attribute_specifier),
          optional($.method_parameter),
        ),
        $.method_parameter,
        alias($.preproc_if_in_method_signature, $.preproc_if),
        alias($.preproc_ifdef_in_method_signature, $.preproc_ifdef),
      )),
      optional(seq(',', choice('...', commaSep1(alias($.c_method_parameter, $.method_parameter))))),
      repeat(choice($._declaration_modifiers, $.macro_qualifier, $._method_directive)),
      repeat1(prec.right(';')),
    ),

    method_parameter: $ => prec.right(seq(
      ':',
      optional($.method_type),
      optional($._declaration_modifiers),
      choice($.identifier, $.keyword_identifier),
      repeat($._declaration_modifiers),
    )),

    c_method_parameter: $ => prec.left(seq(
      $._declaration_specifiers,
      commaSep1(prec.right(field('declarator', choice(
        $._declarator,
        $.init_declarator,
      )))),
    )),

    struct_declaration: $ => seq(
      repeat1($.specifier_qualifier),
      commaSep1($.struct_declarator),
      // Stacked trailing availability attributes; see `declaration`.
      repeat($._declaration_modifiers),
      ';',
    ),

    // `_Atomic (type)` as a type specifier (the C11 atomic type
    // specifier): `_Atomic (BOOL)* target_;` in ivars, method
    // parameters, properties and casts. The stock C base's `name` field
    // is a plain identifier, so `_Atomic` never matched — same fix the
    // C grammar carries.
    macro_type_specifier: ($, original) => choice(
      original,
      seq(
        field('name', alias('_Atomic', $.identifier)),
        '(',
        field('type', $.type_descriptor),
        ')',
      ),
    ),

    // `extern "C"` inside preproc guards: the braces live inside
    // separate conditional blocks (`#ifdef __cplusplus` / `}` /
    // `#endif`), the shared ObjC/C++ header idiom. Same shape as the C
    // grammar's `guarded_linkage`; the stock C base has
    // `linkage_specification` but not this.
    guarded_linkage: $ => prec.dynamic(10, seq(
      $._linkage_guard,
      'extern',
      field('value', $.string_literal),
      '{',
      alias(preprocessor('endif'), '#endif'),
      repeat($._top_level_item),
      $._linkage_guard,
      '}',
      alias(preprocessor('endif'), '#endif'),
    )),

    _linkage_guard: $ => choice(
      seq(preprocessor('ifdef'), field('name', $.identifier)),
      seq(preprocessor('ifndef'), field('name', $.identifier)),
      seq(preprocessor('if'), field('condition', $._preproc_expression), '\n'),
    ),

    preproc_block: $ => prec.right(seq(
      $.identifier,
      '\n',
      repeat($._block_item),
      $.identifier,
      '\n',
    )),

    specifier_qualifier: $ => prec.right(choice(
      $.type_specifier,
      $.type_qualifier,
      $.protocol_qualifier,
    )),

    struct_declarator: $ => choice(
      $._declarator,
      seq(optional($._declarator), ':', $.expression),
    ),

    field_declaration: $ => seq(
      $._declaration_specifiers,
      commaSep(seq(
        field('declarator', choice($._field_declarator, $.enum_specifier)),
        optional($.bitfield_clause),
      )),
      optional($.bitfield_clause),
      optional($.attribute_specifier),
      ';',
    ),

    function_declarator: $ => prec.right(1, seq(
      field('declarator', $._declarator),
      field('parameters', $.parameter_list),
      optional($.gnu_asm_expression),
      repeat($.attribute_specifier),
    )),
    function_field_declarator: $ => prec.right(1, seq(
      field('declarator', $._field_declarator),
      field('parameters', $.parameter_list),
      repeat(choice($.attribute_specifier, $.type_qualifier)),
    )),
    function_type_declarator: $ => prec.right(1, seq(
      field('declarator', $._type_declarator),
      field('parameters', $.parameter_list),
      repeat(choice($.attribute_specifier, $.type_qualifier)),
    )),
    abstract_function_declarator: $ => prec.right(1, seq(
      field('declarator', optional($._abstract_declarator)),
      field('parameters', $.parameter_list),
      repeat(choice($.attribute_specifier, $.type_qualifier)),
    )),

    // This is missing binary expressions, others were kept so that macro code can be parsed better and code examples
    _top_level_expression_statement: $ => seq(
      optional($._expression_not_binary),
      ';',
    ),

    try_statement: $ => seq(
      choice('@try', '__try'),
      $.compound_statement,
      choice(
        seq(repeat1($.catch_clause), optional($.finally_clause)),
        $.finally_clause,
      ),
    ),

    catch_clause: $ => seq(
      choice('@catch', '__catch'),
      optional(seq('(', choice('...', $.type_name), ')')),
      $.compound_statement,
    ),

    finally_clause: $ => seq(
      choice('@finally', '__finally'),
      $.compound_statement,
    ),

    throw_statement: $ => seq(
      '@throw',
      optional($.expression),
      ';',
    ),

    selector_expression: $ => prec.left(seq(
      '@selector',
      repeat1('('),
      choice($.identifier, $.method_identifier, prec(-1, /[^)]*/)),
      repeat1(')'),
    )),

    available_expression: $ => seq(
      choice('@available', '__builtin_available'),
      '(',
      commaSep1(choice(
        $.identifier,
        seq($.identifier, $.version),
        '*',
      )),
      ')',
    ),

    range_expression: $ => prec.right(seq($.expression, '...', $.expression)),

    block_literal: $ => seq(
      '^',
      optional($.attribute_specifier),
      optional($.type_name),
      optional($.attribute_specifier),
      optional($.parameter_list),
      optional($.attribute_specifier),
      $.compound_statement,
    ),

    message_expression: $ => prec(C.PREC.CALL, choice(
      seq(
        '[',
        field('receiver', choice($.expression, $.generic_specifier)),
        $._message_segment,
        repeat(choice(
          $._message_segment,
          field('argument', alias($.preproc_if_in_message, $.preproc_if)),
          field('argument', alias($.preproc_ifdef_in_message, $.preproc_ifdef)),
        )),
        ']',
      ),
      seq(guardedHeads($, $.message_prefix), repeat($._message_argument), ']'),
      seq(guardedHeads($, $._complete_message), ']'),
    )),

    _message_segment: $ => seq(
      field('method', $.identifier),
      repeat(seq(':', commaSep1(field('argument', $.expression)))),
    ),

    _message_argument: $ => seq(
      field('method', $.identifier),
      ':',
      commaSep1(field('argument', $.expression)),
    ),

    _complete_message: $ => choice($.message_prefix, alias($._unary_message, $.message_prefix)),
    _unary_message: $ => seq(
      '[',
      field('receiver', choice($.expression, $.generic_specifier)),
      field('method', $.identifier),
    ),

    message_prefix: $ => seq(
      '[',
      field('receiver', choice($.expression, $.generic_specifier)),
      repeat1($._message_argument),
    ),

    parenthesized_expression: $ => seq(
      '(',
      choice($.expression, $.comma_expression, $.compound_statement),
      ')',
    ),

    va_arg_expression: $ => seq('va_arg', '(', $.expression, ',', $.type_descriptor, ')'),

    ms_asm_block: _ => seq(
      '__asm',
      '{',
      /[^}]*/,
      '}',
    ),

    encode_expression: $ => seq('@encode', '(', $.type_name, ')'),

    synchronized_statement: $ => seq('@synchronized', '(', commaSep1($.expression), ')', $.compound_statement),

    parenthesized_declarator: $ => prec.dynamic(C.PREC.PAREN_DECLARATOR, seq(
      '(',
      repeat($._declaration_modifiers),
      $._declarator,
      ')',
    )),
    parenthesized_field_declarator: $ => prec.dynamic(C.PREC.PAREN_DECLARATOR, seq(
      '(',
      repeat($._declaration_modifiers),
      $._field_declarator,
      ')',
    )),
    parenthesized_type_declarator: $ => prec.dynamic(C.PREC.PAREN_DECLARATOR, seq(
      '(',
      repeat($._declaration_modifiers),
      $._type_declarator,
      ')',
    )),
    abstract_parenthesized_declarator: $ => prec(1, seq(
      '(',
      repeat($._declaration_modifiers),
      $._abstract_declarator,
      ')',
    )),

    pointer_declarator: $ => prec.dynamic(1, prec.right(seq(
      optional($.ms_based_modifier),
      '*',
      repeat($.ms_pointer_modifier),
      repeat($._declaration_modifiers),
      field('declarator', $._declarator),
    ))),
    pointer_field_declarator: $ => prec.dynamic(1, prec.right(seq(
      optional($.ms_based_modifier),
      '*',
      repeat($.ms_pointer_modifier),
      repeat($._declaration_modifiers),
      field('declarator', $._field_declarator),
    ))),
    pointer_type_declarator: $ => prec.dynamic(1, prec.right(seq(
      optional($.ms_based_modifier),
      '*',
      repeat($.ms_pointer_modifier),
      repeat($._declaration_modifiers),
      field('declarator', $._type_declarator),
    ))),
    abstract_pointer_declarator: $ => prec.dynamic(1, prec.right(seq(
      '*',
      repeat($._declaration_modifiers),
      field('declarator', optional($._abstract_declarator)),
    ))),
    block_pointer_declarator: $ => prec.dynamic(1, prec.right(seq(
      '^',
      repeat($.type_qualifier),
      field('declarator', $._declarator),
    ))),
    block_pointer_field_declarator: $ => prec.dynamic(1, prec.right(seq(
      '^',
      repeat($.type_qualifier),
      field('declarator', $._field_declarator),
    ))),
    block_pointer_type_declarator: $ => prec.dynamic(1, prec.right(seq(
      '^',
      repeat($.type_qualifier),
      field('declarator', $._type_declarator),
    ))),
    abstract_block_pointer_declarator: $ => prec.dynamic(1, prec.right(seq(
      '^',
      repeat($.type_qualifier),
      field('declarator', optional($._abstract_declarator)),
    ))),

    init_declarator: $ => seq(
      field('declarator', $._declarator),
      // sloplint: mirror the C base's post-declarator modifiers so
      // `SEL selector __unused = ...` keeps parsing under ObjC.
      repeat(choice($.attribute_specifier, $.ms_call_modifier, $.macro_attribute, $.macro_qualifier)),
      '=',
      field('value', choice($.initializer_list, $.expression)),
    ),

    generic_specifier: $ => prec.right(seq(
      $._type_identifier,
      repeat1(seq(
        '<',
        commaSep1($.type_name),
        '>',
      )),
    )),

    type_specifier: ($, original) => choice(
      original,
      $.typedefed_specifier,
      $.generic_specifier,
      $.typeof_specifier,
      $.array_type_specifier,
    ),

    typedefed_identifier: _ => choice(
      'BOOL',
      'IMP',
      'SEL',
      'Class',
      'id',
    ),

    typedefed_specifier: $ => prec.right(seq(
      $.typedefed_identifier,
      optional($.protocol_reference_list),
    )),

    array_type_specifier: $ => seq(
      $.type_specifier,
      '[',
      optional(seq(repeat($.type_qualifier), $.expression)),
      ']',
    ),

    atdef_field: $ => seq('@defs', '(', $.identifier, ')'),

    _field_declaration_list_item: $ => choice(
      $.field_declaration,
      seq(alias(prec.dynamic(C.PREC.PAREN_DECLARATOR - 1, $._macro_declaration_stmt), $.macro_declaration), ';'),
      $.preproc_def,
      $.preproc_function_def,
      $.preproc_call,
      $.preproc_null,
      alias($.preproc_if_in_field_declaration_list, $.preproc_if),
      alias($.preproc_ifdef_in_field_declaration_list, $.preproc_ifdef),
      $.atdef_field,
    ),

    protocol_qualifier: _ => choice(
      'out',
      'inout',
      'bycopy',
      'byref',
      'oneway',
      'in',
    ),

    type_name: $ => prec.right(seq(
      repeat1(prec.right(choice($.specifier_qualifier, $.attribute_specifier, $._declarator))),
      optional($.protocol_reference_list),
      optional($._abstract_declarator),
    )),

    at_expression: $ => prec.right(seq(
      '@',
      $.expression,
    )),

    number_literal: $ => {
      const separator = '\'';
      const hex = /[0-9a-fA-F]/;
      const decimal = /[0-9]/;
      const hexDigits = seq(repeat1(hex), repeat(seq(separator, repeat1(hex))));
      const decimalDigits = seq(repeat1(decimal), repeat(seq(separator, repeat1(decimal))));
      return token(seq(
        optional(choice('0x', '0b')),
        choice(
          seq(
            choice(
              decimalDigits,
              seq('0b', decimalDigits),
              seq('0x', hexDigits),
            ),
            optional(seq('.', optional(hexDigits))),
          ),
          seq('.', decimalDigits),
        ),
        optional(seq(
          /[eEpP]/,
          optional(seq(
            optional(/[-\+]/),
            hexDigits,
          )),
        )),
        repeat(choice('i', 'u', 'l', 'U', 'L', 'f', 'F')),
      ));
    },

    string_literal: $ => seq(
      choice(seq('@', '"'), 'L"', 'u"', 'U"', 'u8"', '"'),
      repeat(choice(
        alias(token.immediate(prec(1, /[^\\"\n]+/)), $.string_content),
        $.escape_sequence,
      )),
      '"',
    ),

    dictionary_literal: $ => seq(
      '@',
      '{',
      repeat(choice(
        seq($.dictionary_pair, ','),
        alias($.preproc_if_in_dictionary_literal, $.preproc_if),
        alias($.preproc_ifdef_in_dictionary_literal, $.preproc_ifdef),
      )),
      optional(choice($.dictionary_pair, alias($._guarded_last_pairs, $.preproc_if))),
      '}',
    ),

    _guarded_last_pairs: $ => guardedHeads($, seq(commaSep1($.dictionary_pair), optional(',')), optional),

    dictionary_pair: $ => seq($.expression, ':', $.expression),

    array_literal: $ => seq(
      '@',
      '[',
      optional(seq(
        commaSep1($.expression),
        optional(','),
      )),
      ']',
    ),

    identifier: _ =>
      /(\$|\p{XID_Start}|_|\\u[0-9A-Fa-f]{4}|\\U[0-9A-Fa-f]{8})(\$|\p{XID_Continue}|\\u[0-9A-Fa-f]{4}|\\U[0-9A-Fa-f]{8})*/u,

    method_identifier: $ => prec.right(seq(
      optional($.identifier),
      repeat1(token.immediate(':')),
      repeat(seq(
        $.identifier,
        repeat1(token.immediate(':')),
      )),
    )),

    keyword_identifier: $ => alias(
      prec(-3,
        choice(
          'id',
          'in',
          'struct',
          'const',
        ),
      ),
      $.identifier,
    ),
  },
});

function guardedHeads($, head, alternatives = rule => rule) {
  return seq(
    $._linkage_guard,
    head,
    alternatives(choice(
      seq(preprocessor('else'), '\n', head),
      seq(
        repeat1(seq(preprocessor('elif'), field('condition', $._preproc_expression), '\n', head)),
        optional(seq(preprocessor('else'), '\n', head)),
      ),
    )),
    preprocessor('endif'),
    '\n',
  );
}

/**
 * Items of the generic preprocessor blocks.
 *
 * @param {GrammarSymbols<string>} $
 *
 * @returns {ChoiceRule}
 */
function preprocItem($) {
  return choice($._block_item, $.attribute_specifier, $.property_implementation);
}

/**
 *
 * @param {string} suffix
 *
 * @param {any} content
 *
 * @returns {any}
 */
function preprocIf(suffix, content) {
  /**
   *
   * @param {GrammarSymbols<string>} $
   *
   * @returns {ChoiceRule}
   */
  function elseBlock($) {
    return choice(
      suffix ? alias($['preproc_else' + suffix], $.preproc_else) : $.preproc_else,
      suffix ? alias($['preproc_elif' + suffix], $.preproc_elif) : $.preproc_elif,
    );
  }

  return {
    ['preproc_if' + suffix]: $ => seq(
      preprocessor('if'),
      field('condition', $._preproc_expression),
      '\n',
      repeat(prec(2, content($))),
      field('alternative', optional(elseBlock($))),
      preprocessor('endif'),
    ),

    ['preproc_ifdef' + suffix]: $ => seq(
      choice(preprocessor('ifdef'), preprocessor('ifndef')),
      field('name', $._preproc_macro_name),
      repeat(prec(2, content($))),
      field('alternative', optional(choice(elseBlock($), $.preproc_elifdef))),
      preprocessor('endif'),
    ),

    ['preproc_else' + suffix]: $ => seq(
      preprocessor('else'),
      repeat(prec(2, content($))),
    ),

    ['preproc_elif' + suffix]: $ => seq(
      preprocessor('elif'),
      field('condition', $._preproc_expression),
      '\n',
      repeat(prec(2, content($))),
      field('alternative', optional(elseBlock($))),
    ),

    ['preproc_elifdef' + suffix]: $ => seq(
      choice(preprocessor('elifdef'), preprocessor('elifndef')),
      field('name', $._preproc_macro_name),
      repeat(prec(2, content($))),
      field('alternative', optional(elseBlock($))),
    ),
  };
}


/**
 * Creates a preprocessor regex rule
 *
 * @param {RegExp | Rule | string} command
 *
 * @returns {AliasRule}
 */
function preprocessor(command) {
  return alias(new RegExp('#[ \t]*' + command), '#' + command);
}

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
  return seq(rule, repeat(seq(',', rule)));
}

/**
 * Creates a rule to match optionally match one or more of the rules
 * separated by a comma  and optionally ending with a comma
 *
 * @param {Rule} rule
 *
 * @returns {ChoiceRule}
 */
function optionalCommaSep(rule) {
  return optional(optionalCommaSep1(rule));
}

/**
 * Creates a rule to match one or more of the rules separated by a comma
 * and optionally ending with a comma
 *
 * @param {Rule} rule
 *
 * @returns {SeqRule}
 */
function optionalCommaSep1(rule) {
  return seq(rule, repeat(seq(optional(','), rule)));
}
